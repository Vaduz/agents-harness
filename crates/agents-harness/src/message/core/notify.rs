//! Whether a notice may be typed into the target's pane, and the notice itself.
//!
//! Enter confirms the default choice of whatever the pane shows, and the pane shows a permission dialog whenever the agent is not waiting for a prompt. So a line is typed only when every fact below holds,
//! and otherwise the message stays pending (→ docs/decisions/message.md#通知はあて先が-idle-のときだけ決まった-1-行をペインへ打つ).

use crate::i18n::Lang;
use crate::session_status::Status;
use crate::{msg, msg_in};

/// What is known about the target's pane at the moment of the decision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaneFacts {
    /// The session's state: busy / idle / shell / waiting / `?`.
    pub status: Status,
    /// Whether the pane is in copy mode (`#{pane_in_mode}`), where a typed line goes to the mode and not to the application.
    pub in_mode: bool,
    /// Whether the pane's process has ended (`#{pane_dead}`).
    pub dead: bool,
    /// Whether the target's pid is below the pane's process. False when the pane now holds something else.
    pub agent_below: bool,
    /// Seconds since the last key pressed in a client that shows this pane. None when no client shows it.
    pub key_age_secs: Option<u64>,
}

/// Why nothing is typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Hold {
    Dead,
    AgentGone,
    NotIdle(Status),
    CopyMode,
    RecentKey(u64),
    /// tmux did not say (with its reason), so the facts about the pane are not known. It is not `Dead`.
    Unanswered(String),
}

/// Ok when the notice may be typed now. The order is the order the facts become false in: a pane that is gone is not asked about its state.
pub fn judge(facts: &PaneFacts, recent_key_seconds: u64) -> Result<(), Hold> {
    if facts.dead {
        return Err(Hold::Dead);
    }
    if !facts.agent_below {
        return Err(Hold::AgentGone);
    }
    if !facts.status.is_idle() {
        return Err(Hold::NotIdle(facts.status.clone()));
    }
    if facts.in_mode {
        return Err(Hold::CopyMode);
    }
    match facts.key_age_secs {
        Some(age) if age < recent_key_seconds => Err(Hold::RecentKey(age)),
        _ => Ok(()),
    }
}

/// The sentence for a hold.
pub fn hold_text(hold: &Hold) -> String {
    match hold {
        Hold::Dead => msg!("message.hold_dead", "宛先のペインのプロセスが終わっている"),
        Hold::AgentGone => msg!(
            "message.hold_gone",
            "宛先のエージェントが、そのペインの下に居ない（ペインが別のものを動かしている）"
        ),
        Hold::NotIdle(status) => msg!(
            "message.hold_status",
            "宛先の状態が idle でない（{status}）",
            status = status
        ),
        Hold::CopyMode => msg!("message.hold_copy_mode", "宛先のペインがコピーモード"),
        Hold::Unanswered(reason) => msg!(
            "message.hold_unanswered",
            "宛先のペインの状態が分からない（{reason}）",
            reason = reason
        ),
        Hold::RecentKey(age) => msg!(
            "message.hold_recent_key",
            "宛先のペインで {age} 秒前にキーが押されている（人が入力している途中かもしれない）",
            age = age
        ),
    }
}

/// The one line typed into the pane. It holds only the id that `harness` made and the sender's identifier, never the body, so the text the target receives as a typed prompt carries nothing a sender chose. It is always English, whatever the
/// display language is (→ docs/decisions/i18n.md#harness-message-と-harness-tasks-の出力は表示の言語に依らず英語にし応答の言語は役割ごとに設定で選ぶ).
pub fn notice_line(id: &str, from: &str) -> String {
    msg_in!(
        Lang::En,
        "message.notice",
        "[harness message] {id} が {from} から届いた。harness message read {id} で読む。",
        id = id,
        from = from
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(change: impl FnOnce(&mut PaneFacts)) -> PaneFacts {
        let mut facts = PaneFacts {
            status: Status::Idle,
            in_mode: false,
            dead: false,
            agent_below: true,
            key_age_secs: Some(600),
        };
        change(&mut facts);
        facts
    }

    #[test]
    fn a_notice_is_typed_only_when_every_fact_holds() {
        // Passing: idle, nobody typed for a long time, or no client shows the pane. Failing: each fact broken alone.
        let rows: Vec<(PaneFacts, Result<(), Hold>)> = vec![
            (facts(|_| {}), Ok(())),
            (facts(|f| f.key_age_secs = None), Ok(())),
            (facts(|f| f.key_age_secs = Some(10)), Ok(())),
            (facts(|f| f.status = Status::Busy), Err(Hold::NotIdle(Status::Busy))),
            (
                facts(|f| f.status = Status::Waiting),
                Err(Hold::NotIdle(Status::Waiting)),
            ),
            (facts(|f| f.status = Status::Shell), Err(Hold::NotIdle(Status::Shell))),
            (
                facts(|f| f.status = Status::Unreadable),
                Err(Hold::NotIdle(Status::Unreadable)),
            ),
            // A word the harness does not know is not idle either.
            (
                facts(|f| f.status = Status::Other("thinking".into())),
                Err(Hold::NotIdle(Status::Other("thinking".into()))),
            ),
            (facts(|f| f.in_mode = true), Err(Hold::CopyMode)),
            (facts(|f| f.dead = true), Err(Hold::Dead)),
            (facts(|f| f.agent_below = false), Err(Hold::AgentGone)),
            (facts(|f| f.key_age_secs = Some(9)), Err(Hold::RecentKey(9))),
            (facts(|f| f.key_age_secs = Some(0)), Err(Hold::RecentKey(0))),
        ];
        for (given, want) in rows {
            assert_eq!(judge(&given, 10), want, "{given:?}");
        }
    }

    #[test]
    fn a_pane_that_is_gone_is_not_asked_about_its_state() {
        let got = judge(
            &facts(|f| {
                f.dead = true;
                f.status = Status::Busy;
            }),
            10,
        );
        assert_eq!(got, Err(Hold::Dead));
    }

    #[test]
    fn the_notice_is_one_line_with_only_the_id_and_the_sender() {
        let line = notice_line("m-1-12345678", "codex-019a");
        assert!(
            !line.contains('\n') && line.contains("m-1-12345678") && line.contains("codex-019a"),
            "{line}"
        );
        assert!(line.contains("harness message read m-1-12345678"), "{line}");
        // The line is English even where the display language is Japanese (a unit test runs before the language is decided, which is Japanese). Failing example: the Japanese text of the source.
        assert!(
            line.contains("arrived from codex-019a") && !line.contains("届いた"),
            "{line}"
        );
        for hold in [
            Hold::Dead,
            Hold::AgentGone,
            Hold::CopyMode,
            Hold::NotIdle(Status::Busy),
            Hold::RecentKey(3),
        ] {
            assert!(!hold_text(&hold).is_empty());
        }
        assert!(hold_text(&Hold::NotIdle(Status::Busy)).contains("busy"));
    }
}
