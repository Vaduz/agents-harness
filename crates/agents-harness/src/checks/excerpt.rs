//! What is shown of the output of a stage when it is too long: the start and the end of each stream, and a line that says
//! what was left out and where the whole is (→ docs/decisions/checks.md#長い出力は標準出力と標準エラー出力を別々に切って全文を-log-に残す).

use crate::msg;

/// How many bytes of the output of one stage are shown before it is cut. Bytes, because the limit of an agent's host counts
/// them: a character of Japanese is three.
pub(super) const LIMIT: usize = 6000;

/// The output as it was shown before there was a limit: standard output, then standard error.
pub(super) fn whole(out: &str, err: &str) -> String {
    format!("{out}{err}")
}

/// Whether the two streams together are over the limit.
pub(super) fn is_long(out: &str, err: &str) -> bool {
    out.len() + err.len() > LIMIT
}

/// The bytes each stream may show: half of the limit each, and what one does not use goes to the other.
fn shares(out: usize, err: usize) -> (usize, usize) {
    let half = LIMIT / 2;
    if out <= half {
        (out, LIMIT - out)
    } else if err <= half {
        (LIMIT - err, err)
    } else {
        (half, half)
    }
}

/// `at`, moved back to the start of the character it is inside.
fn before_char(text: &str, at: usize) -> usize {
    (0..=at.min(text.len()))
        .rev()
        .find(|&at| text.is_char_boundary(at))
        .unwrap_or(0)
}

/// `at`, moved on to the end of the character it is inside.
fn after_char(text: &str, at: usize) -> usize {
    (at..text.len())
        .find(|&at| text.is_char_boundary(at))
        .unwrap_or(text.len())
}

/// The head and the tail that are kept of `text`, as byte positions (the end of the head, the start of the tail). A third
/// of `share` goes to the head and the rest to the tail. Both are cut at line boundaries; where no whole line fits, the cut
/// is inside the line.
fn bounds(text: &str, share: usize) -> (usize, usize) {
    let head_share = share / 3;
    let head_max = before_char(text, head_share);
    let head = text[..head_max].rfind('\n').map_or(head_max, |at| at + 1);
    let tail_min = after_char(text, text.len().saturating_sub(share - head_share));
    let at_line = tail_min == 0 || text[..tail_min].ends_with('\n');
    let tail = if at_line {
        tail_min
    } else {
        // The next line, unless it is the empty end of the text (the last line alone is longer than the tail).
        match text[tail_min..].find('\n') {
            Some(at) if tail_min + at + 1 < text.len() => tail_min + at + 1,
            _ => tail_min,
        }
    };
    (head, tail.max(head))
}

/// The line that stands where part of a stream was left out. `kept` is the file that holds the whole output, or None for a
/// stage that passed (nothing keeps its output).
fn marker(stream: &str, left: &str, inside_a_line: bool, kept: Option<&str>) -> String {
    let lines = left.lines().count();
    let chars = left.chars().count();
    let within = if inside_a_line {
        msg!("check.excerpt_inside_a_line", "（行の途中で切った）")
    } else {
        String::new()
    };
    let whole_at = match kept {
        Some(path) => msg!("check.excerpt_kept", "全文: {path}", path = path),
        None => msg!("check.excerpt_not_kept", "成功したステップの全文は保存しない"),
    };
    msg!(
        "check.excerpt_left_out",
        "…… {stream}の {lines} 行（{chars} 文字）を省略した{within}。{whole_at} ……",
        stream = stream,
        lines = lines,
        chars = chars,
        within = within,
        whole_at = whole_at
    )
}

/// One stream, cut to `share` bytes when it is longer.
fn stream_part(text: &str, share: usize, stream: &str, kept: Option<&str>) -> String {
    if text.len() <= share {
        return text.to_string();
    }
    let (head, tail) = bounds(text, share);
    let inside = |at: usize| at > 0 && at < text.len() && !text[..at].ends_with('\n');
    let mut shown = text[..head].to_string();
    if !shown.is_empty() && !shown.ends_with('\n') {
        shown.push('\n');
    }
    shown.push_str(&marker(stream, &text[head..tail], inside(head) || inside(tail), kept));
    shown.push('\n');
    shown.push_str(&text[tail..]);
    shown
}

/// The excerpt of an output that is over the limit (`is_long`). Standard output and standard error have their own share, so
/// that neither pushes the other out.
pub(super) fn excerpt(out: &str, err: &str, kept: Option<&str>) -> String {
    let (out_share, err_share) = shares(out.len(), err.len());
    let first = stream_part(out, out_share, &msg!("check.excerpt_stdout", "標準出力"), kept);
    let second = stream_part(err, err_share, &msg!("check.excerpt_stderr", "標準エラー出力"), kept);
    let between = if first.is_empty() || first.ends_with('\n') || second.is_empty() {
        ""
    } else {
        "\n"
    };
    format!("{first}{between}{second}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbered(word: &str, count: usize) -> String {
        (1..=count)
            .map(|n| format!("{word} {n:05}"))
            .collect::<Vec<_>>()
            .join("\n")
            + "\n"
    }

    #[test]
    fn an_output_up_to_the_limit_is_not_long() {
        let at = "a".repeat(LIMIT);
        assert!(!is_long(&at, ""));
        assert!(!is_long(&at[..LIMIT - 1], "b"));
        assert!(is_long(&at, "b"));
        // Bytes are counted, not characters.
        assert!(!is_long(&"あ".repeat(LIMIT / 3), ""));
        assert!(is_long(&"あ".repeat(LIMIT / 3 + 1), ""));
        assert_eq!(whole("out\n", "err"), "out\nerr");
    }

    #[test]
    fn a_stream_that_needs_less_than_half_leaves_the_rest_to_the_other() {
        let half = LIMIT / 2;
        assert_eq!(shares(10, LIMIT * 2), (10, LIMIT - 10));
        assert_eq!(shares(LIMIT * 2, 10), (LIMIT - 10, 10));
        assert_eq!(shares(LIMIT, LIMIT), (half, half));
    }

    #[test]
    fn a_reason_on_standard_output_survives_a_long_standard_error_and_the_other_way() {
        let noise = numbered("warning", 2000);
        let shown = excerpt("REASON: expected 1, got 2\n", &noise, Some("/x/log"));
        assert!(
            shown.starts_with("REASON: expected 1, got 2\nwarning 00001\n"),
            "{shown}"
        );
        assert!(shown.ends_with("warning 02000\n"), "{shown}");
        assert!(shown.contains("/x/log"), "{shown}");
        let shown = excerpt(&noise, "REASON: on the other side\n", Some("/x/log"));
        assert!(shown.ends_with("warning 02000\nREASON: on the other side\n"), "{shown}");
    }

    #[test]
    fn the_cut_is_at_line_boundaries_and_says_how_much_was_left_out() {
        let text = numbered("line", 1000);
        let shown = excerpt(&text, "", Some("/x/log"));
        let lines: Vec<&str> = shown.lines().collect();
        let at = lines.iter().position(|line| line.starts_with('…')).expect(&shown);
        assert!(
            lines
                .iter()
                .enumerate()
                .all(|(n, line)| n == at || (line.starts_with("line ") && line.len() == 10)),
            "{shown}"
        );
        let left = 1000 - (lines.len() - 1);
        assert!(lines[at].contains(&format!(" {left} ")), "{left}: {}", lines[at]);
        assert!(lines[at].contains(&format!("{}", left * 11)), "{}", lines[at]);
        // The head has a third of the share and the tail the rest.
        assert!(at * 2 <= lines.len() - at, "{at}: {}", lines.len());
        assert!(shown.len() < LIMIT + 300);
    }

    #[test]
    fn one_line_longer_than_the_share_is_cut_inside_and_said_so() {
        let text = format!("start{}end\n", "é".repeat(LIMIT * 2));
        let shown = excerpt(&text, "", Some("/x/log"));
        assert!(shown.starts_with("starté"), "{}", &shown[..40]);
        assert!(shown.ends_with("éend\n"));
        assert!(shown.len() < LIMIT + 300);
        let inside = msg!("check.excerpt_inside_a_line", "（行の途中で切った）");
        assert!(shown.contains(&inside), "{shown}");
        assert!(!excerpt(&numbered("line", 1000), "", None).contains(&inside));
    }

    #[test]
    fn a_stage_that_passed_names_no_file_and_no_marker_looks_like_a_notice() {
        let shown = excerpt(&numbered("line", 1000), "", None);
        assert!(shown.contains(&msg!("check.excerpt_not_kept", "成功したステップの全文は保存しない")));
        assert!(!shown.lines().any(|line| line.starts_with("— ")));
    }
}
