//! Whether the input box of a session holds text, read from the screen of its pane. Pure: the caller runs `tmux capture-pane -e -p`.
//!
//! Measured with Claude Code 2.1.317 and codex-cli 0.165.0 (Linux, 2026-11-06): a session with half-typed text in its input box reports `idle`, and a restart brings it back with an empty box.

/// The characters of a screen line that are shown in normal intensity: the text a person typed, without the dim placeholder both CLIs draw in an empty box. `ESC [ … m` is read for `2` (dim on),
/// `0` and `22` (off); the colour introducers `38`/`48` are skipped with their operands so that `38;5;2` is not read as dim.
/// When the pane has the focus, Claude Code draws the cursor over the first character of the placeholder in reverse video (`ESC [ 7 m T ESC [ 0 ; 2 m ry …`; measured with Claude Code 2.1.325, 2026-11-15, a pane with the focus in an
/// isolated tmux server): on a line that has dim text, the characters in reverse video are that cursor and not typed text. On a line with no dim text they count, so one typed character under the cursor is still a draft.
fn visible(line: &str, keep_dim: bool) -> String {
    let mut cells: Vec<(char, bool, bool)> = Vec::new();
    let mut reverse = false;
    let mut dim = false;
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '\u{1b}' {
            cells.push((ch, dim, reverse));
            continue;
        }
        if chars.peek() != Some(&'[') {
            continue;
        }
        chars.next();
        let mut params = String::new();
        let mut last = None;
        for next in chars.by_ref() {
            if next.is_ascii_digit() || next == ';' {
                params.push(next);
            } else {
                last = Some(next);
                break;
            }
        }
        if last != Some('m') {
            continue;
        }
        let mut codes = params.split(';').map(|code| if code.is_empty() { "0" } else { code });
        while let Some(code) = codes.next() {
            match code {
                "0" => {
                    dim = false;
                    reverse = false;
                }
                "2" => dim = true,
                "22" => dim = false,
                "7" => reverse = true,
                "27" => reverse = false,
                "38" | "48" => {
                    let skip = if codes.next() == Some("5") { 1 } else { 3 };
                    for _ in 0..skip {
                        codes.next();
                    }
                }
                _ => {}
            }
        }
    }
    let has_dim = cells.iter().any(|(_, dim, _)| *dim);
    cells
        .into_iter()
        .filter(|(_, dim, reverse)| keep_dim || !(*dim || (*reverse && has_dim)))
        .map(|(ch, _, _)| ch)
        .collect()
}

fn normal_text(line: &str) -> String {
    visible(line, false)
}

/// A line that is the horizontal rule Claude Code draws above and below its input box: only `─`, or, in a session that has a name, `─` followed by the name between spaces and one more `─` at the end
/// (`──────── name ─`). A line of text that merely begins with a rule is not one: it must end with `─` as well.
fn is_rule(line: &str) -> bool {
    let text = visible(line, true);
    let text = text.trim();
    let run = text.chars().take_while(|ch| *ch == '─').count();
    if run < 10 {
        return false;
    }
    let rest: String = text.chars().skip(run).collect();
    rest.is_empty()
        || (rest.starts_with(' ') && rest.ends_with(" ─") && !rest.trim_matches(|ch| ch == ' ' || ch == '─').is_empty())
}

/// The upper rule of a session that has a name, in a pane too narrow for the long form: no `─` at all up to nine, then a space, the name as one word (cut with `…` when it does not fit) and a closing `─`
/// (` agents-harness3-worker-69… ─`). Measured with Claude Code 2.1.325 started with `--name … --remote-control` in isolated panes (2026-11-16): `─` run + name + ` ─` at 60 columns, ` agents-harness3-worker-69… ─`
/// at 29, ` agents-harness3… ─` at 19, with no `─` before the name. Such a line is a rule only above the input line (see `has_draft`): text of the log or of the box can end with ` ─` as well.
fn is_narrow_named_rule(line: &str) -> bool {
    let text = visible(line, true);
    let text = text.trim();
    let run = text.chars().take_while(|ch| *ch == '─').count();
    if run >= 10 {
        return false;
    }
    let rest: String = text.chars().skip(run).collect();
    if run > 0 && !rest.starts_with(' ') {
        return false;
    }
    let Some(name) = rest.trim().strip_suffix('─') else {
        return false;
    };
    let name = name.trim();
    !name.is_empty() && !name.contains(char::is_whitespace) && !name.contains('─')
}

/// The words that follow a "the input box cannot be read" message: the width of the pane, because a narrow pane is a reason the rule above the box cannot be read (a pane under ten columns has no rule, and a name of
/// several words is not read in a narrow pane). Empty when the width is not known.
pub fn width_note(width: Option<u32>) -> String {
    width.map_or_else(String::new, |width| {
        crate::msg!(
            "draft.width_note",
            "（ペインの幅は {width} 桁。幅が狭いと、入力欄の上の罫線を読めないことがある）",
            width = width
        )
    })
}

/// `text` with the width note after it when `unreadable` (the hold is that the input box cannot be read); `read_width` is called only then.
pub fn with_width(text: String, unreadable: bool, read_width: impl FnOnce() -> Option<u32>) -> String {
    if unreadable {
        format!("{text}{}", width_note(read_width()))
    } else {
        text
    }
}

/// Whether the text after the prompt marker is something a person typed. The marker is followed by a space or a no-break space.
fn typed_after(line: &str, marker: char) -> Option<bool> {
    let text = normal_text(line);
    let rest = text.trim_start().strip_prefix(marker)?;
    Some(
        !rest
            .trim_matches(|ch: char| ch.is_whitespace() || ch == '\u{a0}')
            .is_empty(),
    )
}

/// Whether the input box of the session on `screen` holds text (`Some(true)`), is empty (`Some(false)`), or cannot be found (None). `screen` is `tmux capture-pane -e -p` of the pane,
/// with the escape sequences, because both CLIs draw a placeholder in an empty box and only the dim attribute tells it from typed text.
///
/// - Claude Code: the box sits between the last two horizontal rules, its first line starting with `❯`; any text on the lines below it counts too. In a narrow pane the upper rule of a named session has no run of `─`
///   before the name; it is read as a rule only when the line below starts with `❯`. A screen with fewer than two rules, or a rule that none of these shapes covers, is None: it is never read as an empty box.
/// - Codex: the composer is the last line starting with `›`.
pub fn has_draft(screen: &str, agent: &str) -> Option<bool> {
    let lines: Vec<&str> = screen.lines().collect();
    if agent == "codex" {
        return lines.iter().rev().find_map(|line| typed_after(line, '›'));
    }
    let (open, close) = input_box(&lines)?;
    let inside = &lines[open + 1..close];
    let first = typed_after(inside.first()?, '❯')?;
    let below = inside[1..].iter().any(|line| !normal_text(line).trim().is_empty());
    Some(first || below)
}

/// The lines of the two rules around the input box of Claude Code (the last two rules of the screen), None when there are not two.
fn input_box(lines: &[&str]) -> Option<(usize, usize)> {
    let rules: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(at, line)| {
            is_rule(line)
                || (is_narrow_named_rule(line)
                    && lines
                        .get(at + 1)
                        .is_some_and(|next| normal_text(next).trim_start().starts_with('❯')))
        })
        .map(|(at, _)| at)
        .collect();
    match rules.as_slice() {
        [.., open, close] => Some((*open, *close)),
        _ => None,
    }
}

/// The line of the lower rule of the input box of Claude Code, only when the line under the upper rule is the input line (`❯`). `screen` may be a plain capture, without the escape sequences.
pub fn input_box_end(lines: &[&str]) -> Option<usize> {
    let (open, close) = input_box(lines)?;
    typed_after(lines[open + 1..close].first()?, '❯').map(|_| close)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host_screens::screen;

    /// A Claude Code screen as `capture-pane -e -p` gives it: the message above, then the box between two rules. `inside` is the lines of the box.
    fn claude(inside: &str) -> String {
        let rule = "\u{1b}[2m────────────────────────────\u{1b}[0m";
        format!("\u{1b}[39m● hi\n{rule}\n{inside}\n{rule}\n  ⏵⏵ auto mode on\n")
    }

    fn codex(composer: &str) -> String {
        format!("  >_ OpenAI Codex (v0.165.0)\n\u{1b}[1m›\u{1b}[0m {composer}\n  GPT-6-Sol low · repo\n")
    }

    #[test]
    fn typed_text_in_the_input_box_is_a_draft_and_an_empty_or_placeholder_box_is_not() {
        // Claude Code. Failing examples: text after the marker, and text on a second line. Passing examples: nothing, a no-break space, a dim placeholder.
        assert_eq!(has_draft(&claude("\u{1b}[39m❯\u{a0}my draft"), "claude"), Some(true));
        assert_eq!(has_draft(&claude("❯\u{a0}one\n  two"), "claude"), Some(true));
        assert_eq!(has_draft(&claude("\u{1b}[39m❯\u{a0}"), "claude"), Some(false));
        assert_eq!(has_draft(&claude("❯ "), "claude"), Some(false));
        assert_eq!(
            has_draft(&claude("❯\u{a0}\u{1b}[2mTry \"fix lint\"\u{1b}[0m"), "claude"),
            Some(false)
        );
        // A pane with the focus draws the cursor over the first character of the placeholder in reverse video (measured with Claude Code 2.1.325, 2026-11-15): that is no typed text. The passing example is above.
        // The failing examples: one typed character under the cursor (no dim text on the line), and typed text before a dim one.
        assert_eq!(
            has_draft(
                &claude(
                    "\u{1b}[39m❯\u{a0}\u{1b}[7mT\u{1b}[0;2mry\u{1b}[0m \u{1b}[2m\"write\u{1b}[0m \u{1b}[2ma\u{1b}[0m \u{1b}[2mtest\u{1b}[0m"
                ),
                "claude"
            ),
            Some(false)
        );
        assert_eq!(
            has_draft(&claude("\u{1b}[39m❯\u{a0}\u{1b}[7mx\u{1b}[0m"), "claude"),
            Some(true)
        );
        assert_eq!(
            has_draft(
                &claude("\u{1b}[39m❯\u{a0}my \u{1b}[7mx\u{1b}[0;2mry\u{1b}[0m"),
                "claude"
            ),
            Some(true)
        );
        // An earlier message in the log starts with the same marker, and is not the box: only the last two rules bound it.
        let log = format!("❯ earlier message\n{}", claude("❯ "));
        assert_eq!(has_draft(&log, "claude"), Some(false));
        // Codex. The placeholder is dim, typed text is not.
        assert_eq!(has_draft(&codex("half typed"), "codex"), Some(true));
        assert_eq!(
            has_draft(&codex("\u{1b}[2mAsk Codex to do anything\u{1b}[0m"), "codex"),
            Some(false)
        );
        assert_eq!(has_draft(&codex(""), "codex"), Some(false));
    }

    #[test]
    fn a_colour_operand_of_two_is_not_read_as_dim() {
        // `38;5;2` is the colour 2. Failing example: typed text in that colour is still typed text.
        assert_eq!(
            has_draft(&claude("\u{1b}[38;5;2m❯\u{a0}green draft"), "claude"),
            Some(true)
        );
        assert_eq!(
            has_draft(&claude("\u{1b}[38;2;1;2;3m❯\u{a0}rgb draft"), "claude"),
            Some(true)
        );
    }

    #[test]
    fn a_screen_without_an_input_box_is_not_read_as_an_empty_one() {
        assert_eq!(has_draft("", "claude"), None);
        assert_eq!(has_draft("● hi\nno rules here\n", "claude"), None);
        assert_eq!(has_draft("one rule\n────────────────────\n❯ x\n", "claude"), None);
        assert_eq!(has_draft("no composer\n", "codex"), None);
    }

    #[test]
    fn the_screens_the_cli_drew_in_a_real_pane_are_read_the_same_way() {
        // The screens as the hosts drew them (Claude Code 2.1.317 and codex-cli 0.165.0, 2026-11-06; the headers of the files say the rest).
        let claude_draft = screen("claude", "2.1.317", "input-draft");
        let claude_empty = screen("claude", "2.1.317", "input-empty");
        let codex_empty = screen("codex", "0.165.0", "input-empty");
        assert_eq!(has_draft(&claude_draft, "claude"), Some(true));
        assert_eq!(has_draft(&claude_empty, "claude"), Some(false));
        assert_eq!(has_draft(&codex_empty, "codex"), Some(false));
        // Failing example: the same Codex screen once something is typed in place of the dim placeholder.
        let typed = codex_empty.replace("\u{1b}[2mAsk Codex to do anything\u{1b}[0m", "fix the bug");
        assert_eq!(has_draft(&typed, "codex"), Some(true));
    }
    #[test]
    fn the_input_boxes_of_claude_code_2_1_332_and_codex_cli_0_171_0_are_read_empty_or_with_a_draft() {
        // The screens as the hosts drew them in isolated panes of 100 columns (2026-11-27, `capture-pane -e -p`). Passing (empty): the box of Claude with the focus cursor over its placeholder, and the Codex composer under its
        // update notice. Failing (a draft): `/clear` typed, with the command menu drawn above the box; the notice line typed, which wraps onto a second line of the box.
        assert_eq!(
            has_draft(&screen("claude", "2.1.332", "banner-empty-escapes"), "claude"),
            Some(false)
        );
        assert_eq!(
            has_draft(&screen("claude", "2.1.332", "typed-clear-escapes"), "claude"),
            Some(true)
        );
        assert_eq!(
            has_draft(&screen("claude", "2.1.332", "typed-notice-escapes"), "claude"),
            Some(true)
        );
        assert_eq!(
            has_draft(&screen("codex", "0.171.0", "banner-empty-escapes"), "codex"),
            Some(false)
        );
        assert_eq!(
            has_draft(&screen("codex", "0.171.0", "typed-notice-escapes"), "codex"),
            Some(true)
        );
    }

    #[test]
    fn a_rule_that_carries_the_name_of_the_session_is_found_and_text_drawn_like_one_is_not() {
        // A session started with a name (Claude Code 2.1.318, 2026-11-06).
        assert_eq!(
            has_draft(&screen("claude", "2.1.318", "named-input-empty"), "claude"),
            Some(false)
        );
        assert_eq!(
            has_draft(&screen("claude", "2.1.318", "named-input-draft"), "claude"),
            Some(true)
        );
        // Failing examples: the name alone with no closing rule mark, and a typed line that begins with a rule, are not rules, so the box is not found.
        assert!(!is_rule("────────────────────── name"));
        assert!(!is_rule("────────────────────── ─"));
        assert!(is_rule("────────────────────── name ─"));
    }

    #[test]
    fn the_width_of_the_pane_follows_an_unreadable_box_only_when_it_is_known() {
        assert!(width_note(Some(19)).contains("19"));
        assert_eq!(width_note(None), "");
        // The width is read only for an unreadable box.
        assert!(with_width("x".to_string(), true, || Some(29)).contains("29"));
        assert_eq!(with_width("x".to_string(), false, || panic!("not read")), "x");
    }

    #[test]
    fn the_box_under_a_name_that_uses_the_width_of_a_narrow_pane_is_read_and_a_look_alike_is_not() {
        let join = |lines: &[&str]| lines.join("\n");
        // The boxes of a named session in narrow panes (Claude Code 2.1.325 with `--name … --remote-control`, isolated panes, 2026-11-16): the upper rule has no run of `─` before the name.
        let narrow_29 = screen("claude", "2.1.325", "named-input-narrow-29");
        let narrow_29: Vec<&str> = narrow_29.lines().collect();
        let narrow_19 = screen("claude", "2.1.325", "named-input-narrow-19");
        let narrow_19: Vec<&str> = narrow_19.lines().collect();
        // Passing: the empty boxes of 29 and 19 columns, and the same with a typed line, a typed wrapped line, and the focus cursor over the placeholder.
        assert_eq!(has_draft(&join(&narrow_29), "claude"), Some(false));
        assert_eq!(has_draft(&join(&narrow_19), "claude"), Some(false));
        let typed = join(&narrow_29).replace("\u{1b}[2mTry \"edit <filepath> to...\"\u{1b}[0m", "my draft");
        assert_eq!(has_draft(&typed, "claude"), Some(true));
        let wrapped = join(&narrow_19).replace("\u{1b}[2mTry \"how do I lo…\u{1b}[0m", "one\n  two");
        assert_eq!(has_draft(&wrapped, "claude"), Some(true));
        // Failing (the box is not found, never read as empty): the named line without a `❯` line below it, the named line with no lower rule, the name line and a pane under ten columns with no name, a typed line of
        // the box that ends with ` ─` (it is not an upper rule: no `❯` follows it).
        assert_eq!(
            has_draft(&join(&[narrow_29[0], "  not an input", narrow_29[2]]), "claude"),
            None
        );
        assert_eq!(has_draft(&join(&narrow_29[..2]), "claude"), None);
        assert_eq!(has_draft(&join(&["────────", "❯ ", "────────"]), "claude"), None);
        // A quoted capture of a narrow box in the conversation above the real box (a short-lead rule followed by a `❯` line) is not the box: the box nearest the bottom is read, and its draft is seen; the same with a
        // multi-line draft under a short-lead rule. The failing example is the reading that took the quoted box (empty) instead.
        let quoted = join(&[" some-name… ─", "❯ quoted", "  last reply line"]);
        let above_empty = format!("{quoted}\n{}", join(&narrow_29));
        assert_eq!(has_draft(&above_empty, "claude"), Some(false));
        let typed_below = join(&[
            " some-name… ─",
            "❯ quoted",
            " agents-harness3-worker-69… ─",
            "❯ my draft",
            "  second line",
            narrow_29[2],
        ]);
        assert_eq!(has_draft(&typed_below, "claude"), Some(true));
        // A complete quoted box above (open, `❯` line, rule), and below it a real box whose upper rule has a shape nothing covers (a name of two words in a narrow pane): the quoted box must not be read as the box (it is
        // empty); the result is None.
        let two_words = join(&[
            " some-name… ─",
            "❯ quoted",
            "───────────────────",
            " my worker… ─",
            "❯ my draft",
            "───────────────────",
        ]);
        assert_eq!(has_draft(&two_words, "claude"), None);
        let continued = join(&[
            "────────────────────────────",
            "❯ my draft",
            "  more ─",
            "────────────────────────────",
        ]);
        assert_eq!(has_draft(&continued, "claude"), Some(true));
        assert!(
            is_narrow_named_rule(" agents-harness3… ─")
                && is_narrow_named_rule("─ name ─")
                && !is_narrow_named_rule("────────── x ─")
        );
        assert!(
            !is_narrow_named_rule("two words ─")
                && !is_narrow_named_rule(" name")
                && !is_narrow_named_rule("─name ─")
                && !is_narrow_named_rule(" ─")
        );
    }
}
