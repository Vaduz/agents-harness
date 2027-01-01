//! What the watch reads of the cloud Workers recorded on this machine: their names from the names of the record files (never the records, which hold the id and the address of each session), whether the
//! records are still those of the clone at their path, and each one's task from the tasks log of its repository. Reads only, and asks nothing of GitHub or claude.ai.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::message::io::dirs::Dirs;
use crate::records::io::{access, claims, clone_id};
use crate::tasks::core::state::Phase;
use crate::tasks::io::store::{TaskLog, tasks_root};
use crate::tasks::io::watch::TaskWatch;
use crate::watch::core::types::cloud::{CloudTask, CloudWorkerRow};
use crate::worker_clone::repo_name;
use crate::workers::cloud::records;

/// How long the answer to "whose are the records of this key" is kept. It asks git for the `origin` of the clone, and changes only when a clone is moved or replaced.
const OWNER_TTL: Duration = Duration::from_secs(60);

/// The Organizer's clone of the repository `key`: the one its cloud Worker records remember, else the one its tasks log remembers, else the one its claim names. It is None where that clone is gone, or where
/// the records under the key are not its own any more (the rule of the tasks of the sessions: `records::io::access::current`), or where the cloud Worker records remember the id of another clone. A repository none of the three names is left out, since nobody can say whose it is.
fn owner(dirs: &Dirs, key: &str) -> Option<PathBuf> {
    let root = records::clone_of(dirs, key)
        .or_else(|| {
            let text = std::fs::read_to_string(tasks_root(dirs).join(key).join("root")).ok()?;
            Some(PathBuf::from(text.trim()))
        })
        .or_else(|| {
            let claimed = claims::read(dirs, key).ok()?.owner?;
            Some(PathBuf::from(claimed.root))
        })?;
    let another = records::clone_id_of(dirs, key).is_some_and(|id| clone_id::read(&root).as_ref() != Some(&id));
    (!another && root.is_absolute() && root.join(".git").exists() && access::current(dirs, key, &root)).then_some(root)
}

/// What is kept between ticks: the owner of each key (for `OWNER_TTL`) and the followed tasks logs.
#[derive(Default)]
pub struct CloudReader {
    owners: HashMap<String, (Instant, Option<PathBuf>)>,
    logs: TaskWatch,
}

impl CloudReader {
    fn owner(&mut self, dirs: &Dirs, key: &str, now: Instant) -> Option<PathBuf> {
        if let Some((at, root)) = self.owners.get(key)
            && now.saturating_duration_since(*at) < OWNER_TTL
        {
            return root.clone();
        }
        let root = owner(dirs, key);
        self.owners.insert(key.to_string(), (now, root.clone()));
        root
    }

    /// The rows now, in the order of the repositories' names and then of the numbers. With `tasks` off no log is read.
    pub fn read(&mut self, dirs: &Dirs, tasks: bool, now: Instant) -> Vec<CloudWorkerRow> {
        let recorded = records::recorded(dirs);
        let keys: Vec<String> = recorded.iter().map(|(key, _)| key.clone()).collect();
        self.owners.retain(|key, _| keys.contains(key));
        self.logs.keep_logs(&keys);
        let mut rows = Vec::new();
        for (key, names) in recorded {
            let Some(root) = self.owner(dirs, &key, now) else {
                continue;
            };
            let repo = repo_name(&root);
            let held = tasks.then(|| self.logs.tasks_of(&key, &TaskLog::of(dirs, &key)));
            rows.extend(names.into_iter().map(|name| {
                let task = match held {
                    None => CloudTask::Unread,
                    Some(held) => {
                        held.get(&name)
                            .filter(|task| task.phase != Phase::Done)
                            .map_or(CloudTask::Free, |task| CloudTask::Held {
                                issue: task.issue.clone(),
                                phase: task.phase,
                                pr: task.pr,
                                since_ms: crate::iso::parse(&task.since),
                            })
                    }
                };
                CloudWorkerRow {
                    name,
                    repo: repo.clone(),
                    task,
                }
            }));
        }
        rows.sort_by(|a, b| a.repo.cmp(&b.repo));
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::records::core::claim::{Claim, Owner};
    use crate::tasks::core::event::{Kind, sample};
    use crate::tempdir::TempDir;
    use crate::worker_clone::repo_key;
    use std::fs;

    fn append(log: &TaskLog, name: &str, kind: Kind) {
        let mut event = sample(kind);
        (event.clone, event.issue) = (name.into(), "220".into());
        log.hold().unwrap().append(&event).unwrap();
    }

    fn assigned() -> Kind {
        Kind::Assigned {
            session: None,
            message: None,
            note: None,
            flow: Some("pr".into()),
            merge_method: None,
        }
    }

    #[test]
    fn a_row_follows_the_tasks_log_and_goes_with_the_clone_it_was_recorded_for() {
        let scratch = TempDir::new("cloud-watch-").unwrap();
        let dirs = Dirs {
            store: scratch.path.join("state/agents-harness/messages"),
            outbox: scratch.path.join("outbox"),
        };
        let clone = std::fs::canonicalize(&scratch.path).unwrap().join("app");
        let key = repo_key(&clone);
        let records_dir = dirs.beside("cloud-workers").join(&key);
        fs::create_dir_all(&records_dir).unwrap();
        fs::write(records_dir.join("cloud-1.json"), "{}").unwrap();
        fs::write(records_dir.join("root"), clone.display().to_string()).unwrap();
        let base = Instant::now();
        let mut reader = CloudReader::default();
        let mut at = 0;
        // Each look is a minute after the one before, so the owner is decided again.
        let mut look = |tasks: bool| {
            at += 61;
            reader.read(&dirs, tasks, base + Duration::from_secs(at))
        };
        // Failing example: there is no clone at the path.
        assert_eq!(look(true), Vec::new());
        fs::create_dir_all(clone.join(".git")).unwrap();
        let row = |task| CloudWorkerRow {
            name: "cloud-1".into(),
            repo: "app".into(),
            task,
        };
        assert_eq!(look(true), [row(CloudTask::Free)]);
        let log = TaskLog::of(&dirs, &key);
        let since_ms = crate::iso::parse("2026-11-10T03:00:00.000Z");
        let held = |phase, pr| CloudTask::Held {
            issue: "220".into(),
            phase,
            pr,
            since_ms,
        };
        append(&log, "cloud-1", assigned());
        assert_eq!(look(true), [row(held(Phase::Working, None))]);
        let reported = Kind::Reported {
            commit: "0123456789ab".into(),
            message: None,
            summary: None,
            pr: Some(225),
            branch: Some("issue-220".into()),
        };
        append(&log, "cloud-1", reported);
        assert_eq!(look(true), [row(held(Phase::Reported, Some(225)))]);
        assert_eq!(look(false), [row(CloudTask::Unread)]);
        // A finished task is none, pull request and all.
        append(&log, "cloud-1", Kind::Accepted);
        assert_eq!(look(true), [row(CloudTask::Free)]);
        // The records remember a clone by its id: the one at the path now has it (passing), or has another (failing), even where the claim names the clone at the path and nothing else is recorded.
        fs::remove_dir_all(tasks_root(&dirs).join(&key)).unwrap();
        let (mine, other) = ("a".repeat(32), "b".repeat(32));
        fs::create_dir_all(clone.join(".git/agents-harness")).unwrap();
        fs::write(clone.join(".git/agents-harness/repository-id"), &mine).unwrap();
        assert_eq!(clone_id::read(&clone).as_ref(), Some(&mine));
        let claim = Claim {
            owner: Some(Owner {
                id: Some(mine.clone()),
                origin: None,
                root: clone.display().to_string(),
                at: "2026-11-10T03:00:00.000Z".into(),
            }),
            former: Vec::new(),
        };
        claims::write(&dirs, &key, &claim).unwrap();
        fs::write(records_dir.join("clone-id"), &mine).unwrap();
        assert_eq!(look(true), [row(CloudTask::Free)]);
        fs::write(records_dir.join("clone-id"), &other).unwrap();
        assert_eq!(look(true), Vec::new());
        fs::remove_file(records_dir.join("clone-id")).unwrap();
        // Failing example: no record is left.
        fs::remove_file(records_dir.join("cloud-1.json")).unwrap();
        assert_eq!(look(true), Vec::new());
    }
}
