//! Whether the reading of the running sessions is whole, so that "no running session has these 8 characters" can be said from it. `harness tmp-clean` deletes on that sentence and `harness tmp-owners` shows it, so both read
//! this one definition (→ docs/decisions/tmp-clean.md#記録を読めないときは終了と判定せず何も削除しない).
//!
//! Which running sessions make it not whole, by kind:
//!
//! - A `claude` process with no readable record (just started, a broken or unreadable record, another `CLAUDE_CONFIG_DIR`): yes. It has a conversation, and its id is not known.
//! - A `claude -p` process: no. With a record its id is counted as running; without one it is not taken for a session.
//! - A Codex terminal with no thread yet: no. It has no id, so no directory is named by it, and it is not listed.
//! - A `claude` process of another `HOME`: only when no running session with an id is read at all, which is what a command under a wrong `HOME` sees. Beside sessions that are read, it is another environment's.
//!
//! A record file that cannot be read is no gap by itself: files of sessions that ended stay behind, broken ones too. No running session at all is no gap either: then every owner is over.

use std::collections::HashSet;
use std::path::PathBuf;

use crate::watch::core::types::session::AgentSessionRow;

use crate::msg;

/// What the reading found about itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    /// `<Claude home>/sessions`, or None when no Claude home can be named.
    pub records: Option<PathBuf>,
    /// Why that directory, which exists, cannot be listed. A directory that does not exist is not here: a machine with only Codex has none.
    pub unlisted: Option<String>,
    pub ps_failed: bool,
    /// The running `claude` sessions that have no readable record, so no conversation id.
    pub unrecorded: Vec<Unseen>,
    /// The `claude` processes left out of the list for their other `HOME`.
    pub other_home: Vec<Unseen>,
    /// How many running sessions have a conversation id.
    pub identified: usize,
}

/// A running session that could not be read, as it is named to the reader: the pid, and the directory it works in (empty when that is not known either).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unseen {
    pub pid: u32,
    pub directory: String,
}

/// What the rows of `harness sessions` say: the `claude` sessions with no record, and how many sessions have an id. The session that a restart ends (`ending_pid`) needs no record.
pub fn rows_facts(rows: &[AgentSessionRow], ending_pid: i64) -> (Vec<Unseen>, usize) {
    let unrecorded = rows
        .iter()
        .filter(|row| row.agent == "claude" && row.session_id.is_none() && i64::from(row.pid) != ending_pid)
        .map(|row| Unseen {
            pid: row.pid,
            directory: row.cwd.clone(),
        })
        .collect();
    let identified: HashSet<u32> = rows
        .iter()
        .filter(|row| row.session_id.is_some())
        .map(|row| row.pid)
        .collect();
    (unrecorded, identified.len())
}

/// Why the reading is not whole.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Gap {
    NoHome,
    Unlisted {
        records: PathBuf,
        why: String,
    },
    PsFailed,
    Unrecorded(Vec<Unseen>),
    /// Nothing with an id is read, and `claude` processes of another `HOME` run.
    OtherHome {
        records: PathBuf,
        running: Vec<Unseen>,
    },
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
    (facts.identified == 0 && !facts.other_home.is_empty()).then(|| Gap::OtherHome {
        records,
        running: facts.other_home.clone(),
    })
}

fn named(sessions: &[Unseen]) -> String {
    sessions
        .iter()
        .map(|one| format!("pid {} {}", one.pid, one.directory).trim_end().to_string())
        .collect::<Vec<_>>()
        .join(", ")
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
            Gap::Unrecorded(sessions) => msg!(
                "tmp_clean.gap_unrecorded",
                "動いている claude の記録を読めない（{sessions}）",
                sessions = named(sessions)
            ),
            Gap::OtherHome { records, running } => msg!(
                "tmp_clean.gap_other_home",
                "別の HOME の claude が動いていて、この HOME には動いているセッションの記録が無い（{sessions}・記録の場所: {dir}）",
                sessions = named(running),
                dir = records.display()
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unseen(pid: u32) -> Unseen {
        Unseen {
            pid,
            directory: "/w".to_string(),
        }
    }

    fn row(agent: &str, pid: u32, id: Option<&str>) -> AgentSessionRow {
        let mut row = crate::test_support::session_row();
        row.agent = agent.to_string();
        row.pid = pid;
        row.session_id = id.map(str::to_string);
        row.cwd = "/w".to_string();
        row
    }

    fn facts() -> Facts {
        Facts {
            records: Some("/h/.claude/sessions".into()),
            ..Facts::default()
        }
    }

    #[test]
    fn a_reading_is_whole_unless_something_runs_that_could_not_be_read() {
        let records = PathBuf::from("/h/.claude/sessions");
        // Passing: sessions are read; nothing runs at all (after a restart of the machine, or from a plain shell); a `claude` of another `HOME` beside sessions that are read.
        for whole in [
            Facts {
                identified: 1,
                ..facts()
            },
            facts(),
            Facts {
                identified: 1,
                other_home: vec![unseen(9)],
                ..facts()
            },
        ] {
            assert_eq!(gap(&whole), None, "{whole:?}");
        }
        // Failing: each way the reading is not whole. An empty `HOME` with a running `claude` is the last one.
        for (facts, want) in [
            (
                Facts {
                    records: None,
                    ..facts()
                },
                Gap::NoHome,
            ),
            (
                Facts {
                    unlisted: Some("denied".to_string()),
                    ..facts()
                },
                Gap::Unlisted {
                    records: records.clone(),
                    why: "denied".to_string(),
                },
            ),
            (
                Facts {
                    ps_failed: true,
                    ..facts()
                },
                Gap::PsFailed,
            ),
            (
                Facts {
                    unrecorded: vec![unseen(7)],
                    identified: 1,
                    ..facts()
                },
                Gap::Unrecorded(vec![unseen(7)]),
            ),
            (
                Facts {
                    other_home: vec![unseen(9)],
                    ..facts()
                },
                Gap::OtherHome {
                    records,
                    running: vec![unseen(9)],
                },
            ),
        ] {
            assert_eq!(gap(&facts), Some(want.clone()), "{facts:?}");
            assert!(!want.sentence().is_empty());
        }
    }

    #[test]
    fn only_a_claude_with_no_id_stops_and_the_one_that_a_restart_ends_does_not() {
        // Failing (stops): a `claude` with no record, wherever it works. Passing: one with an id, a Codex row with no id, and the session that is being ended.
        let rows = [
            row("claude", 1, None),
            row("claude", 2, Some("aaaaaaaa")),
            row("codex", 3, None),
            row("claude", 4, None),
        ];
        assert_eq!(rows_facts(&rows, 4), (vec![unseen(1)], 1));
        assert_eq!(rows_facts(&rows[1..3], -1), (Vec::new(), 1));
    }
}
