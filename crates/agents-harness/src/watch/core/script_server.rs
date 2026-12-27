//! The readings behind an npm script server that follow from strings alone: what a line of the server's own output says about where it is listening, and how a
//! child's output is flattened into rows. Pure.

use std::sync::OnceLock;

use regex::Regex;

/// Where a server said it is listening.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerAddress {
    pub url: String,
    /// The port, taken from the URL. None where the URL named none and the scheme's default would be a guess rather than a reading.
    pub port: Option<u16>,
}

/// The shapes a dev server prints its own address in:
///
/// ```text
///     - Local:        http://localhost:3000
///     ready - started server on 0.0.0.0:3000, url: http://localhost:3000
/// ```
///
/// **The label is required, not decoration.** A bare `https?://` would also match a URL in an error message or a request line, and the panel would then
/// show a status page as the address of the server.
fn labelled_url() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| Regex::new(r"(?i)(?:^|[\s-])(?:local|url):\s*(https?://[^\s,]+)").unwrap())
}

/// The address one line of a server's output announces, or None when it announces none.
pub fn parse_server_address(line: &str) -> Option<ServerAddress> {
    let found = labelled_url().captures(line)?;
    let trimmed = found[1].trim_end_matches(['.', ',', ')']);
    let url = trimmed.strip_suffix('/').unwrap_or(trimmed).to_string();
    let rest = url.split_once("://")?.1;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() {
        return None;
    }
    // A port is what follows the last `:` of the authority, if it is all digits (an IPv6 literal ends in `]`).
    let port = match authority.rsplit_once(':') {
        Some((_, digits)) if !digits.is_empty() && digits.chars().all(|ch| ch.is_ascii_digit()) => {
            Some(digits.parse::<u16>().ok()?)
        }
        _ => None,
    };
    Some(ServerAddress { url, port })
}

/// ANSI escape sequences: a CSI (`ESC [ ... final`) and the short `ESC` plus one character.
fn ansi() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| Regex::new(r"\x1b\[[0-9;?]*[ -/]*[@-~]|\x1b[@-Z\\-_]").unwrap())
}

/// The remaining control characters (bell, backspace). Inside the frame they take no width but still shift the columns.
fn control() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| Regex::new(r"[\x00-\x08\x0b\x0c\x0e-\x1f\x7f-\x9f]").unwrap())
}

/// Flattens one line, keeping only **the last redraw** of a progress display overwritten with `\r`. ANSI escapes (colour, but also cursor movement and screen
/// clearing, which destroy the frame) and the other control characters are removed.
pub fn clean_output_line(line: &str) -> String {
    let last = line.rsplit('\r').next().unwrap_or("");
    let without_ansi = ansi().replace_all(last, "");
    control().replace_all(&without_ansi, "").trim_end().to_string()
}

/// Splits collected output into rows, dropping the blank ones (the number of rows is capped, so none goes to rows with nothing in them).
pub fn split_output_lines(text: &str) -> Vec<String> {
    text.split('\n')
        .map(clean_output_line)
        .filter(|line| !line.trim().is_empty())
        .collect()
}

/// Keeps the last `limit` rows, saying in one line how many were dropped rather than cutting silently.
pub fn tail_output_lines(lines: &[String], limit: usize, dropped: impl Fn(usize) -> String) -> Vec<String> {
    if lines.is_empty() {
        return Vec::new();
    }
    if limit == 0 {
        return vec![dropped(lines.len())];
    }
    if lines.len() <= limit {
        return lines.to_vec();
    }
    let mut out = vec![dropped(lines.len() - limit)];
    out.extend_from_slice(&lines[lines.len() - limit..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn address(url: &str, port: Option<u16>) -> Option<ServerAddress> {
        Some(ServerAddress {
            url: url.to_string(),
            port,
        })
    }

    #[test]
    fn the_address_is_read_only_from_a_labelled_line() {
        let cases: &[(&str, &str, Option<ServerAddress>)] = &[
            (
                "Next 13 and later",
                "   - Local:        http://localhost:3000",
                address("http://localhost:3000", Some(3000)),
            ),
            (
                "a single space after the label",
                "- Local: http://localhost:4000",
                address("http://localhost:4000", Some(4000)),
            ),
            (
                "Next 12",
                "ready - started server on 0.0.0.0:3000, url: http://localhost:3000",
                address("http://localhost:3000", Some(3000)),
            ),
            (
                "the network address, which is also the server",
                "- Network: http://192.168.0.4:3000",
                None,
            ),
            (
                "https with an explicit port",
                "- Local: https://localhost:8443",
                address("https://localhost:8443", Some(8443)),
            ),
            // No port in the URL means none was read: filling in 80 would be a guess printed as a reading.
            (
                "no port in the url",
                "- Local: http://example.test",
                address("http://example.test", None),
            ),
            (
                "a trailing slash is not part of the address",
                "- Local: http://localhost:3000/",
                address("http://localhost:3000", Some(3000)),
            ),
            (
                "a trailing full stop",
                "url: http://localhost:3000.",
                address("http://localhost:3000", Some(3000)),
            ),
            // The reason the label is required: these lines all carry a URL, and none is the server saying where it listens.
            ("a request line", " GET /about 200 in 741ms", None),
            (
                "a URL in an error message",
                "Error: failed to fetch https://status.example.test/api",
                None,
            ),
            ("a bare URL on its own", "http://localhost:3000", None),
            (
                "a label that is part of a longer word",
                "nolocal: http://localhost:3000",
                None,
            ),
            ("a label with nothing after it", "- Local:", None),
            ("something that is not a URL at all", "- Local: nowhere", None),
            ("an empty line", "", None),
        ];
        for (name, line, expected) in cases {
            assert_eq!(parse_server_address(line), *expected, "{name}");
        }
    }

    #[test]
    fn a_line_is_flattened_to_what_is_left_on_the_screen() {
        // Only the last `\r` redraw is kept, colour and cursor movement are removed, and control characters go.
        assert_eq!(clean_output_line("[####    ] 40%\r[########] 100%"), "[########] 100%");
        assert_eq!(clean_output_line("\x1b[32mgreen\x1b[0m text"), "green text");
        assert_eq!(clean_output_line("\x1b[2K\x1b[1Gcleared"), "cleared");
        assert_eq!(clean_output_line("bell\x07 and\x08 back"), "bell and back");
        assert_eq!(clean_output_line("c1\u{9b}2J and\u{9d} back"), "c12J and back");
        assert_eq!(clean_output_line("trailing   "), "trailing");
        assert_eq!(clean_output_line("日本語の行"), "日本語の行");
    }

    #[test]
    fn blank_lines_are_dropped_and_a_tail_says_what_it_cut() {
        assert_eq!(split_output_lines("a\n\n  \n\x1b[0m\nb\n"), ["a", "b"]);
        let lines: Vec<String> = ["a", "b", "c", "d"].iter().map(|line| (*line).to_string()).collect();
        let note = |count: usize| format!("... {count} cut");
        assert_eq!(tail_output_lines(&lines, 2, note), ["... 2 cut", "c", "d"]);
        assert_eq!(tail_output_lines(&lines, 4, note), ["a", "b", "c", "d"]);
        assert_eq!(tail_output_lines(&lines, 0, note), ["... 4 cut"]);
        assert!(tail_output_lines(&[], 3, note).is_empty());
    }
}
