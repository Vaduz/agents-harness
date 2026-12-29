//! The id of the conversation to continue, taken from the agent running in the target pane: the claude session record of the process, or the codex thread the terminal is talking to.
//! `--resume` needs it and stops without it; the others take it when they can.

use std::path::Path;

use crate::msg;
use crate::watch::core::sessions::codex_terminals::TerminalThread;
use crate::watch::io::processes::{PsReader, proc_cwd};
use crate::watch::io::sessions::claude::{RecordError, live_flags, read_session_record};
use crate::watch::io::sessions::codex::CodexReader;

use super::target::TargetPane;
use crate::launch::{CLAUDE, CODEX};
use crate::pane_caller::absent;
use crate::restart::args::Mode;

/// The directory of the per-process records of a running claude (conversation id, start time, pane) in the Claude home. Measured on Claude Code 2.1.283.
const SESSIONS_DIR: &str = "sessions";

/// Takes the claude conversation id from `<Claude home>/sessions/<pid>.json`, read by the reader that `harness sessions` uses. The error is the reason it cannot be taken. The session must be
/// alive by the reader's three checks (the pid can be signalled, `procStart` is the start time of the process so it is not a reused pid, and the `ps` command is claude), and the `tmux`
/// field must be the same as the target pane.
fn claude_session(pid: i64, pane_ref: &str, claude_home: &Path) -> Result<String, String> {
    let dir = claude_home.join(SESSIONS_DIR);
    let file = dir.join(format!("{pid}.json"));
    let file = file.display();
    let record = u32::try_from(pid)
        .map_err(|_| RecordError::Unreadable)
        .and_then(|pid| read_session_record(&dir, pid))
        .map_err(|why| match why {
            RecordError::Unreadable => msg!("restart.session_unreadable", "{path} を読めない", path = file),
            RecordError::NotASession => {
                msg!("restart.session_no_id", "{path} に sessionId が無い", path = file)
            }
        })?;
    let snapshot = PsReader::new().snapshot();
    if !live_flags(std::slice::from_ref(&record), &snapshot.procs, snapshot.error.is_some())[0] {
        return Err(msg!(
            "restart.session_not_live",
            "{path} のセッションが動いていない（pid にシグナルを送れない・procStart がプロセスの起動時刻と違う（pid が再利用された記録）・ps のコマンドが claude でない、のどれか）",
            path = file
        ));
    }
    if record.tmux.as_deref() != Some(pane_ref) {
        let found = record.tmux.as_deref().unwrap_or("None");
        return Err(msg!(
            "restart.session_other_pane",
            "{path} の tmux のフィールド（{found}）が対象のペイン（{pane_ref}）と違う",
            path = file,
            found = found,
            pane_ref = pane_ref
        ));
    }
    Ok(record.session_id)
}

/// Takes the codex thread id from the thread that the terminal `pid` is talking to, read by the reader that `harness sessions` uses. The error is the reason it cannot be taken.
/// codex-cli 0.162.1 holds the rollout in a `codex app-server` daemon that every terminal of the Codex home shares (measured on 2026-10-16: the terminal process itself held none, the second terminal started no daemon
/// of its own, and a terminal started with `codex resume` connected to the daemon the earlier terminal had started). So the daemon is found by the unix socket of the terminal, or by the clone below it where `ss` is
/// not there, and the thread is the one in it whose `cwd` (the first line of the rollout) is the terminal's own. Only a thread that no other terminal could be talking to is taken: a rollout left open by something
/// else is not taken for this pane's conversation, and several candidates are refused rather than guessed at (a conversation continued from the wrong thread is worse than none).
fn codex_session(pid: i64) -> Result<String, String> {
    let process_cwd = u32::try_from(pid).ok().and_then(proc_cwd);
    let snapshot = PsReader::new().snapshot();
    let found = u32::try_from(pid).map_or(TerminalThread::Nothing, |pid| {
        CodexReader::new(None).terminal_thread(&snapshot.procs, pid)
    });
    match found {
        TerminalThread::Exact(thread) => Ok(thread.meta.thread_id),
        TerminalThread::Guess { competing, .. } => Err(msg!(
            "restart.codex_many_threads",
            "{agent}（pid {pid}）の会話を、cwd が一致する {count} 個の候補から 1 つに決められない（同じ cwd で別のターミナルが動いているか、終了したターミナルの会話が残っている）。--new で再起動する",
            agent = CODEX,
            pid = pid,
            count = competing
        )),
        TerminalThread::OtherPlace(found) => Err(msg!(
            "restart.codex_other_cwd",
            "{agent}（pid {pid}）の rollout の cwd（{found}）がプロセスの cwd（{cwd}）と違う",
            agent = CODEX,
            pid = pid,
            found = found,
            cwd = process_cwd.map_or_else(absent, |cwd| cwd.display().to_string())
        )),
        TerminalThread::Nothing => Err(msg!(
            "restart.codex_no_rollout",
            "{agent}（pid {pid}）と、その接続先の app-server は、ユーザとの会話の rollout を開いていない（会話がまだ始まっていないか、/proc か ss を読めない）",
            agent = CODEX,
            pid = pid
        )),
    }
}

/// The conversation id to continue: `found` for `--resume`, and for the others whatever could be taken (empty if nothing could, which starts a new one).
/// Err if `--resume` needs it and it could not be taken; `found` carries the reason.
fn conversation_for(mode: Mode, found: Result<String, String>) -> Result<String, String> {
    match (mode, found) {
        (Mode::Resume, Err(problem)) => Err(msg!(
            "restart.no_conversation",
            "続ける会話が決まらない（{problem}）。--new で再起動する",
            problem = problem
        )),
        (_, found) => Ok(found.unwrap_or_default()),
    }
}

/// The conversation id of the target agent (empty if it cannot be taken). Err if `--resume` needs it and it cannot be taken.
pub(super) fn target_conversation(mode: Mode, target: &TargetPane) -> Result<String, String> {
    let found = if target.agent == CLAUDE {
        match crate::host_homes::from_env().claude {
            Some(home) => claude_session(target.pid, &target.pane_ref, &home),
            None => Err(msg!(
                "restart.session_unreadable",
                "{path} を読めない",
                path = format!("{SESSIONS_DIR}/{}.json", target.pid)
            )),
        }
    } else {
        codex_session(target.pid)
    };
    conversation_for(mode, found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversation_is_required_only_for_resume() {
        let missing = || Err("no session".to_string());
        assert!(
            conversation_for(Mode::Resume, missing())
                .unwrap_err()
                .contains("no session")
        );
        assert_eq!(
            conversation_for(Mode::Resume, Ok("abc".to_string())),
            Ok("abc".to_string())
        );
        // The others take what could be taken, and go on with a new conversation when nothing could. — --closed restarts the same as --new.
        for mode in [Mode::New, Mode::Closed] {
            assert_eq!(conversation_for(mode, missing()), Ok(String::new()));
            assert_eq!(conversation_for(mode, Ok("abc".to_string())), Ok("abc".to_string()));
        }
    }

    #[test]
    fn the_session_record_is_read_in_the_claude_home_that_is_given() {
        // A record of a process that is gone lies in the replaced home only. Passing example: the replaced home's record is found and read (it fails on the next check: the session is not running). Failing example (before the one
        // rule): the `.claude` under `HOME`, which holds none, was read and the record "cannot be read". The error names the file it read.
        let scratch = crate::tempdir::TempDir::new("restart-conversation-").unwrap();
        let replaced = scratch.path.join("replaced");
        let default = scratch.path.join(".claude");
        std::fs::create_dir_all(replaced.join("sessions")).unwrap();
        std::fs::create_dir_all(default.join("sessions")).unwrap();
        std::fs::write(
            replaced.join("sessions/999999999.json"),
            r#"{"pid": 999999999, "sessionId": "abc", "status": "idle", "procStart": "1"}"#,
        )
        .unwrap();
        let found = claude_session(999_999_999, "m:@0.%0", &replaced).unwrap_err();
        assert!(
            found.contains("replaced/sessions/999999999.json") && !found.contains("読めない"),
            "{found}"
        );
        let missing = claude_session(999_999_999, "m:@0.%0", &default).unwrap_err();
        assert!(
            missing.contains(".claude/sessions/999999999.json") && missing.contains("読めない"),
            "{missing}"
        );
    }
}
