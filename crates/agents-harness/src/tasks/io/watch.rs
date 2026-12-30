//! What the watch reads of the tasks: the cell of each session's task for the table, and the repositories whose logs it looks at for the notices.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::clone_place::{Here, here_of};
use crate::follow::Follow;
use crate::message::io::dirs::Dirs;
use crate::tasks::core::state::{Phase, Task, TaskCell};
use crate::tasks::io::store::{TaskLog, tasks_root};
use crate::watch::core::types::session::AgentSessionRow;
use crate::worker_clone::Place;

/// How long the place of a clone (what it is, and which clones are its neighbours) is remembered by the watch, measured on the monotonic clock (a clock that is set back does not keep an answer longer). Deciding it asks git for the `origin` of the clone and of each neighbour and reads their settings, and
/// it changes only when someone makes or removes a clone or rewrites an `origin` or a limit, so a minute of delay is within what those actions take (→ docs/decisions/architecture.md#watch-は-tick-ごとの仕事を元の値が変わるまで覚える).
const PLACE_TTL: Duration = Duration::from_secs(60);

/// What the watch keeps between ticks to show the tasks: the places it has decided (for `PLACE_TTL`) and, per repository, the map of tasks, built by following the lines appended to the log (the lines themselves are not kept).
#[derive(Default)]
pub struct TaskWatch {
    places: HashMap<PathBuf, (Instant, Here)>,
    /// Whether the records of the repository of each place are its own, decided with the place.
    usable: HashMap<PathBuf, bool>,
    logs: HashMap<String, Follow<BTreeMap<String, Task>>>,
}

impl TaskWatch {
    /// The place of `root`, decided again once `PLACE_TTL` has passed since it was decided.
    fn place(&mut self, root: &Path, now: Instant, decide: &dyn Fn(&Path) -> Here) -> Here {
        if let Some((at, here)) = self.places.get(root)
            && now.saturating_duration_since(*at) < PLACE_TTL
        {
            return here.clone();
        }
        let here = decide(root);
        self.usable.remove(root);
        self.places.insert(root.to_path_buf(), (now, here.clone()));
        here
    }

    /// Whether the records of the repository of `here` are its own, asked once for as long as the place is remembered.
    fn usable_at(&mut self, dirs: &Dirs, root: &Path, here: &Here) -> bool {
        *self
            .usable
            .entry(root.to_path_buf())
            .or_insert_with(|| crate::records::io::access::usable(dirs, &here.organizer_root))
    }

    /// The tasks of the repository `repo`, as `fold` of the whole log gives them, read only for the lines appended since the last look (a log that was replaced or made smaller is read again). What is kept is the map of tasks,
    /// not the lines.
    pub fn tasks_of(&mut self, repo: &str, log: &TaskLog) -> &BTreeMap<String, Task> {
        log.follow(self.logs.entry(repo.to_string()).or_default()).0
    }

    /// Forgets the followed logs of the repositories that are not in `repos`.
    pub fn keep_logs(&mut self, repos: &[String]) {
        self.logs.retain(|repo, _| repos.contains(repo));
    }

    /// Forgets the repositories that no session works in any more.
    fn retain(&mut self, repos: &[String], roots: &[PathBuf]) {
        self.logs.retain(|repo, _| repos.contains(repo));
        self.places.retain(|root, _| roots.contains(root));
        self.usable.retain(|root, _| roots.contains(root));
    }
}

/// The task of each session that works in a Worker clone with one that is not done, by pid. A session outside every Worker clone, or whose clone holds none, has no entry. The answer is what `fold` of the whole log gives
/// (the watch keeps the map of tasks and reads only the lines that are appended), except that the place of a clone is the one decided up to `PLACE_TTL` ago.
pub fn cells_for(dirs: &Dirs, rows: &[AgentSessionRow], watch: &mut TaskWatch) -> BTreeMap<u32, TaskCell> {
    cells_with(dirs, rows, Instant::now(), watch, &here_of)
}

fn cells_with(
    dirs: &Dirs,
    rows: &[AgentSessionRow],
    now: Instant,
    watch: &mut TaskWatch,
    decide: &dyn Fn(&Path) -> Here,
) -> BTreeMap<u32, TaskCell> {
    if !tasks_root(dirs).is_dir() {
        return BTreeMap::new();
    }
    let mut cells = BTreeMap::new();
    let (mut repos, mut roots) = (Vec::new(), Vec::new());
    for row in rows.iter().filter(|row| !row.cwd.is_empty()) {
        let Some(root) = crate::config::repo_root::find_root_from(Some(Path::new(&row.cwd))) else {
            continue;
        };
        let here = watch.place(&root, now, decide);
        roots.push(root.clone());
        if !matches!(here.place, Place::Worker { .. }) || !watch.usable_at(dirs, &root, &here) {
            continue;
        }
        repos.push(here.repo.clone());
        if let Some(task) = watch
            .tasks_of(&here.repo, &TaskLog::of(dirs, &here.repo))
            .get(&here.name)
            .filter(|task| task.phase != Phase::Done)
        {
            cells.insert(row.pid, TaskCell::of(task));
        }
    }
    watch.retain(&repos, &roots);
    cells
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tasks::core::event::{Kind, sample};
    use crate::tasks::core::state::fold;
    use crate::tempdir::TempDir;
    use std::cell::Cell;

    fn assign(log: &TaskLog, issue: &str) {
        let mut event = sample(Kind::Assigned {
            session: None,
            message: None,
            note: None,
            flow: None,
            merge_method: None,
        });
        (event.clone, event.issue) = ("app2".into(), issue.into());
        log.hold().unwrap().append(&event).unwrap();
    }

    fn worker_here(root: &Path) -> Here {
        Here {
            root: root.to_path_buf(),
            name: "app2".into(),
            place: Place::Worker {
                number: 2,
                organizer: "app".into(),
            },
            organizer_root: root.to_path_buf(),
            numbers: vec![2],
            repo: "repo-x".into(),
        }
    }

    #[test]
    fn the_table_follows_the_log_and_asks_for_a_place_once_a_minute_however_large_the_log_is() {
        let scratch = TempDir::new("tasks-watch-").unwrap();
        let state = scratch.path.join("state/agents-harness");
        let dirs = Dirs {
            store: state.join("messages"),
            outbox: scratch.path.join("outbox"),
        };
        let clone = scratch.path.join("app2");
        std::fs::create_dir_all(clone.join(".git")).unwrap();
        let log = TaskLog::of(&dirs, "repo-x");
        let mut row = crate::test_support::session_row();
        (row.pid, row.cwd) = (7, clone.display().to_string());
        let rows = [row];
        let asked = Cell::new(0);
        let decide = |root: &Path| {
            asked.set(asked.get() + 1);
            worker_here(root)
        };
        let mut watch = TaskWatch::default();
        let base = Instant::now();
        let at = |ms: u64| base + Duration::from_millis(ms);
        // Failing example: no tasks directory, nothing to show.
        assert!(cells_with(&dirs, &rows, at(0), &mut watch, &decide).is_empty());
        assign(&log, "1");
        for _ in 0..200 {
            assign(&log, "1");
        }
        let cells = cells_with(&dirs, &rows, at(0), &mut watch, &decide);
        assert_eq!(cells.get(&7).map(|cell| cell.issue.as_str()), Some("1"));
        // Passing example: a look that finds nothing new reads no byte of the log and does not ask for the place again.
        let before = watch.logs["repo-x"].read_bytes;
        for ms in [1_000, 30_000, 59_999] {
            assert_eq!(cells_with(&dirs, &rows, at(ms), &mut watch, &decide), cells);
        }
        assert_eq!((watch.logs["repo-x"].read_bytes, asked.get()), (before, 1));
        // A line that was added shows on the next look; the place is decided again after a minute.
        assign(&log, "2");
        let cells = cells_with(&dirs, &rows, at(60_000), &mut watch, &decide);
        assert_eq!(cells.get(&7).map(|cell| cell.issue.as_str()), Some("2"));
        assert_eq!(asked.get(), 2);
        // The same table as a read of the whole log, and a session that is gone leaves no memory behind.
        assert_eq!(cells.get(&7).unwrap(), &TaskCell::of(&fold(&log.read().0)["app2"]));
        assert!(cells_with(&dirs, &[], at(61_000), &mut watch, &decide).is_empty());
        assert!(watch.logs.is_empty() && watch.places.is_empty());
        // The alerts' followers drop a repository that has no log any more.
        cells_with(&dirs, &rows, at(62_000), &mut watch, &decide);
        watch.keep_logs(&[]);
        assert!(watch.logs.is_empty());
    }
}
