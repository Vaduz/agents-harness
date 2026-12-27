//! What can be typed at whatever is selected: the shortcut letters, how a typed line is read, and the wording shown. Pure.
//!
//! Which verbs a target has is `targets`'s decision, made from its state; this file only binds that list to a keypress and to a typed line. The verb names are
//! what a person types, so they are the same in every language; the sentences around them are messages.

use super::target_key::id_of_key;
use super::targets::WatchTarget;
use crate::msg;

/// The shortcut letter for each verb. The screen shows them as `(u)pdate`, and pressing that one letter runs it immediately. `stop` and `start` begin with the
/// same letter, so `start` takes an interior one (`st(a)rt`). No target may carry two verbs with the same shortcut: a keypress has to have exactly one meaning.
const VERB_KEYS: [(&str, char); 10] = [
    ("restart", 'r'),
    ("stop", 's'),
    ("start", 'a'),
    ("kill", 'k'),
    ("open", 'o'),
    ("update", 'u'),
    ("add", 'a'),
    ("focus", 'f'),
    ("help", 'h'),
    ("quit", 'q'),
];

fn verb_key(verb: &str) -> Option<char> {
    VERB_KEYS.iter().find(|(name, _)| *name == verb).map(|(_, key)| *key)
}

/// The verb with its shortcut bracketed (`update` -> `(u)pdate`). A verb without one is returned unchanged.
fn verb_label(verb: &str) -> String {
    let Some(key) = verb_key(verb) else {
        return verb.to_string();
    };
    match verb.find(key) {
        None => verb.to_string(),
        Some(at) => format!("{}({key}){}", &verb[..at], &verb[at + 1..]),
    }
}

/// The verb a keypress means, or None. The selected target's verbs are consulted first, then `help` and `quit`; nothing overlaps today, but this order makes what
/// is on screen win if anything ever does.
pub fn shortcut_verb(target: Option<&WatchTarget>, ch: char) -> Option<&'static str> {
    let key = ch.to_ascii_lowercase();
    if let Some(hit) = target.and_then(|target| target.verbs.iter().find(|verb| verb_key(verb) == Some(key))) {
        return Some(hit);
    }
    ["help", "quit"].into_iter().find(|verb| verb_key(verb) == Some(key))
}

/// How a typed command line is read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WatchCommand {
    None,
    Quit,
    Help,
    Run { target: WatchTarget, verb: &'static str },
    Error(String),
}

/// Reads a typed line. Only a verb is typed; the target is whatever Tab has selected. `quit`, `exit`, `q`, `help`, `?` and `h` work anywhere.
pub fn parse_watch_command(line: &str, target: Option<&WatchTarget>) -> WatchCommand {
    let verb = line.trim().to_lowercase();
    if verb.is_empty() {
        return WatchCommand::None;
    }
    match verb.as_str() {
        "quit" | "exit" | "q" => return WatchCommand::Quit,
        "help" | "?" | "h" => return WatchCommand::Help,
        _ => {}
    }
    let Some(target) = target else {
        return WatchCommand::Error(msg!(
            "watch.verbs.nothing_selected",
            "何も選んでいない - 先に Tab を押す（または help と打つ）"
        ));
    };
    if let Some(found) = target.verbs.iter().find(|candidate| **candidate == verb) {
        return WatchCommand::Run {
            target: target.clone(),
            verb: found,
        };
    }
    let can = if target.verbs.is_empty() {
        target
            .note
            .clone()
            .unwrap_or_else(|| msg!("watch.verbs.nothing", "何も無い"))
    } else {
        target.verbs.join(" | ")
    };
    WatchCommand::Error(msg!(
        "watch.verbs.does_not_apply",
        "「{verb}」は {key} に使えない（{can}）",
        verb = verb,
        key = target.key,
        can = can
    ))
}

/// The line shown under the frame: what can be done to the selected target, with the shortcut letters bracketed.
pub fn verb_hint(target: Option<&WatchTarget>) -> String {
    let Some(target) = target else {
        return msg!(
            "watch.verbs.hint_idle",
            "Tab 選択 · 上下 scroll · {help} · {quit}",
            help = verb_label("help"),
            quit = verb_label("quit")
        );
    };
    if !target.verbs.is_empty() {
        let labels: Vec<String> = target.verbs.iter().map(|verb| verb_label(verb)).collect();
        return format!("{}  {}", target.key, labels.join(" | "));
    }
    format!(
        "{}  {}",
        target.key,
        target
            .note
            .clone()
            .unwrap_or_else(|| msg!("watch.verbs.nothing_to_do", "ここですることは無い"))
    )
}

/// What `help` prints: the key bindings, and the verbs each kind of target has. Every line is kept within `HELP_WIDTH`; splitting a thought across two lines
/// is preferred to trimming the thought.
pub fn help_lines() -> Vec<String> {
    vec![
        msg!(
            "watch.help_line.keys",
            "Tab / Shift-Tab  カーソル移動 · 上下  log の pane を scroll · Esc  解除"
        ),
        msg!(
            "watch.help_line.letters",
            "( ) の中の文字を押すと、カーソルの先でその操作を実行する"
        ),
        msg!("watch.help_line.colon", "「:」を押すと、操作を最後まで打てる"),
        msg!("watch.help_line.server", "server: (r)estart | (s)top | st(a)rt"),
        msg!(
            "watch.help_line.others",
            "session: (r)estart | (s)top · service: (o)pen · tool: (u)pdate"
        ),
        msg!(
            "watch.help_line.restart_1",
            "session の (r)estart = SIGTERM を送り、resume の行を同じ tmux の"
        ),
        msg!(
            "watch.help_line.restart_2",
            "ペインに打ち直す。tmux の外のセッションは、その行にそう書く"
        ),
        msg!(
            "watch.help_line.focus",
            "log の pane: (f)ocus で枠いっぱいに広げ、もう一度で戻る"
        ),
        msg!(
            "watch.help_line.ssh",
            "ssh: (a)dd  ここで ssh-add を実行する（agent に鍵が無いときだけ出る）"
        ),
        msg!("watch.help_line.anywhere", "どこでも: (h)elp | (q)uit"),
    ]
}

/// The name shown while a verb runs, so the line says what is being waited on. The kind prefix (`server:`) is dropped because the screen already makes it obvious.
pub fn action_label(target: &WatchTarget, verb: &str) -> String {
    format!("{verb} {}", id_of_key(&target.key))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch::core::targets::TargetKind;
    use crate::watch::core::text_width::display_width;

    fn target(key: &str, kind: TargetKind, verbs: &[&'static str], note: Option<&str>) -> WatchTarget {
        WatchTarget {
            key: key.to_string(),
            kind,
            id: id_of_key(key).to_string(),
            verbs: verbs.to_vec(),
            note: note.map(str::to_string),
            pid: None,
            url: None,
            pane: None,
            resume: None,
        }
    }

    fn web() -> WatchTarget {
        target("server:web", TargetKind::Server, &["restart", "stop"], None)
    }

    #[test]
    fn a_verb_the_target_has_passes_straight_through_ignoring_case_and_space() {
        assert_eq!(
            parse_watch_command("  Restart ", Some(&web())),
            WatchCommand::Run {
                target: web(),
                verb: "restart"
            }
        );
    }

    #[test]
    fn quit_and_help_work_anywhere_and_an_empty_line_does_nothing() {
        assert_eq!(parse_watch_command("quit", None), WatchCommand::Quit);
        assert_eq!(parse_watch_command("exit", None), WatchCommand::Quit);
        assert_eq!(parse_watch_command("q", Some(&web())), WatchCommand::Quit);
        assert_eq!(parse_watch_command("help", None), WatchCommand::Help);
        assert_eq!(parse_watch_command("?", Some(&web())), WatchCommand::Help);
        assert_eq!(parse_watch_command("   ", Some(&web())), WatchCommand::None);
    }

    #[test]
    fn a_verb_that_cannot_run_is_refused_with_the_reason() {
        // Failing examples: nothing selected says to press Tab; a verb the target lacks lists the ones it has; a target with no verbs gives its reason.
        let WatchCommand::Error(message) = parse_watch_command("restart", None) else {
            panic!("no error")
        };
        assert!(message.contains("Tab"), "{message}");
        let WatchCommand::Error(message) = parse_watch_command("update", Some(&web())) else {
            panic!("no error")
        };
        assert!(
            message.contains("restart | stop") && message.contains("server:web"),
            "{message}"
        );
        let mine = target(
            "session:222",
            TargetKind::Session,
            &[],
            Some("this is the session running the watcher"),
        );
        let WatchCommand::Error(message) = parse_watch_command("stop", Some(&mine)) else {
            panic!("no error")
        };
        assert!(message.contains("this is the session running the watcher"), "{message}");
    }

    #[test]
    fn labels_bracket_the_shortcut_and_leave_other_verbs_alone() {
        for (verb, label) in [
            ("restart", "(r)estart"),
            ("stop", "(s)top"),
            ("kill", "(k)ill"),
            ("open", "(o)pen"),
            ("update", "(u)pdate"),
            ("add", "(a)dd"),
            ("help", "(h)elp"),
            ("quit", "(q)uit"),
            ("start", "st(a)rt"),
            ("focus", "(f)ocus"),
            ("frobnicate", "frobnicate"),
        ] {
            assert_eq!(verb_label(verb), label);
        }
    }

    #[test]
    fn a_keypress_resolves_against_the_verbs_the_target_has() {
        let admin = target("server:admin", TargetKind::Server, &["start"], None);
        assert_eq!(shortcut_verb(Some(&web()), 'r'), Some("restart"));
        assert_eq!(shortcut_verb(Some(&web()), 'S'), Some("stop"));
        assert_eq!(shortcut_verb(Some(&admin), 'a'), Some("start"));
        let tool = target("tool:claude", TargetKind::Tool, &["update"], None);
        assert_eq!(shortcut_verb(Some(&tool), 'u'), Some("update"));
        // Failing examples: a letter whose verb the target lacks (s on a stopped server) and an unknown letter fall through; help and quit answer with nothing selected.
        assert_eq!(shortcut_verb(Some(&admin), 's'), None);
        assert_eq!(shortcut_verb(Some(&admin), 'r'), None);
        assert_eq!(shortcut_verb(Some(&web()), 'z'), None);
        assert_eq!(shortcut_verb(None, 'h'), Some("help"));
        assert_eq!(shortcut_verb(None, 'q'), Some("quit"));
    }

    #[test]
    fn no_target_carries_two_verbs_with_one_shortcut() {
        // The shortcut letters are unique except the pair that never share a target: add (ssh) and start (server).
        let mut seen = std::collections::BTreeMap::new();
        for (verb, key) in VERB_KEYS {
            seen.entry(key).or_insert_with(Vec::new).push(verb);
        }
        let clashes: Vec<_> = seen.into_iter().filter(|(_, verbs)| verbs.len() > 1).collect();
        assert_eq!(clashes, [('a', vec!["start", "add"])]);
    }

    #[test]
    fn the_hint_shows_the_bindings_the_verbs_and_the_reason() {
        assert!(verb_hint(None).contains("Tab") && verb_hint(None).contains("(q)uit"));
        assert_eq!(verb_hint(Some(&web())), "server:web  (r)estart | (s)top");
        assert_eq!(
            verb_hint(Some(&target("pane:event", TargetKind::Pane, &["focus"], None))),
            "pane:event  (f)ocus"
        );
        let mine = target(
            "session:222",
            TargetKind::Session,
            &[],
            Some("this is the session running the watcher"),
        );
        assert!(verb_hint(Some(&mine)).contains("this is the session running the watcher"));
    }

    /// The width every help line is written to fit. Eighty, and the reason is other people's terminals: these lines are printed inside the frame (where anything
    /// longer wraps and costs a row), in `--help` (indented by two), and in the README (which scrolls sideways past about ninety). It is asserted as a table
    /// rather than left to whoever edits the wording next.
    const HELP_WIDTH: usize = 80;

    #[test]
    fn every_help_line_fits_in_eighty_columns_even_after_the_help_text_indents_it() {
        let lines = help_lines();
        for (at, line) in lines.iter().enumerate() {
            assert!(display_width(line) <= HELP_WIDTH, "line {}: {line}", at + 1);
        }
        let widest = lines.iter().map(|line| display_width(line)).max().unwrap();
        assert!(widest + 2 <= HELP_WIDTH, "{widest}");
        // Nothing is said twice, so a split line is a continuation and not a repeat.
        let unique: std::collections::BTreeSet<&String> = lines.iter().collect();
        assert_eq!(unique.len(), lines.len());
        let text = lines.join("\n");
        for word in ["Tab", "(r)estart", "(o)pen", "(u)pdate", "(q)uit"] {
            assert!(text.contains(word), "{word}");
        }
    }

    #[test]
    fn the_action_label_drops_only_the_first_prefix() {
        assert_eq!(
            action_label(
                &target("server:admin", TargetKind::Server, &["restart"], None),
                "restart"
            ),
            "restart admin"
        );
        assert_eq!(
            action_label(
                &target("session:claude:4321", TargetKind::Session, &["stop"], None),
                "stop"
            ),
            "stop claude:4321"
        );
    }
}
