//! How a Bash command is turned into the string the rules read: line continuations are joined, newlines outside quotes
//! become separators, and the bodies of heredocs that are not executed and comments outside quotes are dropped (→
//! docs/decisions/guard.md#guard-は改行を区切りとし-heredoc-の本文を規則から外す).

use std::sync::OnceLock;

use regex::Regex;

use crate::pyshlex as shlex;

/// Receivers that execute the body of a heredoc. If a word of this list (the basename for a path) is anywhere in the
/// receiver's segment, the body is kept.
const HEREDOC_RUNNERS: &[&str] = &[
    "bash", "sh", "zsh", "dash", "ksh", "ash", "fish", "busybox", "source", ".", "eval", "ssh",
];

fn heredoc_word() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"^(-?)[ \t]*(?:'([^'\n]*)'|"([^"\n]*)"|\\?([^\s;&|<>()'"`]+))"#).unwrap())
}

/// A heredoc marker on a line: the terminator word, and whether it is `<<-` (leading tabs of the terminator line are ignored).
struct Heredoc {
    word: String,
    tabs: bool,
}

/// What one line came to: the line with comments dropped, the quote state at the end of the line, and the heredocs.
struct LineScan {
    text: String,
    quote: Option<char>,
    /// Whether a backquote opened on this line (or an earlier one) is still open at the end of the line.
    tick: bool,
    markers: Vec<Heredoc>,
}

/// Reads one line while tracking quotes.
fn scan_line(line: &str, mut quote: Option<char>, mut tick: bool) -> LineScan {
    let chars: Vec<char> = line.chars().collect();
    let mut markers = Vec::new();
    // Unquoted backquotes run their content as a command, so they are read as `$(` and `)` (the form that is already read).
    let mut ticks: Vec<(usize, &str)> = Vec::new();
    let finish = |end: usize, ticks: &[(usize, &str)]| -> String {
        let mut text = String::new();
        for (at, ch) in chars[..end].iter().enumerate() {
            match ticks.iter().find(|(pos, _)| *pos == at) {
                Some((_, replacement)) => text.push_str(replacement),
                None => text.push(*ch),
            }
        }
        text
    };
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if let Some(open) = quote {
            if ch == open {
                quote = None;
            } else if ch == '\\' && open == '"' {
                i += 1;
            }
            i += 1;
            continue;
        }
        if ch == '\'' || ch == '"' {
            quote = Some(ch);
        } else if ch == '`' {
            ticks.push((i, if tick { ") " } else { " $(" }));
            tick = !tick;
        } else if ch == '\\' {
            i += 1;
        } else if ch == '#' && (i == 0 || " \t;&|()".contains(chars[i - 1])) {
            return LineScan {
                text: finish(i, &ticks),
                quote,
                tick,
                markers,
            };
        } else if chars[i..].starts_with(&['<', '<'])
            && !chars[i..].starts_with(&['<', '<', '<'])
            && (i == 0 || chars[i - 1] != '<')
        {
            let rest: String = chars[i + 2..].iter().collect();
            if let Some(found) = heredoc_word().captures(&rest) {
                let word = (2..=4)
                    .find_map(|group| found.get(group))
                    .map_or("", |m| m.as_str())
                    .to_string();
                markers.push(Heredoc {
                    word,
                    tabs: &found[1] == "-",
                });
                i += 2 + found[0].chars().count();
                continue;
            }
        }
        i += 1;
    }
    LineScan {
        text: finish(chars.len(), &ticks),
        quote,
        tick,
        markers,
    }
}

/// Whether the receiver of a line with a heredoc marker executes the body. A line that cannot be read errs toward
/// executing.
fn runs_body(line: &str) -> bool {
    match shlex::split(line) {
        Ok(tokens) => tokens
            .iter()
            .any(|token| HEREDOC_RUNNERS.contains(&super::wrappers::name(token))),
        Err(_) => true,
    }
}

/// The command string that the rules read (line continuations are joined, newlines outside quotes become the same
/// separator as `;`, and the bodies of heredocs that are not executed and comments outside quotes are dropped).
pub fn command_text(command: &str) -> String {
    let mut lines: Vec<String> = command.replace("\\\n", "").split('\n').map(str::to_string).collect();
    let mut parts = String::new();
    let mut quote: Option<char> = None;
    let mut tick = false;
    let mut i = 0;
    while i < lines.len() {
        let opened = quote;
        let LineScan {
            text,
            quote: after,
            tick: ticked,
            markers,
        } = scan_line(&lines[i], quote, tick);
        quote = after;
        tick = ticked;
        i += 1;
        parts.push_str(&text);
        parts.push_str(if quote.is_some() { "\n" } else { " ; " });
        if opened.is_some() || markers.is_empty() {
            continue;
        }
        let keep = runs_body(&text);
        for Heredoc { word, tabs } in markers {
            let mut end = i;
            while end < lines.len()
                && (if tabs {
                    lines[end].trim_start_matches('\t')
                } else {
                    lines[end].as_str()
                }) != word
            {
                end += 1;
            }
            if keep {
                if end < lines.len() {
                    lines.remove(end);
                }
            } else {
                i = (end + 1).min(lines.len());
            }
        }
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_text_splits_lines_and_drops_data_heredocs() {
        // The expected answers of command_text.
        assert_eq!(command_text("echo x\ngit add -A"), "echo x ; git add -A ; ");
        assert_eq!(
            command_text("cat > f <<'EOF'\ngit add -A\nEOF\nls"),
            "cat > f <<'EOF' ; ls ; "
        );
        assert_eq!(
            command_text("bash <<EOF\ngit add -A\nEOF"),
            "bash <<EOF ; git add -A ; "
        );
        assert_eq!(command_text("echo 'a\nb' # c"), "echo 'a\nb'  ; ");
        assert_eq!(command_text("a \\\nb"), "a b ; ");
        assert_eq!(command_text("echo `git add -A`"), "echo  $(git add -A)  ; ");
        assert_eq!(command_text("echo '`x`' \"`y`\""), "echo '`x`' \"`y`\" ; ");
    }
}
