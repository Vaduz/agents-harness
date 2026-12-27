//! The schedule log on disk: `<state>/agents-harness/schedule/<repo>/events.jsonl`, in the form of `crate::repo_log` (→ docs/decisions/schedule.md#記録は追記だけの-1-つのファイルで承認と配信の両方を持つ).

use std::collections::BTreeMap;
use std::path::Path;

use crate::msg;
use crate::repo_log::{self, LogLine, RepoLog};
use crate::schedule::core::record::{Line, parse_lines};
use crate::schedule::core::state::{ItemState, fold_into};

/// The log of one repository.
pub type ScheduleLog = RepoLog<Line>;

/// The log, with its lock held.
pub type Held<'a> = repo_log::Held<'a, Line>;

impl LogLine for Line {
    const DIR: &'static str = "schedule";
    type State = BTreeMap<String, ItemState>;

    fn parse(text: &str) -> (Vec<Line>, usize) {
        parse_lines(text)
    }

    fn fold_into(state: &mut Self::State, lines: &[Line]) {
        fold_into(state, lines);
    }

    fn encode(&self) -> String {
        self.to_json()
    }

    fn open_failed(path: &Path, err: &std::io::Error) -> String {
        msg!(
            "schedule.log_open",
            "予定の記録 {path} を開けない: {err}",
            path = path.display(),
            err = err
        )
    }

    fn write_failed(path: &Path, err: &std::io::Error) -> String {
        msg!(
            "schedule.log_write",
            "予定の記録 {path} に書けない: {err}",
            path = path.display(),
            err = err
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    fn approved(name: &str) -> Line {
        Line::Approved {
            at: "2026-11-11T00:00:00.000Z".into(),
            name: name.into(),
            hash: "h".into(),
        }
    }

    #[test]
    fn reading_makes_nothing_and_lines_are_appended_in_order_under_private_modes() {
        let scratch = TempDir::new("schedule-store-").unwrap();
        let dir = scratch.path.join("schedule/repo-1");
        let log = ScheduleLog::at(&dir);
        assert_eq!(log.read(), (Vec::new(), 0));
        assert!(!dir.exists(), "a read made a directory");
        let held = log.hold().unwrap();
        held.append(&approved("a")).unwrap();
        held.append(&approved("b")).unwrap();
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&dir), mode(&dir.join("events.jsonl"))), (0o700, 0o600));
        assert_eq!(held.read().0, vec![approved("a"), approved("b")]);
    }
}
