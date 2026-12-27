//! The decision table of the copy: a regular file against a symlink, an ignored destination against one that is not, a missing source, an empty list, and what is written.
use super::*;
use crate::tempdir::TempDir;
use std::process::Command;

/// A marker that stands for a secret value. It must never appear in anything printed or returned.
const MARK: &str = "SECRET-MARK-4f2a9c";

fn git(dir: &Path, args: &[&str]) {
    let done = Command::new("git").arg("-C").arg(dir).args(args).output().unwrap();
    assert!(
        done.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&done.stderr)
    );
}

/// An Organizer directory and a Worker clone (a git repository whose `.gitignore` is `ignore`).
fn pair(label: &str, ignore: &str) -> (TempDir, PathBuf, PathBuf) {
    let base = TempDir::new(&format!("worker-files-{label}-")).unwrap();
    let org = base.path.join("repo");
    let clone = base.path.join("repo2");
    fs::create_dir_all(&org).unwrap();
    fs::create_dir_all(&clone).unwrap();
    git(&clone, &["init", "-q", "."]);
    fs::write(clone.join(".gitignore"), ignore).unwrap();
    (base, org, clone)
}

fn names(items: &[&str]) -> Vec<String> {
    items.iter().map(ToString::to_string).collect()
}

fn outcomes(entries: &[Entry]) -> Vec<Outcome> {
    entries.iter().map(|entry| entry.outcome.clone()).collect()
}

#[test]
fn a_regular_file_is_copied_and_a_symlink_is_not() {
    let (_base, org, clone) = pair("link", ".env\n");
    fs::write(org.join(".env"), format!("KEY={MARK}\n")).unwrap();
    fs::write(org.join("real"), format!("KEY={MARK}\n")).unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(org.join("real"), org.join(".env.link")).unwrap();
        std::os::unix::fs::symlink(&org, org.join("cfg")).unwrap();
    }
    fs::write(clone.join(".gitignore"), ".env\n.env.link\ncfg/\n").unwrap();
    // Failing examples (not copied): a symlink, and a file under a symlinked directory. Passing example (copied): a regular file.
    let got = sync(&org, &clone, &names(&[".env", ".env.link", "cfg/.env"]), true);
    assert_eq!(
        outcomes(&got),
        vec![
            Outcome::Copy,
            Outcome::Skip(Why::SourceLink),
            Outcome::Skip(Why::SourceLink)
        ]
    );
    assert_eq!(fs::read_to_string(clone.join(".env")).unwrap(), format!("KEY={MARK}\n"));
    assert!(!clone.join(".env.link").exists() && !clone.join("cfg").exists());
}

#[test]
fn an_ignored_destination_is_written_and_one_that_is_not_ignored_is_not() {
    let (_base, org, clone) = pair("ignore", "other\n");
    fs::write(org.join(".env"), "A=1\n").unwrap();
    fs::write(org.join("tracked.txt"), "A=1\n").unwrap();
    // Failing examples: a destination that is not ignored is not written, and neither is a tracked file.
    git(&clone, &["add", "-f", ".gitignore"]);
    fs::write(clone.join("tracked.txt"), "old\n").unwrap();
    git(&clone, &["add", "tracked.txt"]);
    let got = sync(&org, &clone, &names(&[".env", "tracked.txt"]), true);
    assert_eq!(
        outcomes(&got),
        vec![Outcome::Skip(Why::NotIgnored), Outcome::Skip(Why::NotIgnored)]
    );
    assert!(!clone.join(".env").exists());
    assert_eq!(fs::read_to_string(clone.join("tracked.txt")).unwrap(), "old\n");
    // Passing example: written once it is ignored.
    fs::write(clone.join(".gitignore"), "other\n.env\n").unwrap();
    let got = sync(&org, &clone, &names(&[".env"]), true);
    assert_eq!(outcomes(&got), vec![Outcome::Copy]);
    assert_eq!(fs::read_to_string(clone.join(".env")).unwrap(), "A=1\n");
}

#[test]
fn nothing_happens_without_a_source_or_with_an_empty_list() {
    let (_base, org, clone) = pair("none", ".env\n");
    // Passing examples (nothing happens): there is no source; the list is empty.
    assert_eq!(
        outcomes(&sync(&org, &clone, &names(&[".env"]), true)),
        vec![Outcome::NoSource]
    );
    assert!(sync(&org, &clone, &[], true).is_empty());
    assert!(!clone.join(".env").exists());
    assert!(
        line(&clone, &decide(&org, &clone, ".env"), true).is_none(),
        "printed a message although there is no source to copy from"
    );
}

#[test]
fn a_name_that_leaves_the_clone_is_not_used() {
    let (_base, org, clone) = pair("name", ".env\n");
    fs::write(org.join(".env"), "A=1\n").unwrap();
    let outside = org.parent().unwrap().join("outside.txt");
    fs::write(&outside, "A=1\n").unwrap();
    let bad = ["", "/etc/passwd", "../outside.txt", "a/../.env", "./.env", "."];
    let got = sync(&org, &clone, &names(&bad), true);
    assert!(
        outcomes(&got).iter().all(|o| *o == Outcome::Skip(Why::BadName)),
        "{got:?}"
    );
    assert!(!clone.join("outside.txt").exists());
    assert_eq!(fs::read_to_string(&outside).unwrap(), "A=1\n");
}

#[test]
fn a_symlink_at_the_destination_is_never_written_through() {
    let (_base, org, clone) = pair("dest", ".env\nsub/\n");
    fs::write(org.join(".env"), format!("A={MARK}\n")).unwrap();
    fs::create_dir_all(org.join("sub")).unwrap();
    fs::write(org.join("sub/.env"), format!("A={MARK}\n")).unwrap();
    let elsewhere = clone.parent().unwrap().join("elsewhere");
    fs::create_dir_all(&elsewhere).unwrap();
    fs::write(elsewhere.join("target"), "old\n").unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(elsewhere.join("target"), clone.join(".env")).unwrap();
        std::os::unix::fs::symlink(&elsewhere, clone.join("sub")).unwrap();
    }
    let got = sync(&org, &clone, &names(&[".env", "sub/.env"]), true);
    assert_eq!(
        outcomes(&got),
        vec![Outcome::Skip(Why::DestBlocked), Outcome::Skip(Why::DestBlocked)]
    );
    assert_eq!(fs::read_to_string(elsewhere.join("target")).unwrap(), "old\n");
    assert!(!elsewhere.join(".env").exists());
}

#[test]
fn a_different_destination_is_overwritten_and_the_same_one_is_not_touched() {
    let (_base, org, clone) = pair("over", ".env\n");
    fs::write(org.join(".env"), "A=1\nB=2\n").unwrap();
    fs::write(clone.join(".env"), "A=1\n").unwrap();
    let want = |outcome: Outcome| assert_eq!(outcomes(&sync(&org, &clone, &names(&[".env"]), false)), vec![outcome]);
    // --check (writing is false) only reports the plan and writes nothing.
    want(Outcome::Overwrite);
    assert_eq!(fs::read_to_string(clone.join(".env")).unwrap(), "A=1\n");
    // A real run overwrites; the next one finds it the same.
    assert_eq!(
        outcomes(&sync(&org, &clone, &names(&[".env"]), true)),
        vec![Outcome::Overwrite]
    );
    assert_eq!(fs::read_to_string(clone.join(".env")).unwrap(), "A=1\nB=2\n");
    want(Outcome::Same);
    assert_eq!(
        outcomes(&sync(&org, &clone, &names(&[".env"]), true)),
        vec![Outcome::Same]
    );
}

#[cfg(unix)]
#[test]
fn the_mode_follows_the_source_and_a_new_line_reaches_the_clone() {
    use std::os::unix::fs::PermissionsExt;
    let (_base, org, clone) = pair("mode", ".env\n");
    fs::write(org.join(".env"), "A=1\n").unwrap();
    fs::set_permissions(org.join(".env"), fs::Permissions::from_mode(0o600)).unwrap();
    // A destination at 0644 with the same contents is still overwritten so that the mode matches.
    fs::write(clone.join(".env"), "A=1\n").unwrap();
    fs::set_permissions(clone.join(".env"), fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(
        outcomes(&sync(&org, &clone, &names(&[".env"]), true)),
        vec![Outcome::Overwrite]
    );
    assert_eq!(
        fs::metadata(clone.join(".env")).unwrap().permissions().mode() & 0o777,
        0o600
    );
    // A line added later arrives with the next run.
    fs::write(org.join(".env"), "A=1\nNEW=3\n").unwrap();
    assert_eq!(
        outcomes(&sync(&org, &clone, &names(&[".env"]), true)),
        vec![Outcome::Overwrite]
    );
    assert_eq!(fs::read_to_string(clone.join(".env")).unwrap(), "A=1\nNEW=3\n");
    // No working file is left behind.
    let left: Vec<String> = fs::read_dir(&clone)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().to_string())
        .filter(|name| name.contains(".tmp"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn a_clone_not_prepared_yet_is_pending_and_the_words_carry_no_contents() {
    let (_base, org, clone) = pair("pending", ".env\n");
    fs::write(org.join(".env"), format!("A={MARK}\n")).unwrap();
    let missing = clone.parent().unwrap().join("repo9");
    let entry = decide(&org, &missing, ".env");
    assert_eq!(entry.outcome, Outcome::Pending);
    // No result message shows the contents (the marker).
    let mut text = String::new();
    for writing in [true, false] {
        for outcome in [
            Outcome::Pending,
            Outcome::Copy,
            Outcome::Overwrite,
            Outcome::Same,
            Outcome::Skip(Why::NotIgnored),
            Outcome::Skip(Why::Io("permission denied".to_string())),
        ] {
            let entry = Entry {
                name: ".env".to_string(),
                outcome,
            };
            text.push_str(&line(&clone, &entry, writing).unwrap());
        }
    }
    assert!(!text.contains(MARK) && !text.is_empty());
}

#[test]
fn the_default_list_is_dot_env() {
    let values = config::section::values("launch", &defaults::defaults("launch"));
    assert_eq!(config::typed::strings(&values, KEY), vec![".env".to_string()]);
}
