//! Whether the reading of the running sessions is whole, so that "no running session has these 8 characters" can be said from it. `harness tmp-clean` deletes on that sentence and `harness tmp-owners` shows it, so both read
//! this one definition (→ docs/decisions/tmp-clean.md#記録を読めないときは終了と判定せず何も削除しない).
//!
//! A record file that cannot be read is no gap by itself: files of sessions that ended stay behind, broken ones too. The broken record of a running session is seen as a running `claude` with no conversation id.

use std::path::PathBuf;

use crate::msg;

/// What the reading found about itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    /// `<Claude home>/sessions`, or None when no Claude home can be named.
    pub records: Option<PathBuf>,
    /// Why that directory, which exists, cannot be listed. A directory that does not exist is not here: a machine with only Codex has none.
    pub unlisted: Option<String>,
    pub ps_failed: bool,
    /// The pids of the running `claude` sessions that have no readable record, so no conversation id.
    pub unrecorded: Vec<u32>,
    /// How many running sessions have a conversation id.
    pub identified: usize,
}

/// Why the reading is not whole.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Gap {
    NoHome,
    Unlisted { records: PathBuf, why: String },
    PsFailed,
    Unrecorded(Vec<u32>),
    NothingRunning { records: PathBuf },
}

/// The first reason the reading is not whole, or None when it is.
pub fn gap(facts: &Facts) -> Option<Gap> {
    let Some(records) = facts.records.clone() else {
        return Some(Gap::NoHome);
    };
    if let Some(why) = facts.unlisted.clone() {
        return Some(Gap::Unlisted { records, why });
    }
    if facts.ps_failed {
        return Some(Gap::PsFailed);
    }
    if !facts.unrecorded.is_empty() {
        return Some(Gap::Unrecorded(facts.unrecorded.clone()));
    }
    (facts.identified == 0).then_some(Gap::NothingRunning { records })
}

impl Gap {
    /// What could not be read, for the line that says it.
    pub fn sentence(&self) -> String {
        match self {
            Gap::NoHome => msg!(
                "tmp_clean.gap_no_home",
                "Claude のホームが決まらない（HOME も CLAUDE_CONFIG_DIR も無い）"
            ),
            Gap::Unlisted { records, why } => msg!(
                "tmp_clean.gap_unlisted",
                "{dir} を一覧できない（{why}）",
                dir = records.display(),
                why = why
            ),
            Gap::PsFailed => msg!("tmp_clean.gap_ps", "ps が失敗した"),
            Gap::Unrecorded(pids) => msg!(
                "tmp_clean.gap_unrecorded",
                "動いている claude の記録を読めない（pid {pids}）",
                pids = pids.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ")
            ),
            Gap::NothingRunning { records } => msg!(
                "tmp_clean.gap_nothing_running",
                "動いているセッションの記録が 1 件も読めない（Claude の記録の場所: {dir}）",
                dir = records.display()
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn whole() -> Facts {
        Facts {
            records: Some("/h/.claude/sessions".into()),
            identified: 1,
            ..Facts::default()
        }
    }

    #[test]
    fn a_reading_is_whole_only_when_every_running_session_has_its_id_and_at_least_one_is_seen() {
        let records = PathBuf::from("/h/.claude/sessions");
        // Passing: one session with an id, and nothing that went wrong.
        assert_eq!(gap(&whole()), None);
        // Failing: each way the reading is not whole.
        for (facts, want) in [
            (
                Facts {
                    records: None,
                    ..whole()
                },
                Gap::NoHome,
            ),
            (
                Facts {
                    unlisted: Some("denied".to_string()),
                    ..whole()
                },
                Gap::Unlisted {
                    records: records.clone(),
                    why: "denied".to_string(),
                },
            ),
            (
                Facts {
                    ps_failed: true,
                    ..whole()
                },
                Gap::PsFailed,
            ),
            (
                Facts {
                    unrecorded: vec![7],
                    ..whole()
                },
                Gap::Unrecorded(vec![7]),
            ),
            (
                Facts {
                    identified: 0,
                    ..whole()
                },
                Gap::NothingRunning { records },
            ),
        ] {
            assert_eq!(gap(&facts), Some(want.clone()), "{facts:?}");
            assert!(!want.sentence().is_empty());
        }
    }
}
