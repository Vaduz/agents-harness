//! Running a subcommand of the built binary in a clone, and checking its exit code.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

use super::{HARNESS_MARKER, Scratch, bare_path, git, repo_root, run_isolated, text, write};

/// Runs `harness <subcommand> <args>` in the clone `root` (isolated: `run_isolated`).
pub fn run_subcommand(root: &Path, subcommand: &str, args: &[&str]) -> Output {
    let mut full = vec![subcommand];
    full.extend_from_slice(args);
    run_isolated(root, &full, &[])
}

/// Checks the exit code and returns the standard output and the standard error output.
pub fn expect_exit_with_stderr(done: &Output, code: i32) -> (String, String) {
    let (out, err) = (text(&done.stdout), text(&done.stderr));
    assert_eq!(
        done.status.code(),
        Some(code),
        "the exit code is not {code}\n--- stdout\n{out}\n--- stderr\n{err}"
    );
    (out, err)
}

/// Checks the exit code and returns the standard output.
pub fn expect_exit(done: &Output, code: i32) -> String {
    expect_exit_with_stderr(done, code).0
}

/// Runs `harness <args>` in the real clone of this repository, with a HOME inside `scratch` and a PATH that holds only git.
pub fn run_in_real_repo(scratch: &Scratch, args: &[&str]) -> Output {
    let env = vec![
        ("HOME", scratch.path.display().to_string()),
        ("PATH", bare_path(&scratch.path)),
    ];
    run_isolated(&repo_root(), args, &env)
}

/// An empty git clone (`<scratch>/other`) that is not a harness repository: it has no crate manifest.
pub fn non_harness_clone(scratch: &Scratch) -> PathBuf {
    let other = scratch.path.join("other");
    fs::create_dir_all(&other).unwrap();
    git(&other, &["init", "-q", "-b", "main", "."]);
    other
}

/// A stand-in for the harness repository (`<scratch>/harness`): the smallest manifest that is judged to be the harness repository,
/// then `files` (path, body) written and added to the index together with it.
pub fn harness_repo(scratch: &Scratch, files: &[(&str, &str)]) -> PathBuf {
    let root = scratch.path.join("harness");
    fs::create_dir_all(&root).unwrap();
    git(&root, &["init", "-q", "-b", "main", "."]);
    write(
        &root,
        HARNESS_MARKER,
        "[package]\nname = \"agents-harness\"\nversion = \"0.0.0\"\n",
    );
    let mut add = vec!["add", "--", HARNESS_MARKER];
    for (rel, body) in files {
        write(&root, rel, body);
        add.push(rel);
    }
    git(&root, &add);
    root
}
