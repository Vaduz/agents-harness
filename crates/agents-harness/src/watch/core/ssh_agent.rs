//! The ssh-agent row: reading `ssh-add -l`'s exit code and output, and the words for it. Pure; running `ssh-add` itself lives in `io`.

use super::types::machine::{SshAgentCard, SshState};
use crate::msg;

/// Reads the state from what `ssh-add -l` exited with and said.
///
/// The exit code is OpenSSH's promise (0 = keys, 1 = none, 2 = no agent to reach), which is why none of this leans on the wording
/// (`The agent has no identities.`): that is translated. One key is one line, so the line count is the number of keys.
pub fn parse_ssh_add_list(code: i32, output: &str) -> SshAgentCard {
    let lines: Vec<&str> = output.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
    let first = lines.first().map(|line| (*line).to_string());
    match code {
        0 => SshAgentCard {
            state: if lines.is_empty() {
                SshState::Empty
            } else {
                SshState::Loaded
            },
            keys: u32::try_from(lines.len()).unwrap_or(u32::MAX),
            error: None,
        },
        1 => SshAgentCard {
            state: SshState::Empty,
            keys: 0,
            error: None,
        },
        2 => SshAgentCard {
            state: SshState::NoAgent,
            keys: 0,
            error: Some(first.unwrap_or_else(|| msg!("watch.ssh.cannot_connect", "ssh-agent に接続できない"))),
        },
        other => SshAgentCard {
            state: SshState::Unknown,
            keys: 0,
            error: Some(
                first.unwrap_or_else(|| msg!("watch.ssh.list_exited", "ssh-add -l が {code} で終わった", code = other)),
            ),
        },
    }
}

/// The card for an `ssh-add` that could not be run or finished without an exit code (missing, cut off, killed by a signal). The row survives: dropping it
/// would hide that nothing is being read.
pub fn unknown_ssh_agent(reason: &str) -> SshAgentCard {
    SshAgentCard {
        state: SshState::Unknown,
        keys: 0,
        error: Some(reason.to_string()),
    }
}

/// The line that says what the agent holds.
pub fn ssh_agent_summary(card: &SshAgentCard) -> String {
    match card.state {
        SshState::Loaded => msg!(
            "watch.ssh.loaded",
            "ssh-agent: キーが {keys} 個登録されている",
            keys = card.keys
        ),
        SshState::Empty => msg!(
            "watch.ssh.empty",
            "ssh-agent: キーが登録されていない · SSH 経由の git は失敗する"
        ),
        SshState::NoAgent => msg!(
            "watch.ssh.no_agent",
            "ssh-agent: 接続できない（{reason}）",
            reason = card
                .error
                .clone()
                .unwrap_or_else(|| msg!("watch.ssh.no_agent_reason", "agent が無い"))
        ),
        SshState::Unknown => msg!(
            "watch.ssh.unknown",
            "ssh-agent: 不明（{reason}）",
            reason = card
                .error
                .clone()
                .unwrap_or_else(|| msg!("watch.ssh.unknown_reason", "ssh-add を起動できない"))
        ),
    }
}

/// Whether it makes sense to offer adding a key. In `NoAgent` there is nowhere to add it, so the offer would go nowhere.
pub fn ssh_agent_needs_key(card: &SshAgentCard) -> bool {
    card.state == SshState::Empty
}

/// Whether the watch asks, now, to add a key. Asked only when the setting says so, on a terminal (`ssh-add` reads the keyboard itself), for an agent that holds
/// no key, and only once per watch: `asked` is whether the question was already shown. An agent that was not reachable at the start and shows up empty later
/// is asked about then, because `asked` is still false. `--once` never builds the loop that calls this, so it never asks.
pub fn should_offer_key(ask: bool, terminal: bool, asked: bool, card: &SshAgentCard) -> bool {
    ask && terminal && !asked && ssh_agent_needs_key(card)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(state: SshState, keys: u32, error: Option<&str>) -> SshAgentCard {
        SshAgentCard {
            state,
            keys,
            error: error.map(str::to_string),
        }
    }

    #[test]
    fn the_exit_code_decides_the_state_and_the_wording_does_not() {
        let key = "256 SHA256:abc user@host (ED25519)\n";
        let two = "256 SHA256:abc a (ED25519)\n3072 SHA256:def b (RSA)\n";
        for (code, output, want) in [
            // 0: keys are loaded, one per line; an empty output with 0 is empty (not a guess of one key).
            (0, key, card(SshState::Loaded, 1, None)),
            (0, two, card(SshState::Loaded, 2, None)),
            (0, "\n  \n", card(SshState::Empty, 0, None)),
            // 1: no key, whatever the (translated) message says.
            (1, "The agent has no identities.\n", card(SshState::Empty, 0, None)),
            (1, "Der Agent hat keine Identitäten.\n", card(SshState::Empty, 0, None)),
            (1, "", card(SshState::Empty, 0, None)),
            // 2: no agent, with the first line as the reason (or a fixed one when there is none).
            (
                2,
                "Could not open a connection to your authentication agent.\n",
                card(
                    SshState::NoAgent,
                    0,
                    Some("Could not open a connection to your authentication agent."),
                ),
            ),
            (
                2,
                "",
                card(
                    SshState::NoAgent,
                    0,
                    Some(&msg!("watch.ssh.cannot_connect", "ssh-agent に接続できない")),
                ),
            ),
            // Any other code is unknown, with the first line or the code.
            (255, "oops\nmore\n", card(SshState::Unknown, 0, Some("oops"))),
            (
                7,
                "",
                card(
                    SshState::Unknown,
                    0,
                    Some(&msg!(
                        "watch.ssh.list_exited",
                        "ssh-add -l が {code} で終わった",
                        code = 7
                    )),
                ),
            ),
        ] {
            assert_eq!(parse_ssh_add_list(code, output), want, "{code}: {output:?}");
        }
    }

    #[test]
    fn only_an_empty_agent_is_offered_a_key() {
        // Passing example: the agent is there and empty. Failing examples: it holds keys, is not reachable, or could not be read.
        assert!(ssh_agent_needs_key(&card(SshState::Empty, 0, None)));
        assert!(!ssh_agent_needs_key(&card(SshState::Loaded, 2, None)));
        assert!(!ssh_agent_needs_key(&card(SshState::NoAgent, 0, Some("x"))));
        assert!(!ssh_agent_needs_key(&card(SshState::Unknown, 0, Some("x"))));
    }

    #[test]
    fn the_question_is_asked_once_and_only_when_the_setting_the_terminal_and_an_empty_agent_agree() {
        let empty = card(SshState::Empty, 0, None);
        // Passing example: the setting is on, on a terminal, the agent is empty, and nothing was asked yet.
        assert!(should_offer_key(true, true, false, &empty));
        // Failing examples, one condition each: the default setting, not a terminal (a pipe, or a log), and already asked.
        assert!(!should_offer_key(false, true, false, &empty));
        assert!(!should_offer_key(true, false, false, &empty));
        assert!(!should_offer_key(true, true, true, &empty));
        // A key that is loaded is never asked about, whatever the setting. Neither is an agent that cannot be reached or read yet.
        for card in [
            card(SshState::Loaded, 1, None),
            card(SshState::NoAgent, 0, Some("x")),
            card(SshState::Unknown, 0, Some("x")),
        ] {
            assert!(!should_offer_key(true, true, false, &card));
            assert!(!should_offer_key(false, true, false, &card));
        }
        // The order of the cards over one watch: unreachable at the start (no question), empty later (the question, once), empty again (no question).
        let mut asked = false;
        let mut questions = 0;
        for card in [
            card(SshState::NoAgent, 0, Some("x")),
            empty.clone(),
            empty.clone(),
            card(SshState::NoAgent, 0, Some("x")),
            empty,
        ] {
            if should_offer_key(true, true, asked, &card) {
                asked = true;
                questions += 1;
            }
        }
        assert_eq!(questions, 1);
    }

    #[test]
    fn the_summary_names_the_state_and_the_reason() {
        assert!(ssh_agent_summary(&card(SshState::Loaded, 2, None)).contains('2'));
        assert!(ssh_agent_summary(&card(SshState::NoAgent, 0, Some("no socket"))).contains("no socket"));
        assert!(ssh_agent_summary(&card(SshState::Unknown, 0, Some("timed out"))).contains("timed out"));
        // Without a reason the summary still says something, and never prints the word None.
        for state in [SshState::NoAgent, SshState::Unknown, SshState::Empty] {
            let text = ssh_agent_summary(&card(state, 0, None));
            assert!(!text.is_empty() && !text.contains("None"), "{text}");
        }
        assert_ne!(
            ssh_agent_summary(&card(SshState::Empty, 0, None)),
            ssh_agent_summary(&card(SshState::Loaded, 1, None))
        );
    }
}
