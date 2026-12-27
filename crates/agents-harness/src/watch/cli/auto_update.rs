//! Installing a new release of a CLI by itself: the pass the screen loop calls once per tick.
//!
//! It goes through the **same path a typed `update` takes** (`tool_actions::update_tool_tracked`), so what that path guarantees still holds: the output becomes
//! events line by line, the result is in the event log, and the versions are read again when it ends. It **does not wait**: an update that downloads would
//! stop the screen for as long as it took.
//!
//! **One tool per pass**, and none while any child runs: the screen loop passes `busy` for its own children (a typed update, a build), and this struct
//! knows only whether its own update is still running. The memo is written **only when one is actually started**, so a skipped one comes round again.
//!
//! `harness watch --once` never builds one of these: the readers only observe.

use std::sync::mpsc::Sender;

use crate::msg;
use crate::watch::core::section::Update;
use crate::watch::core::tools::{AutoUpdateAttempt, AutoUpdateMemo, tools_to_auto_update};
use crate::watch::core::types::{
    event::{Mark, WatchEvent},
    panel::WatchPanel,
};
use crate::watch::io::background_job::BackgroundJob;
use crate::watch::io::tool_actions;

/// The auto-update state of one `harness watch`.
pub struct AutoUpdate {
    /// The CLIs the watcher may install new releases of.
    wanted: Vec<String>,
    /// The updates already started, by CLI. Lives as long as the watch: a restart of the watch forgets it, and a `behind` CLI is then updated once more.
    memo: AutoUpdateMemo,
    updates: Sender<Update>,
    /// The thread that follows the running update.
    job: BackgroundJob,
}

impl AutoUpdate {
    pub fn new(wanted: Vec<String>, updates: Sender<Update>) -> AutoUpdate {
        AutoUpdate {
            wanted,
            memo: AutoUpdateMemo::new(),
            updates,
            job: BackgroundJob::new(None),
        }
    }

    /// Whether the update this struct started is still running.
    pub fn is_running(&self) -> bool {
        self.job.is_running()
    }

    /// One pass: starts the update of the first CLI that is exactly behind and was not already tried for this (latest, from), and returns whether it
    /// started one. Nothing when no CLI is wanted, when `busy`, when its own update is running, or when the versions are not read yet.
    pub fn pass(&mut self, panel: &WatchPanel, now_ms: i64, busy: bool) -> bool {
        if self.wanted.is_empty() || busy || self.is_running() {
            return false;
        }
        let Some(name) = tools_to_auto_update(&panel.versions, &self.memo)
            .into_iter()
            .find(|name| self.wanted.contains(name))
        else {
            return false;
        };
        let Some(row) = panel.versions.iter().find(|row| row.name == name) else {
            return false;
        };
        // `version` and `latest` cannot be None here: a CLI that is exactly behind has both. The check is for the type, not for a fourth case.
        let (Some(version), Some(latest)) = (row.version.clone(), row.latest.clone()) else {
            return false;
        };
        // Say what it saw before doing it. Without this row the log would hold only the update's own lines, and afterwards there would be no way to tell
        // why the version moved.
        let _ = self.updates.send(Update::Event(WatchEvent {
            at_ms: now_ms,
            mark: Mark::Version,
            text: msg!(
                "watch.update.auto",
                "{name} を更新する（{from} → {latest}）...",
                name = name,
                from = version,
                latest = latest
            ),
            tone: None,
        }));
        // **Where it started from, not only what it was aiming at.** An installer that lands short of the target leaves the version somewhere new, and
        // that is what lets the next pass try again.
        self.memo
            .insert(name.clone(), AutoUpdateAttempt { latest, from: version });
        tool_actions::update_tool_tracked(&name, self.updates.clone(), &mut self.job)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::tool_row;
    use crate::watch::core::types::machine::ToolVersionRow;
    use std::sync::mpsc::{self, Receiver};
    use std::time::Duration;

    fn panel(rows: Vec<ToolVersionRow>) -> WatchPanel {
        let mut panel = WatchPanel::empty(0, 0, None);
        panel.versions = rows;
        panel
    }

    /// An `AutoUpdate` wanting `wanted`, whose updates run the `update` of whatever is on PATH — here the pass is run with names that are not on PATH, so
    /// an attempt ends with its "could not start" event at once and the table needs no real CLI.
    fn auto(wanted: &[&str]) -> (AutoUpdate, Receiver<Update>) {
        let (sender, receiver) = mpsc::channel();
        (
            AutoUpdate::new(wanted.iter().map(|name| (*name).to_string()).collect(), sender),
            receiver,
        )
    }

    fn drain(receiver: &Receiver<Update>) -> Vec<WatchEvent> {
        let mut events = Vec::new();
        while let Ok(update) = receiver.recv_timeout(Duration::from_millis(200)) {
            if let Update::Event(event) = update {
                events.push(event);
            }
        }
        events
    }

    const GHOST: &str = "agents-harness-ghost-cli-for-tests";

    #[test]
    fn only_a_strictly_behind_wanted_cli_is_started_and_it_says_so_first() {
        let (mut updater, receiver) = auto(&[GHOST]);
        // Failing examples: current, ahead, unrankable, unknown (nothing is started).
        for (version, latest) in [
            (Some("1.1.0"), Some("1.1.0")),
            (Some("1.2.0-alpha.1"), Some("1.1.0")),
            (Some("nightly"), Some("1.1.0")),
            (None, Some("1.1.0")),
            (Some("1.0.0"), None),
        ] {
            assert!(
                !updater.pass(&panel(vec![tool_row(GHOST, version, latest)]), 10, false),
                "{version:?} {latest:?}"
            );
        }
        assert!(drain(&receiver).is_empty(), "nothing was started, nothing was said");
        // Passing example: exactly behind. The first event says what it saw and what it will do, and the memo holds (latest, from).
        let behind = panel(vec![tool_row(GHOST, Some("1.0.0"), Some("1.1.0"))]);
        // The program is not on PATH, so the attempt fails to start: the pass says false, and still writes the memo.
        assert!(!updater.pass(&behind, 20, false));
        let events = drain(&receiver);
        assert_eq!(events[0].mark, Mark::Version);
        assert!(
            events[0].text.contains("1.0.0") && events[0].text.contains("1.1.0"),
            "{events:?}"
        );
        assert_eq!(events[0].at_ms, 20);
        assert_eq!(events[1].mark, Mark::Error, "{events:?}");
        assert_eq!(
            updater.memo.get(GHOST),
            Some(&AutoUpdateAttempt {
                latest: "1.1.0".to_string(),
                from: "1.0.0".to_string()
            })
        );
    }

    #[test]
    fn the_same_latest_and_from_is_not_tried_again_but_a_moved_one_is() {
        let (mut updater, receiver) = auto(&[GHOST]);
        let behind = panel(vec![tool_row(GHOST, Some("1.0.0"), Some("1.1.0"))]);
        updater.pass(&behind, 0, false);
        let first = drain(&receiver).len();
        assert!(first > 0);
        // Failing example: the row is still behind with the same pair, so nothing is said or started.
        updater.pass(&behind, 1, false);
        assert!(drain(&receiver).is_empty());
        // Upstream moved: another attempt. The installed version moved but fell short (the measured case): another attempt.
        updater.pass(&panel(vec![tool_row(GHOST, Some("1.0.0"), Some("1.2.0"))]), 2, false);
        assert!(!drain(&receiver).is_empty());
        updater.pass(&panel(vec![tool_row(GHOST, Some("1.1.0"), Some("1.2.0"))]), 3, false);
        assert!(!drain(&receiver).is_empty());
        updater.pass(&panel(vec![tool_row(GHOST, Some("1.1.0"), Some("1.2.0"))]), 4, false);
        assert!(
            drain(&receiver).is_empty(),
            "the second attempt recorded where it landed"
        );
    }

    #[test]
    fn nothing_starts_while_the_loop_is_busy_and_the_memo_is_not_written() {
        let (mut updater, receiver) = auto(&[GHOST]);
        let behind = panel(vec![tool_row(GHOST, Some("1.0.0"), Some("1.1.0"))]);
        assert!(!updater.pass(&behind, 0, true));
        assert!(drain(&receiver).is_empty() && updater.memo.is_empty());
        // Once the loop is free the same row is started: a skipped one comes round again.
        updater.pass(&behind, 1, false);
        assert!(!drain(&receiver).is_empty() && !updater.memo.is_empty());
    }

    #[test]
    fn a_cli_that_is_not_wanted_is_not_updated() {
        let (mut updater, receiver) = auto(&["other"]);
        updater.pass(&panel(vec![tool_row(GHOST, Some("1.0.0"), Some("1.1.0"))]), 0, false);
        assert!(drain(&receiver).is_empty() && updater.memo.is_empty());
        let (mut none, receiver) = auto(&[]);
        none.pass(&panel(vec![tool_row(GHOST, Some("1.0.0"), Some("1.1.0"))]), 0, false);
        assert!(drain(&receiver).is_empty());
    }

    // Failing example on the code before the job was shared: the thread that follows the update panicked, and the update read as running until the watch ended.
    #[test]
    fn an_update_whose_thread_panics_does_not_stay_running() {
        let scratch = crate::tempdir::TempDir::new("agents-harness-autoupdate-panic-").unwrap();
        let cli = scratch.path.join("panics-in-its-thread");
        crate::process::test_exec::write_exec(&cli, "#!/bin/sh\nexit 0\n");
        let name = cli.display().to_string();
        let (mut updater, _receiver) = auto(&[&name]);
        let behind = |latest: &str| panel(vec![tool_row(&name, Some("1.0.0"), Some(latest))]);
        assert!(updater.pass(&behind("1.1.0"), 0, false));
        let until = std::time::Instant::now() + crate::test_support::EVENT_LIMIT;
        while updater.is_running() && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(
            !updater.is_running(),
            "the update whose thread panicked still reads as running"
        );
        // Passing example: the next release is tried.
        assert!(updater.pass(&behind("1.2.0"), 1, false));
    }

    #[test]
    fn one_cli_per_pass_and_none_while_its_own_update_runs() {
        let dir = std::env::temp_dir().join(format!("agents-harness-autoupdate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // Two CLIs that are behind; their `update` waits for a file to appear, so the first update is still running during the second pass.
        let gate = dir.join("gate");
        let (first, second) = (dir.join("first-cli"), dir.join("second-cli"));
        for path in [&first, &second] {
            crate::process::test_exec::write_exec(
                path,
                &format!(
                    "#!/bin/sh\nwhile [ ! -e '{}' ]; do sleep 0.02; done\nexit 0\n",
                    gate.display()
                ),
            );
        }
        let (first_name, second_name) = (first.display().to_string(), second.display().to_string());
        let (mut updater, receiver) = auto(&[&first_name, &second_name]);
        let behind = panel(vec![
            tool_row(&first_name, Some("1.0.0"), Some("1.1.0")),
            tool_row(&second_name, Some("1.0.0"), Some("1.1.0")),
        ]);
        assert!(updater.pass(&behind, 0, false), "the first CLI starts");
        assert_eq!(updater.memo.len(), 1, "one tool per pass");
        // The second pass starts nothing while the first update runs, and the second CLI is not in the memo.
        assert!(!updater.pass(&behind, 1, false));
        assert_eq!(updater.memo.len(), 1);
        std::fs::write(&gate, "").unwrap();
        let until = std::time::Instant::now() + crate::test_support::EVENT_LIMIT;
        while updater.is_running() && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!updater.is_running(), "the update ended");
        // Now the next pass takes the second CLI (the first is in the memo).
        assert!(updater.pass(&behind, 2, false));
        assert_eq!(updater.memo.len(), 2);
        let until = std::time::Instant::now() + crate::test_support::EVENT_LIMIT;
        while updater.is_running() && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        drop(receiver);
        let _ = std::fs::remove_dir_all(dir);
    }
}
