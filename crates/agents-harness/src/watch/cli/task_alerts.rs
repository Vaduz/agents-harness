//! The notices about tasks: the watch tells a repository's Organizer, once per phase, that the session of a task is gone or that its Worker has stayed idle without reporting (→ docs/decisions/tasks.md#watch-は担当のセッションが無いときと報告しないまま-idle-が続くときに-organizer-へ-1-回だけ知らせる).
//!
//! The watch sees the whole machine, so the notices are per repository: each log remembers its Organizer's clone, and the notice goes to the live session in that clone. It decides from the panel's rows and the logs
//! (`tasks::core::alert`); a thread then hands each due notice to `tasks::io::alert::tell` (the `alerted` line, the words and the sending are `tasks`') and shows the line it returns. A notice with no Organizer session to receive it is
//! not written, so it is tried again. Nothing is reassigned or restarted. `harness watch --once` never builds one of these.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;

use super::organizer::Teller;
use crate::message::core::schema::State;
use crate::message::core::target::Peer;
use crate::message::io::dirs::{self, Dirs};
use crate::message::io::store::Store;
use crate::tasks::core::alert::{Due, Live, Wait, due, gone_for, seconds_since};
use crate::tasks::core::state::Phase;
use crate::tasks::io::alert::{Told, World, tell};
use crate::tasks::io::store::{TaskLog, repos};
use crate::tasks::io::watch::TaskWatch;
use crate::watch::core::section::Update;
use crate::watch::core::types::event::{Mark, Tone};
use crate::watch::core::types::panel::WatchPanel;
use crate::watch::core::types::session::AgentSessionRow;
use crate::watch::io::background_job::BackgroundJob;
use crate::watch::io::stream_command::emit_to;

/// How often the logs are read, in milliseconds. A notice is for a gap of minutes, so a few seconds of delay costs nothing, and the logs are small files.
const EVERY_MS: i64 = 15_000;

/// The notices of one `harness watch`.
pub struct TaskAlerts {
    enabled: bool,
    idle_after_seconds: u64,
    updates: Sender<Update>,
    gone: BTreeMap<String, i64>,
    last_ms: i64,
    job: BackgroundJob,
    /// The logs, followed by their appended lines (a log is never trimmed, so each pass reads only what was added).
    logs: TaskWatch,
}

impl TaskAlerts {
    pub fn new(enabled: bool, idle_minutes: u64, updates: Sender<Update>) -> TaskAlerts {
        TaskAlerts {
            enabled,
            idle_after_seconds: idle_minutes.saturating_mul(60),
            updates,
            gone: BTreeMap::new(),
            last_ms: 0,
            job: BackgroundJob::new(Some("watch-tasks")),
            logs: TaskWatch::default(),
        }
    }

    /// Whether a sending thread is still running.
    pub fn is_running(&self) -> bool {
        self.job.is_running()
    }

    /// One pass: decides from the rows and the logs, and starts the thread that tells what is due. Returns whether it started one.
    pub fn pass(&mut self, panel: &WatchPanel, now_ms: i64, busy: bool) -> bool {
        if !self.enabled || busy || self.is_running() || now_ms - self.last_ms < EVERY_MS {
            return false;
        }
        let (Some(rows), Ok(dirs)) = (panel.sessions.as_deref(), dirs::current()) else {
            return false;
        };
        self.last_ms = now_ms;
        let store = Store::at(&dirs.store);
        let due_now = self.collect(rows, repos(&dirs), now_ms, &|id| is_held(&store, id));
        if due_now.is_empty() {
            return false;
        }
        let emit = emit_to(&self.updates, crate::clock::now_ms);
        let (idle_minutes, gone_minutes) = (
            self.idle_after_seconds / 60,
            crate::tasks::core::alert::GONE_SECONDS / 60,
        );
        let started = self.job.start(move || {
            let mut world = Teller::new(emit.clone());
            for item in due_now {
                // Records left at a path another repository stands at now are not told to it.
                if !crate::records::io::access::current(&dirs, &item.repo, &item.root) {
                    continue;
                }
                if let Some(Told { warn, text }) = tell(&dirs, &item, (idle_minutes, gone_minutes as u64), &mut world) {
                    emit(if warn { Mark::Warn } else { Mark::Info }, text, Some(Tone::Dim));
                }
            }
        });
        started.is_ok()
    }

    /// What is due now: for each repository's tasks that are working, the session of its clone among `rows`, and what `tasks::core::alert::due` says. It remembers since when a clone has had no session.
    fn collect(
        &mut self,
        rows: &[AgentSessionRow],
        repos: Vec<(String, PathBuf, TaskLog)>,
        now_ms: i64,
        held: &dyn Fn(&str) -> bool,
    ) -> Vec<Due> {
        let mut due_now: Vec<Due> = Vec::new();
        self.logs
            .keep_logs(&repos.iter().map(|(repo, ..)| repo.clone()).collect::<Vec<_>>());
        // A record keeps the directory as the CLI wrote it, so the links are resolved once for each row, as the clone's are.
        let real_cwds: Vec<PathBuf> = rows
            .iter()
            .map(|row| {
                let cwd = Path::new(&row.cwd);
                crate::config::repo_root::resolve(cwd).unwrap_or_else(|| cwd.to_path_buf())
            })
            .collect();
        for (repo, root, log) in repos {
            let working: Vec<_> = self
                .logs
                .tasks_of(&repo, &log)
                .values()
                .filter(|task| task.phase == Phase::Working)
                .cloned()
                .collect();
            for task in working {
                let clone_dir = crate::worker_clone::clones_parent(&root).join(&task.clone);
                let clone_dir = crate::config::repo_root::resolve(&clone_dir).unwrap_or(clone_dir);
                let row = rows
                    .iter()
                    .zip(&real_cwds)
                    .find(|(_, cwd)| crate::worker_clone::inside(cwd, &clone_dir))
                    .map(|(row, _)| row);
                let live = row.map(|row| Live {
                    status: row.status.clone(),
                    idle_seconds: row.idle_seconds,
                });
                let gone_ms = gone_for(&mut self.gone, &format!("{repo}|{}", task.clone), row.is_some(), now_ms);
                // The message that carries the task now: the rejection if the task was sent back, else the assignment.
                let carried = task.rejected_message.as_ref().or(task.assigned_message.as_ref());
                let wait = Wait {
                    since_seconds: seconds_since(&task.since, now_ms),
                    held: carried.is_some_and(|id| held(id)),
                };
                if let Some(kind) = due(&task, live.as_ref(), gone_ms, self.idle_after_seconds, wait) {
                    due_now.push(Due {
                        repo: repo.clone(),
                        root: root.clone(),
                        clone: task.clone.clone(),
                        issue: task.issue.clone(),
                        worker: task.worker,
                        kind,
                    });
                }
            }
        }
        due_now
    }
}

/// Whether the message is still held for its addressee: not delivered (pending) and not read. A message that cannot be found is not held.
fn is_held(store: &Store, id: &str) -> bool {
    store
        .read(id)
        .is_some_and(|message| message.state == State::Pending && message.read_at.is_none())
}

impl World for Teller {
    /// The Organizer's live session: the one in the Organizer's clone that has the role, or the one at its root.
    fn organizer(&mut self, root: &Path) -> Option<Peer> {
        Teller::organizer(self, root)
    }

    fn send(&mut self, dirs: &Dirs, target: &Peer, body: String) -> Result<(), String> {
        Teller::send(self, dirs, target, body).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tasks::core::event::{AlertKind, Kind, sample};
    use crate::tempdir::TempDir;

    fn row(cwd: &str, status: &str, idle: Option<u64>) -> AgentSessionRow {
        let mut row = crate::test_support::session_row();
        row.cwd = cwd.to_string();
        row.status = crate::session_status::Status::from_host(Some(status));
        row.idle_seconds = idle;
        row
    }

    /// A log in a repository with one working task for the clone `repo4`.
    fn log_with_task(scratch: &TempDir) -> (Dirs, String, TaskLog) {
        log_assigned(scratch, "repo-1", None)
    }

    /// The same, where the assignment was carried by the message `id`, in its own repository.
    fn log_with_message(scratch: &TempDir, id: &str) -> (Dirs, String, TaskLog) {
        log_assigned(scratch, "repo-2", Some(id))
    }

    fn log_assigned(scratch: &TempDir, repo: &str, message: Option<&str>) -> (Dirs, String, TaskLog) {
        let dirs = Dirs {
            store: scratch.path.join("agents-harness/messages"),
            outbox: scratch.path.join("outbox"),
        };
        let repo = repo.to_string();
        let log = TaskLog::of(&dirs, &repo);
        let held = log.hold().unwrap();
        let mut event = sample(Kind::Assigned {
            session: None,
            message: message.map(str::to_string),
            note: None,
            flow: None,
            merge_method: None,
        });
        event.repo = repo.clone();
        held.append(&event).unwrap();
        drop(held);
        (dirs, repo, log)
    }

    /// A moment two hours after the assignment in the sample log, plus `offset_ms`: far enough that the age of the phase does not limit the idle time of the older cases.
    fn at(offset_ms: i64) -> i64 {
        crate::iso::parse("2026-11-10T03:00:00.000Z").unwrap() + 7_200_000 + offset_ms
    }

    fn no_hold(_id: &str) -> bool {
        false
    }

    fn alerts(idle_minutes: u64) -> TaskAlerts {
        TaskAlerts::new(true, idle_minutes, std::sync::mpsc::channel().0)
    }

    #[test]
    fn a_task_appended_to_a_log_between_two_looks_is_seen() {
        let scratch = TempDir::new("tasks-alerts-").unwrap();
        let (dirs, repo, log) = log_with_task(&scratch);
        let repos = |log: &TaskLog| vec![(repo.clone(), PathBuf::from("/clones/repo"), log.clone())];
        let mut watch = alerts(30);
        // The task of `repo4` has no session, and the gap starts here.
        assert!(watch.collect(&[], repos(&log), at(0), &no_hold).is_empty());
        // Another task is assigned to another clone after the first look; with no session of its own it is due after its own three minutes.
        let same_log = TaskLog::of(&dirs, &repo);
        let held = same_log.hold().unwrap();
        let mut event = sample(Kind::Assigned {
            session: None,
            message: None,
            note: None,
            flow: None,
            merge_method: None,
        });
        (event.repo, event.clone, event.issue, event.worker) = (repo.clone(), "repo5".into(), "700".into(), 5);
        held.append(&event).unwrap();
        drop(held);
        assert!(watch.collect(&[], repos(&log), at(1_000), &no_hold).is_empty());
        let clones = |due: Vec<Due>| due.into_iter().map(|item| item.clone).collect::<Vec<_>>();
        assert_eq!(
            clones(watch.collect(&[], repos(&log), at(180_000), &no_hold)),
            ["repo4"]
        );
        assert_eq!(
            clones(watch.collect(&[], repos(&log), at(181_000), &no_hold)),
            ["repo4", "repo5"]
        );
    }

    #[test]
    fn a_missing_session_is_due_only_after_the_gap_and_an_idle_worker_only_after_the_threshold() {
        let scratch = TempDir::new("tasks-alerts-").unwrap();
        let (_dirs, repo, log) = log_with_task(&scratch);
        let repos = |log: &TaskLog| vec![(repo.clone(), PathBuf::from("/clones/repo"), log.clone())];
        let kinds = |due: Vec<Due>| due.into_iter().map(|item| item.kind).collect::<Vec<_>>();
        let mut watch = alerts(30);
        // No session for the clone: the gap starts at the first look, and the notice is due once it has lasted three minutes without a break.
        assert!(kinds(watch.collect(&[], repos(&log), at(0), &no_hold)).is_empty());
        assert!(kinds(watch.collect(&[], repos(&log), at(179_000), &no_hold)).is_empty());
        assert_eq!(
            kinds(watch.collect(&[], repos(&log), at(180_000), &no_hold)),
            [AlertKind::NoSession]
        );
        // A session that comes back in between starts the count again.
        let mut again = alerts(30);
        let back = [row("/clones/repo4", "busy", None)];
        assert!(kinds(again.collect(&[], repos(&log), at(0), &no_hold)).is_empty());
        assert!(kinds(again.collect(&back, repos(&log), at(100_000), &no_hold)).is_empty());
        assert!(kinds(again.collect(&[], repos(&log), at(200_000), &no_hold)).is_empty());
        assert!(kinds(again.collect(&[], repos(&log), at(370_000), &no_hold)).is_empty());
        assert_eq!(
            kinds(again.collect(&[], repos(&log), at(380_000), &no_hold)),
            [AlertKind::NoSession]
        );
        // An idle Worker: below the threshold nothing, at it the notice; busy, whatever the idle time.
        let mut idle = alerts(30);
        assert!(
            kinds(idle.collect(
                &[row("/clones/repo4", "idle", Some(1799))],
                repos(&log),
                at(0),
                &no_hold
            ))
            .is_empty()
        );
        assert_eq!(
            kinds(idle.collect(
                &[row("/clones/repo4", "idle", Some(1800))],
                repos(&log),
                at(1),
                &no_hold
            )),
            [AlertKind::Idle]
        );
        assert!(
            kinds(idle.collect(
                &[row("/clones/repo4", "busy", Some(9999))],
                repos(&log),
                at(2),
                &no_hold
            ))
            .is_empty()
        );
        // A session of another clone is not this clone's.
        assert!(
            kinds(alerts(30).collect(
                &[row("/clones/repo5", "idle", Some(9999))],
                repos(&log),
                at(0),
                &no_hold
            ))
            .is_empty(),
            "the clone has no session of its own"
        );
        // The idle notice is off at 0.
        assert!(
            kinds(alerts(0).collect(
                &[row("/clones/repo4", "idle", Some(99999))],
                repos(&log),
                at(0),
                &no_hold
            ))
            .is_empty()
        );
    }

    #[test]
    fn a_session_recorded_through_a_link_is_the_clones_and_a_neighbour_with_the_same_start_is_not() {
        let scratch = TempDir::new("tasks-alerts-link-").unwrap();
        let (_dirs, repo, log) = log_with_task(&scratch);
        let base = TempDir::new("tasks-alerts-clones-").unwrap();
        let parent = std::fs::canonicalize(&base.path).unwrap();
        let (clone, neighbour) = (parent.join("repo4"), parent.join("repo44"));
        std::fs::create_dir_all(&clone).unwrap();
        std::fs::create_dir_all(&neighbour).unwrap();
        let link = parent.join("link");
        std::os::unix::fs::symlink(&parent, &link).unwrap();
        let repos = |log: &TaskLog| vec![(repo.clone(), parent.join("repo"), log.clone())];
        let idle_due = |cwd: &Path| {
            let rows = [row(&cwd.display().to_string(), "idle", Some(1800))];
            alerts(30)
                .collect(&rows, repos(&log), at(0), &no_hold)
                .into_iter()
                .map(|item| item.kind)
                .collect::<Vec<_>>()
        };
        // Passing examples: the clone as written, and through a link.
        for cwd in [clone.clone(), link.join("repo4"), link.join("repo4/sub")] {
            assert_eq!(idle_due(&cwd), [AlertKind::Idle], "{}", cwd.display());
        }
        // Failing examples: a neighbour whose name only starts the same, also through a link (no session of the clone, so the gap only starts).
        for cwd in [neighbour.clone(), link.join("repo44")] {
            assert!(idle_due(&cwd).is_empty(), "{}", cwd.display());
        }
    }

    #[test]
    fn the_idle_notice_counts_from_the_assignment_and_waits_for_a_held_message() {
        let scratch = TempDir::new("tasks-alerts-").unwrap();
        let (_dirs, repo, log) = log_with_task(&scratch);
        let repos = |log: &TaskLog| vec![(repo.clone(), PathBuf::from("/clones/repo"), log.clone())];
        let kinds = |due: Vec<Due>| due.into_iter().map(|item| item.kind).collect::<Vec<_>>();
        let assigned = crate::iso::parse("2026-11-10T03:00:00.000Z").unwrap();
        let idle40 = [row("/clones/repo4", "idle", Some(2400))];
        // Failing: the session was idle for 40 minutes before the assignment, which was made a moment ago, and 29 minutes 59 seconds ago.
        assert!(kinds(alerts(30).collect(&idle40, repos(&log), assigned + 139, &no_hold)).is_empty());
        assert!(kinds(alerts(30).collect(&idle40, repos(&log), assigned + 1_799_000, &no_hold)).is_empty());
        // Passing: 30 minutes after the assignment, idle all along; and a Worker that was busy and has been idle for 30 minutes since.
        assert_eq!(
            kinds(alerts(30).collect(&idle40, repos(&log), assigned + 1_800_000, &no_hold)),
            [AlertKind::Idle]
        );
        let idle30 = [row("/clones/repo4", "idle", Some(1800))];
        assert_eq!(
            kinds(alerts(30).collect(&idle30, repos(&log), assigned + 7_200_000, &no_hold)),
            [AlertKind::Idle]
        );
        let idle29 = [row("/clones/repo4", "idle", Some(1799))];
        assert!(kinds(alerts(30).collect(&idle29, repos(&log), assigned + 7_200_000, &no_hold)).is_empty());
        // The assignment was carried by a message. Passing: it was delivered, so the idle time counts. Failing: it is still held for the Worker, so nothing is due however long ago the task was assigned.
        let (_dirs, repo, with_message) = log_with_message(&scratch, "m-1a-b2");
        let repos = |log: &TaskLog| vec![(repo.clone(), PathBuf::from("/clones/repo"), log.clone())];
        let asked = std::cell::RefCell::new(Vec::new());
        let held = |id: &str| {
            asked.borrow_mut().push(id.to_string());
            true
        };
        let delivered = |_id: &str| false;
        let later = assigned + 7_200_000;
        assert!(kinds(alerts(30).collect(&idle40, repos(&with_message), later, &held)).is_empty());
        assert_eq!(
            asked.into_inner(),
            ["m-1a-b2"],
            "the message of the assignment is the one asked about"
        );
        assert_eq!(
            kinds(alerts(30).collect(&idle40, repos(&with_message), later, &delivered)),
            [AlertKind::Idle]
        );
    }
}
