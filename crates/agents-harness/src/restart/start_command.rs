//! The start command of a pane that a restart cannot use (→ docs/decisions/restart.md#起動コマンドにエージェントを起動する行を持つペインは再起動しない).
//!
//! A restart ends the agent with `respawn-pane -k` given no command, then types the launch line into the shell that comes up. Without a command, tmux runs the command the pane was created
//! (or last respawned) with, so for a pane started as `zsh -ic "claude …; exec zsh"` the first thing that runs is that command's `claude`, with no `AGENT_ROLE` (the `-e` of a
//! hand-typed `respawn-pane` is not remembered), and the launch line is then typed into that new agent's input box (measured on tmux 3.4: a command-less `respawn-pane -k` re-ran the start command, and a
//! `respawn-pane -k` given a shell replaced `pane_start_command` with it). The restart is refused when the start command launches an agent. An empty start command (the layout `harness start`
//! opens: tmuxp types the line into the default shell), a bare shell, and a wrapper that ends in a shell (`env FOO=1 zsh`) keep working, so only a command that launches `claude` or `codex` is refused.
//! A command that hides the launch in a script (`bash -c "$(cat launcher)"`) cannot be seen from the string, and is not refused.

use crate::msg;
use crate::pyshlex;

/// The programs a start command must not launch.
const AGENTS: &[&str] = &["claude", "codex"];
/// Words that stand before the program of a command and leave the next word in the program's place (`env`, `exec`, …).
const PREFIXES: &[&str] = &["env", "exec", "command", "nohup", "time", "sudo", "nice", "builtin"];
/// How many strings inside strings are read (`zsh -c "bash -c 'claude'"` is 2).
const DEPTH: usize = 4;

/// Whether `word` is `NAME=value`.
fn is_assignment(word: &str) -> bool {
    let Some((name, _)) = word.split_once('=') else {
        return false;
    };
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

/// Whether `word` is a bundle of short options that includes `c` (`-c`, `-ic`, `-lc`): the word after it is the shell's command string.
fn takes_command_string(word: &str) -> bool {
    word.strip_prefix('-')
        .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|ch| ch.is_ascii_alphabetic()) && rest.contains('c'))
}

/// Whether `word` is only separator punctuation (`;`, `&&`, `|`, `(`).
fn is_separator(word: &str) -> bool {
    !word.is_empty() && word.chars().all(|ch| "();<>|&".contains(ch))
}

/// Whether the program of `word` is an agent (`claude`, `/x/bin/claude`).
fn is_agent(word: &str) -> bool {
    let name = word.rsplit('/').next().unwrap_or(word);
    AGENTS.contains(&name)
}

/// The scan of one string: an agent in the place of a program, or in the string a shell takes with `-c`. A word that holds whitespace is read as a string of its own.
fn scan(text: &str, depth: usize) -> bool {
    if depth == 0 {
        return false;
    }
    let Ok(words) = pyshlex::split(text) else {
        return false;
    };
    let mut program = true;
    let mut command_string = false;
    for word in &words {
        if std::mem::take(&mut command_string) {
            if scan(word, depth - 1) || is_agent(word) {
                return true;
            }
            program = false;
            continue;
        }
        if is_separator(word) {
            program = true;
            continue;
        }
        if word.contains(char::is_whitespace) {
            if scan(word, depth - 1) {
                return true;
            }
            program = false;
            continue;
        }
        if program {
            if is_assignment(word) || PREFIXES.contains(&word.as_str()) || word.starts_with('-') {
                continue;
            }
            if is_agent(word) {
                return true;
            }
            program = false;
        }
        command_string = takes_command_string(word);
    }
    false
}

/// Whether the start command (`#{pane_start_command}`, the text tmux prints: a command given as one string is printed as one quoted word, and one given as words is printed word by word) launches an agent.
/// An empty text is not: tmux prints nothing for a pane that was opened without a command.
pub fn launches_agent(start_command: &str) -> bool {
    !start_command.trim().is_empty() && scan(start_command, DEPTH)
}

/// The reason to stop a restart of `pane` when its start command launches an agent. `start_command` is None when the pane has none. A tmux that does not say stops the restart before this
/// (→ docs/decisions/architecture.md#tmux-が答えないことは無いことと分ける).
/// `line` is the launch line the restart would have typed (None where the caller has none, as the watch's check before it builds one); it is put in the reason so that it can be typed by hand into the rebuilt pane.
pub fn refusal(pane: &str, start_command: Option<&str>, line: Option<&str>) -> Option<String> {
    let start = start_command.filter(|text| launches_agent(text))?;
    let reason = msg!(
        "restart.start_command",
        "ペイン {pane} の起動コマンド（{start}）に、エージェントを起動する行があるので、再起動しない。再起動すると、tmux がこのコマンドを役割の環境変数（AGENT_ROLE）なしで実行し直し、入力する起動の行がその新しいエージェントの入力欄に残る。ペインを対話シェルで起動し直し（tmux respawn-pane -k -t {pane} <シェル>）、そこで起動の行を入力してエージェントを起動してから再起動する",
        pane = pane,
        start = start
    );
    Some(match line {
        Some(line) => msg!(
            "restart.start_command_line",
            "{reason}。入力する起動の行: {line}",
            reason = reason,
            line = line
        ),
        None => reason,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What tmux 3.4 prints as `#{pane_start_command}`, measured on a throwaway server: a command given as one string, as words, and with no command.
    #[test]
    fn a_start_command_that_launches_an_agent_is_told_from_one_that_does_not() {
        // Failing examples (launches an agent): the measured downstream-repository form (the whole command as one quoted word), the same as words, the forms with env, a path, a prefix word, a second command and Codex.
        for start in [
            r#""zsh -ic \"claude -r 0123 --model opus --append-system-prompt \\\"$(cat .agents/harness/prompts/organizer.md)\\\"; exec zsh\"""#,
            r#"zsh -ic "claude -r 0123 --model opus; exec zsh""#,
            r#"zsh -ic "AGENT_ROLE=organizer claude -r 0123; exec zsh""#,
            r#"zsh -ic "env AGENT_ROLE=worker /home/u/.local/bin/claude -r 0123; exec zsh""#,
            "zsh -ic claude",
            r#"bash -lc "cd /work && exec claude --resume 0123""#,
            r#"zsh -ic "codex resume 0123; exec zsh""#,
            r#""bash -c \"zsh -ic 'claude'\"""#,
            "claude -r 0123",
            "env FOO=1 claude",
        ] {
            assert!(launches_agent(start), "{start}");
        }
        // Passing examples (the forms that restart today): no command (empty), a bare shell, a shell with flags, and a wrapper that ends in a shell, one with a path that has the agent's name,
        // and a command string that does not launch an agent.
        for start in [
            "",
            "   ",
            "zsh",
            "/usr/bin/zsh -l",
            "bash --norc",
            "env FOO=1 zsh",
            "direnv exec . zsh",
            r#"zsh -ic "cd ~/work/claude && exec zsh""#,
            r#"zsh -ic "vim claude.md""#,
            r#"zsh -ic "echo codex""#,
            r#"zsh -c "tail -f /tmp/claude.log""#,
            r#"bash -c "$(cat launcher)""#,
            r#"zsh -ic "unclosed"#,
        ] {
            assert!(!launches_agent(start), "{start:?}");
        }
    }

    #[test]
    fn the_refusal_names_the_pane_and_the_command_and_an_unreadable_command_refuses_nothing() {
        let start = r#"zsh -ic "claude -r 0123; exec zsh""#;
        let text = refusal("%7", Some(start), None).expect("refused");
        assert!(
            text.contains("%7") && text.contains(start) && !text.contains("起動の行:"),
            "{text}"
        );
        // The launch line is added when the caller has it.
        let line = "AGENT_ROLE=organizer claude --model haiku --resume 0123";
        let text = refusal("%7", Some(start), Some(line)).expect("refused");
        assert!(text.ends_with(&format!("入力する起動の行: {line}")), "{text}");
        // Passing examples: not read, empty, a bare shell.
        assert_eq!(refusal("%7", None, Some(line)), None);
        assert_eq!(refusal("%7", Some(""), Some(line)), None);
        assert_eq!(refusal("%7", Some("zsh"), Some(line)), None);
    }
}
