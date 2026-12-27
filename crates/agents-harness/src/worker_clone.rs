//! Where a Worker's clone is: the one rule that turns the Organizer's clone and a Worker number into a directory, and its reverse. `message send --to worker:<number>`, `restart --worker`, `start`, and
//! `workers` all read it here (→ docs/decisions/architecture.md#worker-の-clone-のディレクトリを決める規則は-crate-直下に-1-本).
//!
//! It also holds the rule for the reverse question about a session: whether a working directory is in a clone (`inside`).
//!
//! The rule: a Worker clone is the sibling `<name><number>` of the Organizer's clone, where `<name>` is the directory name of the Organizer's clone and `<number>` is written without a sign or a leading zero.
//! There are two forms of the answer. `clone_dir` is the path as the rule writes it, for a caller that creates the clone or starts something in it. `clone_resolved` is the same path with its symbolic links
//! resolved (`config::repo_root::resolve`), for a caller that compares it with a directory a process reports, which is always the real path.

use std::fmt::Display;
use std::path::{Path, PathBuf};

use crate::message::core::ids::file_safe;
use crate::sha256;

/// Whether `cwd` is `clone` or somewhere under it. This is the one rule for "the session works in this clone" (the guard of the phases, the pull guard of the dashboard, `Peer::works_in`, the Organizer's candidates, the task alerts and
/// the tmp cleanup all read it). It compares path components and does not touch the file system, so a directory beside the clone whose name only starts the same (`<clone>2`) is not inside, and a trailing `/`, `//` or `/./` do not
/// matter. A caller that compares with a directory a process reports resolves the links of both sides first (`watch::io::sessions::in_clone::mark`).
pub fn inside(cwd: &Path, clone: &Path) -> bool {
    cwd.starts_with(clone)
}

/// The directory name of the Organizer's clone. It is also the prefix of the Worker clones' names. An empty string if `root` has no name (`/`).
pub fn repo_name(root: &Path) -> String {
    root.file_name()
        .map_or(String::new(), |name| name.to_string_lossy().to_string())
}

/// The directory in which the Organizer's clone and the Worker clones sit: the parent of the root (the root itself if it has none).
pub fn clones_parent(root: &Path) -> &Path {
    root.parent().unwrap_or(root)
}

/// The path of the Worker clone `number` from the parent directory and the name: the rule itself. For a caller that already holds the two (the Worker manager keeps them).
///
/// `number` is anything that prints as the number: a `u32`, or the digits as the layout of `start` writes them (a layout that names `${AGENT_REPO_ROOT}02` names the directory `<name>02`, which is read as written).
pub fn clone_path(parent: &Path, name: &str, number: impl Display) -> PathBuf {
    parent.join(format!("{name}{number}"))
}

/// The Worker clone `number` of the Organizer's clone `root`, as the rule writes it. The directory need not exist.
pub fn clone_dir(root: &Path, number: impl Display) -> PathBuf {
    clone_path(clones_parent(root), &repo_name(root), number)
}

/// The directory name of the Worker clone `number` of the Organizer's clone `root`: the last part of `clone_dir`. For a caller that names a clone by its name, as the conversations the `recall` verbs read do.
pub fn clone_dir_name(root: &Path, number: impl Display) -> String {
    clone_dir(root, number)
        .file_name()
        .map_or(String::new(), |name| name.to_string_lossy().to_string())
}

/// The same with its symbolic links resolved, as the process table reports a directory. A directory that does not exist is resolved as far as it exists.
pub fn clone_resolved(root: &Path, number: u32) -> PathBuf {
    let dir = clone_dir(root, number);
    crate::config::repo_root::resolve(&dir).unwrap_or(dir)
}

/// The clone number of a directory: `<name><number>` directly under `parent` (a deeper directory counts as the clone it is under). None for any other directory, including the
/// Organizer's own clone (`<name>`), whose name has no number.
pub fn clone_number(dir: &Path, parent: &Path, name: &str) -> Option<(u32, PathBuf)> {
    let first = dir.strip_prefix(parent).ok()?.components().next()?;
    let entry = first.as_os_str().to_str()?;
    let digits = entry.strip_prefix(name)?;
    let number: u32 = digits.parse().ok()?;
    // A number is written without a sign or a leading zero.
    (digits == number.to_string() && number >= 1).then(|| (number, parent.join(entry)))
}

/// The numbers an Organizer's clone accepts for its Worker clones: `1..=highest(max)` (`max` is the `[launch] max_workers` of that clone, a count of Workers) and the numbers a layout that names its Worker panes lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Allowed {
    pub max: u32,
    pub listed: Vec<u32>,
}

/// The highest clone number a Worker can have when at most `max` Workers exist: numbers start at `FIRST_NUMBER` (2), so `max` Workers use `2..=max + 1`.
pub fn highest(max: u32) -> u32 {
    // No Worker, no number (`max_workers` is 1 or more in a real setting).
    if max == 0 {
        return 0;
    }
    max.saturating_add(crate::workers::limits::FIRST_NUMBER - 1)
}

impl Allowed {
    pub fn has(&self, number: u32) -> bool {
        (1..=highest(self.max)).contains(&number) || self.listed.contains(&number)
    }
}

/// The ways the directory name `name` reads as a Worker clone: every `(X, d)` where `name` is `X` followed by the number `d`, `kin(X)` says `X` is a clone of the same repository and
/// accepts `d`, and `X` itself has no reading (a clone that is a Worker is not an Organizer). The rule is the reverse of `clone_path`; what is on disk is asked through `kin`, which returns
/// None for a name that is not a sibling clone of the same repository.
pub fn readings(name: &str, kin: &dyn Fn(&str) -> Option<Allowed>) -> Vec<(String, u32)> {
    let digits = name.len() - name.trim_end_matches(|ch: char| ch.is_ascii_digit()).len();
    let mut out = Vec::new();
    for at in (name.len() - digits)..name.len() {
        // A number is written without a leading zero, and the name of `X` is not empty.
        if at == 0 || name[at..].starts_with('0') {
            continue;
        }
        let Ok(number) = name[at..].parse::<u32>() else {
            continue;
        };
        let organizer = &name[..at];
        if kin(organizer).is_some_and(|allowed| allowed.has(number)) && readings(organizer, kin).is_empty() {
            out.push((organizer.to_string(), number));
        }
    }
    out
}

/// What the clone the command was typed in is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    Organizer,
    /// Worker `number`, whose Organizer's clone has the directory name `organizer`.
    Worker {
        number: u32,
        organizer: String,
    },
    Outside,
}

/// The place of the clone named `name`. `kin` answers, for the name of a directory next to the clone, what it accepts when it is a clone of the same repository (None otherwise).
pub fn classify(name: &str, kin: &dyn Fn(&str) -> Option<Allowed>) -> Place {
    let mut found = readings(name, kin);
    match found.len() {
        0 => Place::Organizer,
        1 => {
            let (organizer, number) = found.remove(0);
            Place::Worker { number, organizer }
        }
        _ => Place::Outside,
    }
}

/// The key of a repository: the Organizer's clone's directory name and the first 8 hex digits of the sha256 of its real path. The name alone would mix two repositories of one name in different places.
pub fn repo_key(organizer_root: &Path) -> String {
    let name = organizer_root
        .file_name()
        .map_or_else(|| "repo".to_string(), |name| name.to_string_lossy().to_string());
    let hash = sha256::hex(organizer_root.to_string_lossy().as_bytes());
    format!("{}-{}", file_safe(&name), &hash[..8])
}

/// The form of a git remote URL to compare: the host and the path, so that the same repository written in another way (SSH or HTTPS) reads as one.
///
/// Read forms: `<scheme>://[<user>@]<host>[:<port>]/<path>` and the scp form `[<user>@]<host>:<path>`. The host is compared in lower case; the path without leading and trailing `/` and without a trailing `.git`, in the case it is written. The scheme, the user, and the port are not compared. A form that cannot be read (no host, no path, a relative path) is returned as written.
///
/// `url` as a form to compare. `host/path` for a readable remote URL, `url` itself otherwise. It never starts with `/`, so it does not collide with a path that names a directory.
pub fn comparable(url: &str) -> String {
    split(url).map_or_else(
        || url.to_string(),
        |(host, path)| format!("{}/{}", host.to_lowercase(), path),
    )
}

/// The host of `url` in lower case, None when `url` is not a form this reads (a path, a `file://` URL, no host).
pub fn host(url: &str) -> Option<String> {
    split(url).map(|(host, _)| host.to_lowercase())
}

/// The host and the path of `url`, None when it is not a form this reads.
fn split(url: &str) -> Option<(&str, &str)> {
    let (authority, path) = if let Some((scheme, rest)) = url.split_once("://") {
        if scheme.is_empty() || scheme == "file" {
            return None;
        }
        rest.split_once('/')?
    } else {
        // The scp form: the colon comes before any slash (otherwise it is a path).
        let colon = url.find(':')?;
        if url.find('/').is_some_and(|slash| slash < colon) {
            return None;
        }
        (&url[..colon], &url[colon + 1..])
    };
    let host = authority.rsplit_once('@').map_or(authority, |(_, host)| host);
    let host = match host.strip_prefix('[') {
        Some(_) => host,
        None => host.split(':').next().unwrap_or(host),
    };
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path).trim_end_matches('/');
    (!host.is_empty() && !path.is_empty()).then_some((host, path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_directory_is_inside_a_clone_when_it_is_the_clone_or_below_it_by_path_components() {
        // (cwd, clone, inside). Failing examples (false) pair with the passing ones.
        let rows: &[(&str, &str, bool)] = &[
            ("/w/app", "/w/app", true),
            ("/w/app/crates/x", "/w/app", true),
            ("/w/app/", "/w/app", true),
            ("/w/app", "/w/app/", true),
            ("/w/app/x", "/w/app/", true),
            ("/w//app/x", "/w/app", true),
            ("/w/./app", "/w/app", true),
            ("/w/app2", "/w/app", false),
            ("/w/app2/x", "/w/app", false),
            ("/w", "/w/app", false),
            ("/other/app", "/w/app", false),
            ("app/x", "app", true),
            ("app2", "app", false),
            // The empty clone path: every path is under it, as `Path::starts_with` answers (no caller passes one).
            ("/w/app", "", true),
            ("app/x", "", true),
        ];
        for (cwd, clone, want) in rows {
            assert_eq!(inside(Path::new(cwd), Path::new(clone)), *want, "{cwd} in {clone}");
        }
    }

    #[test]
    fn the_worker_clone_sits_next_to_the_root_under_one_rule() {
        type Row = (&'static str, u32, &'static str);
        let rows: &[Row] = &[
            // Passing examples: the sibling `<name><number>`, whatever the number.
            ("/home/me/Code/repo", 2, "/home/me/Code/repo2"),
            ("/home/me/Code/repo", 12, "/home/me/Code/repo12"),
            // A root whose name ends in a digit still gets the number appended.
            ("/home/me/Code/repo1", 2, "/home/me/Code/repo12"),
            // A root with no name: the parent is the root itself, as `start` and `restart` have always counted it.
            ("/", 2, "/2"),
        ];
        for (root, number, want) in rows {
            let root = Path::new(root);
            assert_eq!(clone_dir(root, *number), PathBuf::from(want), "{root:?} {number}");
            // The form for a caller that holds the parent and the name gives the same path.
            assert_eq!(
                clone_path(clones_parent(root), &repo_name(root), *number),
                PathBuf::from(want),
                "{root:?} {number}"
            );
        }
        // The name alone is the last part of the same path.
        assert_eq!(clone_dir_name(Path::new("/home/me/Code/repo"), 12), "repo12");
        assert_eq!(clone_dir_name(Path::new("/home/me/Code/repo1"), 2), "repo12");
        assert_eq!(clone_dir_name(Path::new("/"), 2), "2");
        assert_eq!(repo_name(Path::new("/home/me/Code/repo")), "repo");
        assert_eq!(repo_name(Path::new("/")), "");
    }

    #[test]
    fn the_resolved_form_follows_a_symbolic_link_and_the_written_form_does_not() {
        let base = crate::tempdir::TempDir::new("worker-clone-resolved-").unwrap();
        let real = base.path.join("real");
        std::fs::create_dir_all(&real).unwrap();
        let parent = std::fs::canonicalize(&base.path).unwrap();
        let root = parent.join("repo");
        std::fs::create_dir_all(&root).unwrap();
        // Failing example: Worker 2 is a symbolic link to another directory. The written form keeps the link; the resolved form is the real directory a process would report.
        std::os::unix::fs::symlink(&real, parent.join("repo2")).unwrap();
        assert_eq!(clone_dir(&root, 2), parent.join("repo2"));
        assert_eq!(clone_resolved(&root, 2), std::fs::canonicalize(&real).unwrap());
        // Passing example: Worker 3 does not exist; both forms are the same path.
        assert_eq!(clone_dir(&root, 3), parent.join("repo3"));
        assert_eq!(clone_resolved(&root, 3), parent.join("repo3"));
    }

    #[test]
    fn a_directory_is_a_clone_by_the_same_rule_read_backwards() {
        let parent = Path::new("/home/me/Code");
        let rows: &[(&str, Option<(u32, &str)>)] = &[
            ("/home/me/Code/repo2", Some((2, "/home/me/Code/repo2"))),
            ("/home/me/Code/repo9/src/deep", Some((9, "/home/me/Code/repo9"))),
            ("/home/me/Code/repo12", Some((12, "/home/me/Code/repo12"))),
            // The Organizer's clone has no number.
            ("/home/me/Code/repo", None),
            ("/home/me/Code/repo/src", None),
            // Another repository whose name starts the same, and a name that is not a plain number.
            ("/home/me/Code/repo-extra", None),
            ("/home/me/Code/repo2b", None),
            ("/home/me/Code/repo02", None),
            ("/home/me/Code/other2", None),
            // Outside the parent.
            ("/elsewhere/repo2", None),
        ];
        for (dir, want) in rows {
            let got = clone_number(Path::new(dir), parent, "repo");
            let want = want.map(|(number, clone)| (number, PathBuf::from(clone)));
            assert_eq!(got, want, "{dir}");
            // What the rule writes is read back as the same number.
            if let Some((number, clone)) = got {
                assert_eq!(clone_path(parent, "repo", number), clone, "{dir}");
            }
        }
    }

    #[test]
    fn a_name_reads_as_a_worker_only_of_a_clone_that_is_not_a_worker_itself() {
        // The clones on one machine and what each accepts (`max_workers = 8`).
        let kin = |name: &str| {
            ["agents-harness", "agents-harness5", "agents-harness52", "repo", "repo1"]
                .contains(&name)
                .then(|| Allowed {
                    max: 8,
                    listed: vec![12],
                })
        };
        let rows: &[(&str, &[(&str, u32)])] = &[
            // Passing examples: a plain sibling, and a Worker whose number is also the start of another name.
            ("agents-harness2", &[("agents-harness", 2)]),
            ("agents-harness5", &[("agents-harness", 5)]),
            // The last number of 8 Workers numbered from 2 is 9; 10 is over.
            ("agents-harness9", &[("agents-harness", 9)]),
            ("agents-harness10", &[]),
            // Failing examples: `agents-harness` has no reading, so it is the Organizer; 52 is over the maximum, and `agents-harness5` is a Worker, so it cannot be an Organizer.
            ("agents-harness", &[]),
            ("agents-harness52", &[]),
            ("agents-harness55", &[]),
            // A number a layout lists is accepted over the maximum.
            ("repo12", &[("repo", 12)]),
            // Not a plain number: a leading zero, a zero, no digits, no name before the digits.
            ("repo02", &[]),
            ("repo0", &[]),
            ("repo-extra", &[]),
            ("12", &[]),
            ("other2", &[]),
        ];
        for (name, want) in rows {
            let want: Vec<(String, u32)> = want.iter().map(|(x, d)| (x.to_string(), *d)).collect();
            assert_eq!(readings(name, &kin), want, "{name}");
        }
        // Two readings: `repo` accepts only the listed 12 (not 1), so `repo1` is not its Worker and is an Organizer itself, and both take `repo12`. The caller refuses such a clone.
        let two = |name: &str| match name {
            "repo" => Some(Allowed {
                max: 0,
                listed: vec![12],
            }),
            "repo1" => Some(Allowed {
                max: 8,
                listed: Vec::new(),
            }),
            _ => None,
        };
        assert_eq!(
            readings("repo12", &two),
            vec![("repo".to_string(), 12), ("repo1".to_string(), 2)]
        );
    }

    #[test]
    fn a_clone_is_a_worker_the_organizer_or_neither_by_its_siblings() {
        type Row<'a> = (&'a str, Vec<(&'a str, Allowed)>, Place);
        let max = |max: u32| Allowed {
            max,
            listed: Vec::new(),
        };
        // (the clone's name, the sibling clones of the same repository and what each accepts, the place).
        let rows: Vec<Row> = vec![
            // Passing: the sibling `<name><number>` is a Worker, the name itself is the Organizer.
            (
                "repo4",
                vec![("repo", max(8)), ("repo2", max(8))],
                Place::Worker {
                    number: 4,
                    organizer: "repo".into(),
                },
            ),
            ("repo", vec![("repo2", max(8))], Place::Organizer),
            // Passing: 8 Workers numbered from 2 end at 9 (`workers add` adds 9 to clones 2 to 8). Failing: 10 is over.
            (
                "repo9",
                vec![("repo", max(8)), ("repo8", max(8))],
                Place::Worker {
                    number: 9,
                    organizer: "repo".into(),
                },
            ),
            ("repo10", vec![("repo", max(8)), ("repo8", max(8))], Place::Organizer),
            // The old layout's number is accepted over the maximum.
            (
                "repo12",
                vec![(
                    "repo",
                    Allowed {
                        max: 4,
                        listed: vec![12],
                    },
                )],
                Place::Worker {
                    number: 12,
                    organizer: "repo".into(),
                },
            ),
            // The machine's own row: `agents-harness5` is Worker 5 of `agents-harness`.
            (
                "agents-harness5",
                vec![("agents-harness", max(8)), ("agents-harness52", max(8))],
                Place::Worker {
                    number: 5,
                    organizer: "agents-harness".into(),
                },
            ),
            // Failing: `agents-harness52` is not Worker 52 (over the maximum) and not Worker 2 of a Worker, so it is an Organizer.
            (
                "agents-harness52",
                vec![("agents-harness", max(8)), ("agents-harness5", max(8))],
                Place::Organizer,
            ),
            // Failing: a name that ends in a number but has no sibling clone of that name (another repository, or none).
            ("repo4", vec![], Place::Organizer),
            // Failing: the Organizer's name ends in a digit that is no Worker's.
            ("repo1", vec![("repo12", max(8))], Place::Organizer),
            // Two readings: neither is chosen.
            (
                "repo12",
                vec![
                    (
                        "repo",
                        Allowed {
                            max: 0,
                            listed: vec![12],
                        },
                    ),
                    ("repo1", max(8)),
                ],
                Place::Outside,
            ),
        ];
        for (name, siblings, want) in rows {
            let kin = |other: &str| {
                siblings
                    .iter()
                    .find(|(sibling, _)| *sibling == other)
                    .map(|(_, allowed)| allowed.clone())
            };
            assert_eq!(classify(name, &kin), want, "{name}");
        }
    }

    #[test]
    fn the_key_of_a_repository_tells_two_places_of_one_name_apart() {
        let a = repo_key(&PathBuf::from("/home/me/a/repo"));
        let b = repo_key(&PathBuf::from("/home/me/b/repo"));
        assert!(a.starts_with("repo-") && b.starts_with("repo-"));
        assert_ne!(a, b);
        assert_eq!(a, repo_key(&PathBuf::from("/home/me/a/repo")));
        assert_eq!(a.len(), "repo-".len() + 8);
    }

    #[test]
    fn one_repository_written_in_another_way_reads_as_one() {
        let one = comparable("https://github.com/me/app.git");
        assert_eq!(one, "github.com/me/app");
        for same in [
            "git@github.com:me/app.git",
            "git@github.com:me/app",
            "github.com:me/app.git",
            "ssh://git@github.com/me/app.git",
            "ssh://git@github.com:22/me/app.git",
            "https://github.com/me/app",
            "https://github.com/me/app/",
            "https://github.com/me/app.git/",
            "https://GitHub.com/me/app.git",
            "https://user:token@github.com/me/app.git",
            "http://github.com:8080/me/app.git",
            "git://github.com/me/app.git",
            "git@github.com:/me/app.git",
        ] {
            assert_eq!(comparable(same), one, "{same}");
        }
    }

    #[test]
    fn another_repository_reads_as_another() {
        let one = comparable("https://github.com/me/app.git");
        for other in [
            "git@github.com:Other/app.git",
            "git@github.com:me/app2.git",
            "git@github.com:me/ap.git",
            "git@gitlab.com:me/app.git",
            "git@github.com:ME/app.git",
            "git@github.com:me/App.git",
            "git@github.com:me/app.github.git",
            "git@github.com:me/sub/app.git",
        ] {
            assert_ne!(comparable(other), one, "{other}");
        }
    }

    #[test]
    fn a_form_that_cannot_be_read_stays_as_written() {
        for text in [
            "/home/me/app",
            "file:///home/me/app",
            "../app",
            "./a:b",
            "relative/app",
            "ssh://github.com",
            "ssh://github.com/",
            "git@github.com:",
            "://x/y",
            "app",
        ] {
            assert_eq!(comparable(text), text, "{text}");
        }
    }

    #[test]
    fn a_readable_form_never_starts_with_a_slash() {
        assert!(!comparable("git@github.com:a/b.git").starts_with('/'));
    }
}
