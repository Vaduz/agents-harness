//! Where the command was typed: this clone, what it is (the Organizer's, a Worker's, neither), the Organizer's clone, and the key of the repository.
//!
//! What a clone is comes from the directories next to it (`worker_clone::readings`), not from the layout: a sibling counts only if it is a git clone of the same repository (the same `origin`, SSH and HTTPS of one repository being the same; or one of the two has the other's path as its `origin`, as a clone that `start` made from an Organizer's clone without one), and what it accepts as a Worker's number is
//! its own `[launch] max_workers` plus the numbers an old layout of it lists.
//!
//! This module reads the machine, so a `core` does not read it; the pure part is in `worker_clone`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::config::{defaults, repo_root};
use crate::launch_layout::{layout_rel, worker_numbers};
use crate::process::git::git_in;
use crate::worker_clone::{Allowed, Place, classify, comparable, repo_key};

/// The place, decided.
#[derive(Clone, Debug)]
pub struct Here {
    /// This clone, with its symbolic links resolved.
    pub root: PathBuf,
    /// The directory name of this clone.
    pub name: String,
    pub place: Place,
    /// The Organizer's clone (this one when it is the Organizer's).
    pub organizer_root: PathBuf,
    /// The numbers of the Worker clones that exist next to the Organizer's clone, in ascending order.
    pub numbers: Vec<u32>,
    pub repo: String,
}

/// The `origin` of the clone in `dir`, as a place to compare: a path (an absolute path or a `file://` URL) as the real path it names, a remote URL as its host and path (`worker_clone::comparable`, so that SSH and HTTPS of one repository read as one), any other form as written. None if it has none or git cannot be read.
pub fn origin_of(dir: &Path) -> Option<String> {
    let url = git_in(dir, &["config", "--get", "remote.origin.url"], 20)
        .filter(crate::process::Done::success)
        .map(|done| done.stdout.trim().to_string())
        .filter(|url| !url.is_empty())?;
    let path = url.strip_prefix("file://").unwrap_or(&url);
    Some(match path.starts_with('/') {
        true => real(Path::new(path)).to_string_lossy().to_string(),
        false => comparable(&url),
    })
}

/// `path` with its symbolic links resolved (as written if it does not exist).
fn real(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Whether the clones in `a` and `b` are of one repository: the same `origin` (neither has one: the same), or one's `origin` is the other's own path. `start` makes a Worker's clone from the Organizer's clone itself
/// when the Organizer's clone has no `origin`, so the Worker's `origin` is the Organizer's path.
fn same_repository(a: (&Path, &Option<String>), b: (&Path, &Option<String>)) -> bool {
    let names =
        |origin: &Option<String>, other: &Path| origin.as_ref().is_some_and(|origin| Path::new(origin) == real(other));
    a.1 == b.1 || names(a.1, b.0) || names(b.1, a.0)
}

/// A test of whether the git clone in a directory is one of the repository of the clone in `root`, whose `origin` is read once for all the directories asked about.
pub fn kin_to(root: &Path) -> impl Fn(&Path) -> bool + '_ {
    let origin = origin_of(root);
    move |dir| same_repository((dir, &origin_of(dir)), (root, &origin))
}

/// The largest Worker number the clone in `dir` accepts, from its settings file: `[launch] max_workers`, or the default when it is not written, not an integer, or below 1.
fn max_workers_of(dir: &Path) -> u32 {
    crate::config::other::written_key_at(dir, "launch", "max_workers")
        .and_then(|value| value.as_integer())
        .filter(|max| *max >= 1)
        .and_then(|max| u32::try_from(max).ok())
        .unwrap_or_else(|| u32::try_from(defaults::int("launch", "MAX_WORKERS")).unwrap_or(1))
}

/// The directories next to one clone, as `worker_clone::readings` asks about them.
struct Neighbours {
    root: PathBuf,
    parent: PathBuf,
    origin: Option<String>,
    asked: RefCell<HashMap<String, Option<Allowed>>>,
}

impl Neighbours {
    fn of(root: &Path) -> Neighbours {
        Neighbours {
            root: root.to_path_buf(),
            parent: root.parent().unwrap_or(root).to_path_buf(),
            origin: origin_of(root),
            asked: RefCell::new(HashMap::new()),
        }
    }

    /// What the sibling `name` accepts if it is a git clone of the same repository, None otherwise.
    fn kin(&self, name: &str) -> Option<Allowed> {
        if let Some(known) = self.asked.borrow().get(name) {
            return known.clone();
        }
        let dir = self.parent.join(name);
        let allowed = (dir.join(".git").exists()
            && same_repository((&dir, &origin_of(&dir)), (&self.root, &self.origin)))
        .then(|| Allowed {
            max: max_workers_of(&dir),
            listed: worker_numbers(&std::fs::read_to_string(dir.join(layout_rel(&dir))).unwrap_or_default())
                .iter()
                .filter_map(|number| number.parse().ok())
                .collect(),
        });
        self.asked.borrow_mut().insert(name.to_string(), allowed.clone());
        allowed
    }
}

/// Decides the place of `root` from the directories next to it.
pub fn here_of(root: &Path) -> Here {
    let root = repo_root::resolve(root).unwrap_or_else(|| root.to_path_buf());
    let name = crate::worker_clone::repo_name(&root);
    let near = Neighbours::of(&root);
    // A directory that is not a git clone is neither an Organizer's nor a Worker's.
    let place = if root.join(".git").exists() {
        classify(&name, &|other| near.kin(other))
    } else {
        Place::Outside
    };
    let organizer = match &place {
        Place::Worker { organizer, .. } => organizer.clone(),
        _ => name.clone(),
    };
    let organizer_root = match &place {
        Place::Worker { .. } => {
            let dir = near.parent.join(&organizer);
            repo_root::resolve(&dir).unwrap_or(dir)
        }
        _ => root.clone(),
    };
    let numbers = match (&place, near.kin(&organizer)) {
        (Place::Outside, _) | (_, None) => Vec::new(),
        (_, Some(allowed)) => {
            let mut found: Vec<u32> = std::fs::read_dir(&near.parent)
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|entry| {
                    let entry = entry.file_name().to_string_lossy().to_string();
                    let number: u32 = entry.strip_prefix(organizer.as_str())?.parse().ok()?;
                    let reads_so = Place::Worker {
                        number,
                        organizer: organizer.clone(),
                    };
                    (allowed.has(number)
                        && near.kin(&entry).is_some()
                        && classify(&entry, &|other| near.kin(other)) == reads_so)
                        .then_some(number)
                })
                .collect();
            found.sort_unstable();
            found
        }
    };
    Here {
        repo: repo_key(&organizer_root),
        numbers,
        root,
        name,
        place,
        organizer_root,
    }
}

/// The place of this process.
pub fn here() -> Here {
    here_of(repo_root::root())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::load::CONFIG_REL;
    use crate::tempdir::TempDir;

    /// A git clone of `origin` named `name` under `parent`, with the settings it is given (None: no settings file).
    fn clone(parent: &Path, name: &str, origin: &str, settings: Option<&str>) {
        let dir = parent.join(name);
        std::fs::create_dir_all(dir.join(".config")).unwrap();
        for args in [vec!["init", "-q"], vec!["remote", "add", "origin", origin]] {
            assert!(git_in(&dir, &args, 20).unwrap().success(), "{name} {args:?}");
        }
        if let Some(text) = settings {
            std::fs::write(dir.join(CONFIG_REL), text).unwrap();
        }
    }

    fn worker(number: u32, organizer: &str) -> Place {
        Place::Worker {
            number,
            organizer: organizer.into(),
        }
    }

    #[test]
    fn the_roles_come_from_the_clones_next_to_each_other_and_the_limit_in_the_settings() {
        let scratch = TempDir::new("tasks-here-").unwrap();
        let parent = std::fs::canonicalize(&scratch.path).unwrap();
        let url = "git@example.com:me/app.git";
        let eight = Some("[launch]\nmax_workers = 8\n");
        // The machine's own row: `agents-harness` with Workers 2 to 7 (5 included) and the leftovers 52 and 53 of a former Organizer 5.
        clone(&parent, "app", url, eight);
        for number in [2, 3, 4, 5, 6, 7, 52, 53] {
            clone(&parent, &format!("app{number}"), url, eight);
        }
        // Passing examples: the Organizer's clone and the Worker clones, whatever the layout says (none of these has one).
        let organizer = here_of(&parent.join("app"));
        assert_eq!(organizer.place, Place::Organizer);
        assert_eq!(organizer.numbers, [2, 3, 4, 5, 6, 7]);
        for number in [2, 5] {
            let here = here_of(&parent.join(format!("app{number}")));
            assert_eq!(here.place, worker(number, "app"));
            assert_eq!(here.organizer_root, parent.join("app"));
            assert_eq!(here.repo, organizer.repo);
            assert_eq!(here.numbers, organizer.numbers);
        }
        // Failing examples: 52 is over the maximum and `app5` is a Worker, so `app52` is an Organizer that has no Worker.
        let leftover = here_of(&parent.join("app52"));
        assert_eq!(leftover.place, Place::Organizer);
        assert!(leftover.numbers.is_empty());
        assert_ne!(leftover.repo, organizer.repo);
    }

    #[test]
    fn a_sibling_counts_only_if_it_is_a_clone_of_the_same_repository_within_its_limit() {
        let scratch = TempDir::new("tasks-here-").unwrap();
        let parent = std::fs::canonicalize(&scratch.path).unwrap();
        clone(
            &parent,
            "app",
            "git@example.com:me/app.git",
            Some("[launch]\nmax_workers = 3\n"),
        );
        clone(&parent, "app2", "git@example.com:me/app.git", None);
        // Failing examples: another repository of a name that looks like a Worker; a number over the limit; a name that is not a git clone.
        clone(&parent, "app3", "git@example.com:me/other.git", None);
        clone(&parent, "app9", "git@example.com:me/app.git", None);
        std::fs::create_dir_all(parent.join("app1")).unwrap();
        assert_eq!(here_of(&parent.join("app2")).place, worker(2, "app"));
        for name in ["app3", "app9"] {
            assert_eq!(here_of(&parent.join(name)).place, Place::Organizer, "{name}");
        }
        assert_eq!(here_of(&parent.join("app1")).place, Place::Outside);
        assert_eq!(here_of(&parent.join("app")).numbers, [2]);
    }

    #[test]
    fn an_old_layout_that_names_the_workers_is_read_by_the_same_rule() {
        let scratch = TempDir::new("tasks-here-").unwrap();
        let parent = std::fs::canonicalize(&scratch.path).unwrap();
        let url = "git@example.com:me/app.git";
        // The old layout lists 12, over the default maximum.
        clone(&parent, "app", url, None);
        std::fs::create_dir_all(parent.join("app/.agents/harness")).unwrap();
        std::fs::write(
            parent.join("app/.agents/harness/tmuxp.yaml"),
            "x: ${AGENT_REPO_ROOT}2 ${AGENT_REPO_ROOT}12\n",
        )
        .unwrap();
        for number in [2, 12] {
            clone(&parent, &format!("app{number}"), url, None);
        }
        assert_eq!(here_of(&parent.join("app")).numbers, [2, 12]);
        assert_eq!(here_of(&parent.join("app12")).place, worker(12, "app"));
    }

    #[test]
    fn a_worker_clone_whose_origin_is_written_in_another_way_is_still_a_worker() {
        let scratch = TempDir::new("tasks-here-").unwrap();
        let parent = std::fs::canonicalize(&scratch.path).unwrap();
        let eight = Some("[launch]\nmax_workers = 8\n");
        // The row of a real machine: the Organizer's clone and some Workers in HTTPS, the others in SSH.
        clone(&parent, "app", "https://github.com/me/app.git", eight);
        for (number, url) in [
            (2, "git@github.com:me/app.git"),
            (3, "ssh://git@github.com/me/app"),
            (4, "https://GitHub.com/me/app/"),
            (5, "https://github.com/me/app.git"),
        ] {
            clone(&parent, &format!("app{number}"), url, eight);
        }
        // Failing examples: another owner, another repository, another host, and another case of the path are other repositories.
        for (number, url) in [
            (6, "git@github.com:other/app.git"),
            (7, "git@github.com:me/app2.git"),
            (8, "git@gitlab.com:me/app.git"),
        ] {
            clone(&parent, &format!("app{number}"), url, eight);
        }
        let organizer = here_of(&parent.join("app"));
        assert_eq!(organizer.numbers, [2, 3, 4, 5]);
        for number in [2, 3, 4, 5] {
            let here = here_of(&parent.join(format!("app{number}")));
            assert_eq!(here.place, worker(number, "app"), "app{number}");
            assert_eq!(here.organizer_root, parent.join("app"));
            assert_eq!(here.repo, organizer.repo, "app{number}");
            assert_eq!(here.numbers, organizer.numbers);
        }
        for number in [6, 7, 8] {
            let here = here_of(&parent.join(format!("app{number}")));
            assert_eq!(here.place, Place::Organizer, "app{number}");
            assert_ne!(here.repo, organizer.repo, "app{number}");
        }
        // The same row seen from an Organizer's clone written in SSH.
        std::fs::remove_dir_all(parent.join("app")).unwrap();
        clone(&parent, "app", "git@github.com:me/app.git", eight);
        assert_eq!(here_of(&parent.join("app")).numbers, [2, 3, 4, 5]);
    }

    #[test]
    fn a_clone_made_from_an_organizer_without_an_origin_reads_as_its_worker() {
        let scratch = TempDir::new("tasks-here-").unwrap();
        let parent = std::fs::canonicalize(&scratch.path).unwrap();
        // The Organizer's clone has no origin, so `start` clones the Workers from the clone itself: from its path, from a `file://` URL of it, and (here) through a symbolic link to it.
        let app = parent.join("app");
        std::fs::create_dir_all(&app).unwrap();
        assert!(git_in(&app, &["init", "-q"], 20).unwrap().success());
        std::os::unix::fs::symlink(&app, parent.join("alias")).unwrap();
        let clone_from = |url: String, name: &str| {
            let dir = parent.join(name);
            assert!(
                git_in(&parent, &["clone", "-q", &url, dir.to_str().unwrap()], 20)
                    .unwrap()
                    .success(),
                "{name}"
            );
        };
        clone_from(app.display().to_string(), "app2");
        clone_from(format!("file://{}", app.display()), "app3");
        clone_from(parent.join("alias").display().to_string(), "app4");
        // Failing examples: a clone whose origin is the path of another directory, and one with a URL that is not a path.
        clone(&parent, "app5", parent.join("elsewhere").to_str().unwrap(), None);
        clone(&parent, "app6", "git@example.com:me/app.git", None);
        let organizer = here_of(&app);
        assert_eq!(organizer.place, Place::Organizer);
        assert_eq!(organizer.numbers, [2, 3, 4]);
        for number in [2, 3, 4] {
            let here = here_of(&parent.join(format!("app{number}")));
            assert_eq!(here.place, worker(number, "app"), "app{number}");
            assert_eq!(here.organizer_root, app);
            assert_eq!(here.repo, organizer.repo);
        }
        for name in ["app5", "app6"] {
            assert_eq!(here_of(&parent.join(name)).place, Place::Organizer, "{name}");
        }
    }
}
