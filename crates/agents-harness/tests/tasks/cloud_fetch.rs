//! What a cloud Worker is told to fetch: the default branch by name, and not the other branches, whose history lies below the boundary of a shallow clone
//! (→ docs/decisions/tasks.md#クラウドの-worker-は既定のブランチだけを-fetch-する).

use std::path::{Path, PathBuf};

use crate::cases::cloud_worker::Cloud;
use crate::common::{git, git_unchecked};
use crate::organizer_clone::commit;

const DEFAULT: &str = "trunk";

/// The words of the fetch command in the text of an assignment in `language`, of a repository whose default branch is `trunk`.
fn told_fetch(language: &str) -> Option<Vec<String>> {
    let settings = format!("[launch]\nmax_cloud_workers = 1\n\n[language]\nmessage = \"{language}\"\n");
    let cloud = Cloud::with(&format!("cloud-fetch-{language}"), &settings)?;
    let site = cloud.pr.site2.with_file_name("site");
    git(&site, &["push", "-q", "origin", "main:trunk"]);
    git(&site, &["fetch", "-q", "origin", DEFAULT]);
    git(&site, &["remote", "set-head", "origin", DEFAULT]);
    cloud.organizer("workers add --cloud", 0);
    let text = cloud.organizer("tasks assign 712 --worker cloud-1 --check", 0);
    assert!(text.contains("origin/trunk") && !text.contains("origin main"), "{text}");
    // The text is in the language asked for, so the two languages are two texts.
    let phrase = if language == "ja" {
        "終了コード 0 を待ちます"
    } else {
        "wait for exit code 0"
    };
    assert!(text.contains(phrase), "{text}");
    let at = text.find("git fetch origin ").unwrap_or_else(|| panic!("{text}"));
    // The command ends where the sentence goes on: at a space.
    Some(text[at..].split(' ').take(4).map(str::to_string).collect())
}

fn head(dir: &Path, name: &str) -> String {
    String::from_utf8(git(dir, &["rev-parse", name]).stdout)
        .unwrap()
        .trim()
        .to_string()
}

/// A commit of one new file, pushed to `branch` of origin. Returns it.
fn advance(dir: &Path, branch: &str, file: &str) -> String {
    git(dir, &["switch", "-q", branch]);
    std::fs::write(dir.join(file), "x\n").unwrap();
    commit(dir, file);
    git(dir, &["push", "-q", "origin", branch]);
    head(dir, "HEAD")
}

/// A shallow clone as a cloud session has one: every branch is in its refspec, and it holds the tips only. (A local path would ignore `--depth`, so the address is `file://`.)
fn shallow(at: &Path, url: &str, name: &str) -> PathBuf {
    git(at, &["clone", "-q", "--depth", "1", "--no-single-branch", url, name]);
    at.join(name)
}

/// The command in the text, run in a shallow clone that is behind, brings the default branch to its tip and no other branch; the branch of the task is made, pushed, brought up to date and fetched again by the documented commands.
/// Failing example: the command without a branch name also moves `origin/other`.
#[test]
fn the_fetch_of_the_assignment_brings_the_default_branch_only() {
    let (Some(en), Some(ja)) = (told_fetch("en"), told_fetch("ja")) else {
        return;
    };
    assert_eq!(en, ["git", "fetch", "origin", DEFAULT]);
    assert_eq!(ja, en);

    let Some(cloud) = Cloud::with("cloud-fetch-shallow", "[launch]\nmax_cloud_workers = 1\n") else {
        return;
    };
    let root = cloud.pr.world.scratch.path.clone();
    let site = cloud.pr.site2.with_file_name("site");
    git(&site, &["push", "-q", "origin", "main:trunk", "main:other"]);
    git(&site, &["fetch", "-q", "origin"]);
    git(&site, &["switch", "-q", "-c", "trunk", "origin/trunk"]);
    git(&site, &["switch", "-q", "-c", "other", "origin/other"]);
    let url = format!("file://{}", cloud.pr.bare.display());
    let session = shallow(&root, &url, "shallow");
    let other = head(&session, "origin/other");
    let tip = advance(&site, "trunk", "t1.txt");
    let moved = advance(&site, "other", "o1.txt");

    let args: Vec<&str> = en[1..].iter().map(String::as_str).collect();
    git(&session, &args);
    assert_eq!(head(&session, "origin/trunk"), tip);
    assert_eq!(head(&session, "origin/other"), other);
    assert!(!git_unchecked(&session, &["cat-file", "-e", &moved]).status.success());

    // The branch of the task, from the tip, pushed, then brought up to date with the default branch.
    git(&session, &["switch", "-q", "-c", "issue-712", "origin/trunk"]);
    std::fs::write(session.join("work.txt"), "x\n").unwrap();
    commit(&session, "work");
    git(&session, &["push", "-q", "-u", "origin", "issue-712"]);
    let work = head(&session, "HEAD");
    let later = advance(&site, "trunk", "t2.txt");
    git(&session, &["fetch", "-q", "origin", DEFAULT]);
    git(
        &session,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "merge",
            "-q",
            "--no-edit",
            "origin/trunk",
        ],
    );
    git(&session, &["merge-base", "--is-ancestor", &later, "HEAD"]);
    assert_eq!(head(&session, "origin/other"), other);

    // A machine that was replaced: a new clone without the branch of the task gets it by name.
    let replaced = shallow(&root, &url, "replaced");
    git(&replaced, &["fetch", "-q", "origin", "issue-712"]);
    git(&replaced, &["switch", "-q", "-c", "issue-712", "FETCH_HEAD"]);
    assert_eq!(head(&replaced, "HEAD"), work);
}
