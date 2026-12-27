//! Looking at the local **ssh-agent**.
//!
//! One command is read, `ssh-add -l`; making sense of it is `core::ssh_agent`. The rules are the same as for the tool versions: always a time limit, a row
//! even when it cannot be read, and within the minute the previous answer stands. Adding a key is a verb (`tool_actions::ssh_add`), not a read.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::msg;
use crate::process::{self, Failure};
use crate::watch::core::ssh_agent::{parse_ssh_add_list, unknown_ssh_agent};
use crate::watch::core::types::machine::SshAgentCard;

/// The limit on `ssh-add -l` (seconds).
const LIST_TIMEOUT_SECONDS: u64 = 5;
/// How long the card is kept before it is read again: a minute.
pub const TTL_MS: i64 = 60_000;

/// Set when a key was just added: waiting out the minute would leave the screen saying there is no key for a minute after one was typed in.
static STALE: AtomicBool = AtomicBool::new(false);

/// Tells the ssh-agent reader that what it read may have changed.
pub fn mark_stale() {
    STALE.store(true, Ordering::SeqCst);
}

/// Runs `command args` (`ssh-add -l`) once. **Never fails**: what cannot be read becomes an `Unknown` card.
fn read_agent(command: &str, args: &[&str]) -> SshAgentCard {
    let cwd = std::env::current_dir().unwrap_or_else(|_| Path::new(".").to_path_buf());
    match process::timed::run(Path::new(command), args, &cwd, LIST_TIMEOUT_SECONDS) {
        // An exit code is itself the state (0 keys, 1 none, 2 no agent). No code means the command was killed by a signal.
        Ok(done) => match done.code {
            Some(code) => {
                let output = format!("{}{}", done.stdout, done.stderr);
                parse_ssh_add_list(code, &output)
            }
            None => unknown_ssh_agent(&msg!("watch.ssh.signalled", "ssh-add が signal で終わった")),
        },
        Err(Failure::Spawn(error)) => unknown_ssh_agent(&error.to_string()),
        Err(Failure::Timeout) => unknown_ssh_agent(&msg!(
            "watch.ssh.timeout",
            "ssh-add が {seconds} 秒で終わらなかった",
            seconds = LIST_TIMEOUT_SECONDS
        )),
    }
}

/// The reader of the ssh-agent card. It owns the cache, so one of these per `harness watch`.
pub struct SshAgent {
    command: String,
    ttl_ms: i64,
    cache_at_ms: Option<i64>,
}

impl SshAgent {
    pub fn new() -> SshAgent {
        SshAgent::with_command("ssh-add", TTL_MS)
    }

    fn with_command(command: &str, ttl_ms: i64) -> SshAgent {
        SshAgent {
            command: command.to_string(),
            ttl_ms,
            cache_at_ms: None,
        }
    }

    /// The card read at `now_ms`, or None while the previous answer is still fresh (the caller keeps what it has).
    pub fn card(&mut self, now_ms: i64) -> Option<SshAgentCard> {
        self.card_with(now_ms, STALE.swap(false, Ordering::SeqCst))
    }

    fn card_with(&mut self, now_ms: i64, stale: bool) -> Option<SshAgentCard> {
        if !stale && self.cache_at_ms.is_some_and(|at| now_ms - at < self.ttl_ms) {
            return None;
        }
        self.cache_at_ms = Some(now_ms);
        Some(read_agent(&self.command, &["-l"]))
    }
}

impl Default for SshAgent {
    fn default() -> SshAgent {
        SshAgent::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch::core::types::machine::SshState;

    /// A script standing in for `ssh-add`: it prints `output` and exits with `code`.
    fn fake(name: &str, code: i32, output: &str) -> (std::path::PathBuf, String) {
        let dir = std::env::temp_dir().join(format!("agents-harness-ssh-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("ssh-add");
        crate::process::test_exec::write_exec(&path, &format!("#!/bin/sh\nprintf '%b' '{output}'\nexit {code}\n"));
        (dir, path.display().to_string())
    }

    #[test]
    fn the_exit_code_of_ssh_add_decides_the_state_in_all_four_cases() {
        for (code, output, state, keys) in [
            (0, "256 SHA256:abc a (ED25519)\n", SshState::Loaded, 1),
            (1, "The agent has no identities.\n", SshState::Empty, 0),
            (
                2,
                "Could not open a connection to your authentication agent.\n",
                SshState::NoAgent,
                0,
            ),
            (3, "something else\n", SshState::Unknown, 0),
        ] {
            let (dir, command) = fake(&format!("code{code}"), code, &output.replace('\n', "\\n"));
            let card = read_agent(&command, &["-l"]);
            assert_eq!((card.state, card.keys), (state, keys), "exit {code}: {card:?}");
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn a_missing_ssh_add_keeps_the_row_as_unknown() {
        // Failing example: a command that cannot be started is a row with the reason, not a dropped row and not "no agent".
        let card = read_agent("/nonexistent/agents-harness-ssh-add", &["-l"]);
        assert_eq!(card.state, SshState::Unknown);
        assert!(card.error.is_some());
    }

    #[test]
    fn the_card_is_kept_for_a_minute_and_a_just_added_key_reads_it_again() {
        let (dir, command) = fake("ttl", 1, "");
        let mut agent = SshAgent::with_command(&command, TTL_MS);
        assert_eq!(agent.card_with(0, false).map(|card| card.state), Some(SshState::Empty));
        assert_eq!(agent.card_with(TTL_MS - 1, false), None);
        assert!(agent.card_with(TTL_MS - 1, true).is_some(), "a key was just added");
        assert!(agent.card_with(TTL_MS - 1 + TTL_MS, false).is_some());
        let _ = std::fs::remove_dir_all(dir);
    }
}
