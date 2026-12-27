//! Whether doctor colors its output for people, and the colors.

/// Whether to use color. It is used only when printing to a terminal. It is not used when `NO_COLOR` is set to a
/// non-empty value or when `TERM=dumb`.
pub fn use_color(is_terminal: bool) -> bool {
    color_wanted(
        is_terminal,
        std::env::var("NO_COLOR").ok().as_deref(),
        std::env::var("TERM").ok().as_deref(),
    )
}

/// Whether to use color (not used when `NO_COLOR` is non-empty or `TERM=dumb`; otherwise only on a terminal).
fn color_wanted(is_terminal: bool, no_color: Option<&str>, term: Option<&str>) -> bool {
    if no_color.is_some_and(|value| !value.is_empty()) || term == Some("dumb") {
        return false;
    }
    is_terminal
}

/// The color of a value (ANSI SGR). The name of the value stays as it is, and the color is only added as a mark.
pub(crate) fn paint(text: &str, style: &str, color: bool) -> String {
    let code = match style {
        "pass" | "implemented" => "32",
        "fail" | "defect" => "1;31",
        "partial" => "33",
        _ => "2",
    };
    if color && !text.is_empty() {
        format!("\u{1b}[{code}m{text}\u{1b}[0m")
    } else {
        text.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Failing and passing examples: NO_COLOR (non-empty) and TERM=dumb give no color even on a terminal. No color if
    // not a terminal.
    #[test]
    fn color_follows_no_color_and_terminal() {
        assert!(color_wanted(true, None, Some("xterm")));
        assert!(color_wanted(true, Some(""), None));
        assert!(!color_wanted(true, Some("1"), Some("xterm")));
        assert!(!color_wanted(true, None, Some("dumb")));
        assert!(!color_wanted(false, None, Some("xterm")));
    }
}
