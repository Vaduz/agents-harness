//! Checks which harness files count as changed, what is copied into a new clone, and that a later pull in that clone does not stop.
use super::*;
use crate::tempdir::TempDir;
use std::process::Command;

fn git(dir: &Path, args: &[&str]) -> String {
    let done = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.email=a@b", "-c", "user.name=x"])
        .args(args)
        .output()
        .expect("git");
    assert!(
        done.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&done.stderr)
    );
    String::from_utf8_lossy(&done.stdout).into_owned()
}

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// A repository with one commit that holds `kept.txt`, and the harness's lists: the delivered list names a role prompt, a symlink and a file already committed; the record names a seed.
fn organizer(dir: &Path) -> PathBuf {
    let root = dir.join("org");
    fs::create_dir_all(&root).unwrap();
    git(&root, &["init", "-q"]);
    write(&root, "kept.txt", "old");
    git(&root, &["add", "kept.txt"]);
    git(&root, &["commit", "-q", "-m", "one"]);
    write(
        &root,
        ".agents/harness/harness-pin.toml",
        "delivered = [\".agents/harness/prompts/worker.md\", \".claude/skills\", \"kept.txt\", \"missing.md\"]\n",
    );
    write(
        &root,
        ".config/agent-harness-template.toml",
        "[files]\n\"AGENTS.md\" = \"x\"\n\".gitignore\" = \"x\"\n\"log/.gitkeep\" = \"x\"\n",
    );
    // The seed `.gitignore` keeps `log/.gitkeep` in view with a `!` line, which wins over `.git/info/exclude`.
    write(&root, ".gitignore", "log/*\n!log/.gitkeep\n");
    write(&root, "log/.gitkeep", "");
    write(&root, ".agents/harness/prompts/worker.md", "role");
    write(&root, "AGENTS.md", "seed");
    write(&root, "mine.txt", "the user's own file, not the harness's");
    fs::create_dir_all(root.join(".agents/skills")).unwrap();
    fs::create_dir_all(root.join(".claude")).unwrap();
    std::os::unix::fs::symlink("../.agents/skills", root.join(".claude/skills")).unwrap();
    root
}

#[test]
fn the_harness_files_that_differ_from_head_are_found_and_the_users_own_are_not() {
    let dir = TempDir::new("start-uncommitted-").unwrap();
    let root = organizer(&dir.path);
    // Untracked: the role prompt, the symlink, the seed, the pin file and the record are changed and not in HEAD. `mine.txt` is not the harness's, `missing.md` does not exist, `kept.txt` is clean.
    let (all, new) = changed(&root);
    for want in [
        ".agents/harness/prompts/worker.md",
        ".claude/skills",
        "AGENTS.md",
        ".agents/harness/harness-pin.toml",
        ".config/agent-harness-template.toml",
    ] {
        assert!(
            all.contains(&want.to_string()) && new.contains(&want.to_string()),
            "{want}: {all:?}"
        );
    }
    for not in ["mine.txt", "missing.md", "kept.txt"] {
        assert!(!all.contains(&not.to_string()), "{not}: {all:?}");
    }
    // Staged counts the same as untracked. A tracked file that is modified is in `all` but not in `new`.
    git(&root, &["add", "-f", "--", "AGENTS.md"]);
    write(&root, "kept.txt", "changed");
    let (all, new) = changed(&root);
    assert!(new.contains(&"AGENTS.md".to_string()));
    assert!(
        all.contains(&"kept.txt".to_string()) && !new.contains(&"kept.txt".to_string()),
        "{all:?} {new:?}"
    );
    // Once everything is committed there is nothing to warn about.
    let committed: Vec<String> = all.iter().chain(new.iter()).cloned().collect();
    git(
        &root,
        &["add", "-f", "--"]
            .iter()
            .copied()
            .chain(committed.iter().map(String::as_str))
            .collect::<Vec<_>>(),
    );
    git(&root, &["commit", "-q", "-m", "all"]);
    assert_eq!(changed(&root), (Vec::new(), Vec::new()));
    // Outside a git work tree it says nothing.
    assert_eq!(changed(&dir.path.join("nowhere")), (Vec::new(), Vec::new()));
}

#[test]
fn files_are_copied_with_links_kept_excluded_from_git_and_replaced_by_a_later_pull() {
    let dir = TempDir::new("start-uncommitted-give-").unwrap();
    let root = organizer(&dir.path);
    git(
        &root,
        &["init", "-q", "--bare", dir.path.join("origin.git").to_str().unwrap()],
    );
    let origin = dir.path.join("origin.git");
    git(&root, &["remote", "add", "origin", origin.to_str().unwrap()]);
    git(&root, &["push", "-q", "origin", "HEAD:refs/heads/main"]);
    git(&origin, &["symbolic-ref", "HEAD", "refs/heads/main"]);
    let worker = dir.path.join("worker");
    git(
        &dir.path,
        &["clone", "-q", origin.to_str().unwrap(), worker.to_str().unwrap()],
    );
    let (_, new) = changed(&root);
    let copied = give(&root, &worker, &new).unwrap();
    assert_eq!(
        fs::read_to_string(worker.join(".agents/harness/prompts/worker.md")).unwrap(),
        "role"
    );
    assert_eq!(fs::read_to_string(worker.join("AGENTS.md")).unwrap(), "seed");
    assert_eq!(
        fs::read_link(worker.join(".claude/skills")).unwrap(),
        PathBuf::from("../.agents/skills")
    );
    // The clone's git does not offer them for a commit. The copy that its own `.gitignore` would show (`log/.gitkeep`) is taken back, because it would stop the pull.
    assert_eq!(git(&worker, &["status", "--porcelain"]), "");
    assert!(!worker.join("log/.gitkeep").exists());
    assert!(worker.join(".gitignore").is_file());
    assert_eq!(copied, new.len() - 1);
    // The Organizer commits and pushes them, with a different content for the seed; the pull in the clone does not stop, and the clone then tracks the Organizer's content.
    write(&root, "AGENTS.md", "seed changed later");
    git(
        &root,
        &["add", "-f", "--"]
            .iter()
            .copied()
            .chain(new.iter().map(String::as_str))
            .collect::<Vec<_>>(),
    );
    git(&root, &["commit", "-q", "-m", "harness"]);
    git(&root, &["push", "-q", "origin", "HEAD:refs/heads/main"]);
    git(&worker, &["pull", "-q", "--ff-only"]);
    assert_eq!(
        fs::read_to_string(worker.join("AGENTS.md")).unwrap(),
        "seed changed later"
    );
    assert!(git(&worker, &["ls-files", "AGENTS.md"]).contains("AGENTS.md"));
    assert!(git(&worker, &["ls-files", "log/.gitkeep"]).contains("log/.gitkeep"));
    // A path that exists in the clone is left as it is, and nothing new is written to the exclude file.
    let exclude = fs::read_to_string(worker.join(".git/info/exclude")).unwrap();
    assert_eq!(give(&root, &worker, &new).unwrap(), 0);
    assert_eq!(fs::read_to_string(worker.join(".git/info/exclude")).unwrap(), exclude);
}

#[test]
fn an_exclude_line_ignores_exactly_one_path_and_the_warning_names_what_was_given() {
    // (path, line) — failing examples are the characters a pattern would read as a wildcard, a comment or a negation.
    for (path, line) in [
        (".claude/skills", "/.claude/skills"),
        ("a[1].md", "/a\\[1\\].md"),
        ("#x", "/\\#x"),
        ("a*b", "/a\\*b"),
    ] {
        assert_eq!(exclude_line(path), line, "{path}");
    }
    let changed: Vec<String> = ["a", "b", "c", "d"].iter().map(ToString::to_string).collect();
    let none = warning(&changed, &[]);
    assert!(none.contains("4 件") || none.contains('4'), "{none}");
    assert!(none.contains("a、b、c、…") && !none.contains("exclude"), "{none}");
    let clone = PathBuf::from("/x/repo2");
    let given = warning(&changed[..2], &[clone.as_path()]);
    assert!(
        given.contains("/x/repo2") && given.contains(".git/info/exclude") && !given.contains('…'),
        "{given}"
    );
}
