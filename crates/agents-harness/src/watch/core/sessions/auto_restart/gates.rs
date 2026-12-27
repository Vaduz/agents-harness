//! What stops an automatic restart even when a session is idle and behind: text typed in the input box that a restart would discard, and flags that a restart would not carry. Pure: the caller reads
//! the screen and the argv.
//!
//! Measured with Claude Code 2.1.317 and codex-cli 0.165.0 (Linux, 2026-11-06): a session with half-typed text in its input box reports `idle`, and a restart (SIGTERM, then `--resume`/`resume`) brings it back with an
//! empty box. A session started as `claude --model haiku --effort low` and resumed as `claude --resume <id>` came back with effort `medium`.

use super::draft::has_draft;
use crate::restart::start_command::launches_agent;

/// Why a session that qualifies is left alone for now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Hold {
    /// Something is typed in the input box.
    Draft,
    /// The input box could not be found on the screen (or the screen could not be read): not knowing is not a reason to discard text.
    DraftUnreadable,
    /// The session carries no role, and its argv holds more than the resume selector, so a restart (which has only the resume line) would lose these.
    FlagsLost(Vec<String>),
    /// This many messages (`harness message`) are pending for the session. The hook that delivers them belongs to the process that would be stopped, and the new process starts one only when its first
    /// turn ends, so they would wait until then.
    PendingMessages(usize),
    /// The argv could not be read (no `/proc`), so what a restart would lose is unknown.
    ArgvUnreadable,
    /// The pane's start command (this text) launches the agent, so a restart would run it again with no `AGENT_ROLE`, and type the launch line into the new agent's input box
    /// (→ docs/decisions/restart.md#起動コマンドにエージェントを起動する行を持つペインは再起動しない). Held, not settled: the pane is looked at again after the user rebuilds it.
    StartCommand(String),
}

/// Whether `arg` is a resume selector for Claude (`-r`, `--resume`, `-c`, `--continue`), which the dashboard's resume line expresses.
fn is_claude_selector(arg: &str) -> bool {
    matches!(arg, "-r" | "--resume" | "-c" | "--continue") || arg.starts_with("--resume=")
}

/// The arguments of a session without a role that a restart by its resume line (`claude --resume <id>` / `codex resume <id>`) would lose. `argv` includes the program as its first word.
/// Everything except the resume selector and its conversation id counts: the model, effort, advisor and `--remote-control` of a hand-started session are not in the resume line.
pub fn lost_flags(argv: &[String], agent: &str) -> Vec<String> {
    let rest = argv.get(1..).unwrap_or_default();
    if agent == "codex" {
        // `codex resume <id>` is what the resume line is; the subcommand and its one id stay, whatever comes before them is lost.
        let kept = match rest {
            [.., resume, id] if resume == "resume" && !id.starts_with('-') => 2,
            [resume] if resume == "resume" => 1,
            _ => 0,
        };
        return rest[..rest.len() - kept].to_vec();
    }
    let mut lost = Vec::new();
    let mut follows_selector = false;
    for arg in rest {
        let kept = if is_claude_selector(arg) {
            follows_selector = matches!(arg.as_str(), "-r" | "--resume");
            true
        } else {
            let id = follows_selector && !arg.starts_with('-');
            follows_selector = false;
            id
        };
        if !kept {
            lost.push(arg.clone());
        }
    }
    lost
}

/// Decides a session without further reading: `Ok` when nothing stops the restart. `screen` is None when the screen could not be read; `pending` is the number of pending messages for the session. A session with a role reuses its running argv (the harness
/// restart does the same), so only a session without one is held for its flags. `start_command` is the pane's start command (None when unreadable, which holds nothing).
pub fn check(
    agent: &str,
    has_role: bool,
    argv: &[String],
    screen: Option<&str>,
    pending: usize,
    start_command: Option<&str>,
) -> Result<(), Hold> {
    if let Some(start) = start_command.filter(|start| launches_agent(start)) {
        return Err(Hold::StartCommand(start.to_string()));
    }
    if pending > 0 {
        return Err(Hold::PendingMessages(pending));
    }
    if !has_role {
        if argv.is_empty() {
            return Err(Hold::ArgvUnreadable);
        }
        let lost = lost_flags(argv, agent);
        if !lost.is_empty() {
            return Err(Hold::FlagsLost(lost));
        }
    }
    match screen.and_then(|screen| has_draft(screen, agent)) {
        Some(false) => Ok(()),
        Some(true) => Err(Hold::Draft),
        None => Err(Hold::DraftUnreadable),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_string).collect()
    }

    /// A Claude Code screen as `capture-pane -e -p` gives it: the message above, then the box between two rules. `inside` is the lines of the box.
    fn claude(inside: &str) -> String {
        let rule = "\u{1b}[2m────────────────────────────\u{1b}[0m";
        format!("\u{1b}[39m● hi\n{rule}\n{inside}\n{rule}\n  ⏵⏵ auto mode on\n")
    }

    #[test]
    fn a_session_without_a_role_is_held_for_every_argument_the_resume_line_does_not_carry() {
        // Passing examples: nothing but the program, and the resume selector with or without an id, for both CLIs.
        for line in [
            "claude",
            "claude -r",
            "claude --resume abc",
            "claude -c",
            "claude --resume=abc",
            "/x/versions/2.1.317 -r abc",
        ] {
            assert!(lost_flags(&words(line), "claude").is_empty(), "{line}");
        }
        for line in ["codex", "codex resume abc"] {
            assert!(lost_flags(&words(line), "codex").is_empty(), "{line}");
        }
        // Failing examples: the flags a hand-started session carries.
        assert_eq!(
            lost_flags(&words("claude --model opus -r abc"), "claude"),
            ["--model", "opus"]
        );
        assert_eq!(
            lost_flags(&words("claude -r --remote-control"), "claude"),
            ["--remote-control"]
        );
        assert_eq!(
            lost_flags(&words("claude fix the bug"), "claude"),
            ["fix", "the", "bug"]
        );
        assert_eq!(
            lost_flags(&words("codex -m gpt-6 resume abc"), "codex"),
            ["-m", "gpt-6"]
        );
        assert_eq!(lost_flags(&words("codex --yolo"), "codex"), ["--yolo"]);
    }

    #[test]
    fn the_gate_holds_a_draft_lost_flags_an_unreadable_argv_and_an_unreadable_screen() {
        let empty = claude("❯ ");
        let argv = words("claude -r abc");
        assert_eq!(check("claude", false, &argv, Some(&empty), 0, None), Ok(()));
        assert_eq!(
            check("claude", false, &argv, Some(&claude("❯ typed")), 0, None),
            Err(Hold::Draft)
        );
        assert_eq!(check("claude", false, &argv, None, 0, None), Err(Hold::DraftUnreadable));
        assert_eq!(
            check("claude", false, &[], Some(&empty), 0, None),
            Err(Hold::ArgvUnreadable)
        );
        assert_eq!(
            check(
                "claude",
                false,
                &words("claude --model opus -r abc"),
                Some(&empty),
                0,
                None
            ),
            Err(Hold::FlagsLost(words("--model opus")))
        );
        // A session with a role reuses its argv, so its flags do not hold it; its draft still does.
        let flags = words("claude --model opus --effort xhigh --advisor fable");
        assert_eq!(check("claude", true, &flags, Some(&empty), 0, None), Ok(()));
        assert_eq!(check("claude", true, &[], Some(&empty), 0, None), Ok(()));
        assert_eq!(
            check("claude", true, &flags, Some(&claude("❯ typed")), 0, None),
            Err(Hold::Draft)
        );
        // The pane's start command that launches the agent holds the session, whatever else is clear (the form measured in a pane of a downstream repository). Passing examples: no start command, one that could not be read,
        // a bare shell, and a wrapper that ends in a shell.
        let launching = r#"zsh -ic "claude -r abc --model opus; exec zsh""#;
        assert_eq!(
            check("claude", true, &flags, Some(&empty), 0, Some(launching)),
            Err(Hold::StartCommand(launching.to_string()))
        );
        for start in [None, Some(""), Some("zsh"), Some("env FOO=1 zsh -i")] {
            assert_eq!(
                check("claude", true, &flags, Some(&empty), 0, start),
                Ok(()),
                "{start:?}"
            );
        }
        // A pending message holds the session, whatever else is clear.
        assert_eq!(
            check("claude", true, &flags, Some(&empty), 2, None),
            Err(Hold::PendingMessages(2))
        );
    }
}
