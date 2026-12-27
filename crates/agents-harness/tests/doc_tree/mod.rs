//! A temporary clone shared by the decision tables of the document tools
//! (→ docs/decisions/docs-checks.md#doc-の出力は文面終了コード--json-の形を判定表で固定する).
//!
//! Places config and documents in a temporary git clone (`<scratch>/repo`) and tracks them, then launches the tool with
//! a PATH containing only git and a HOME outside the clone. A failure of git add is ignored.

#![allow(dead_code)]

use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

use crate::common::{Scratch, bare_path, json_of, run_isolated, text, write};

/// Files to place in the temporary clone (root-relative path, content).
pub type Files<'a> = &'a [(&'a str, &'a str)];

pub struct Tree {
    pub scratch: Scratch,
    pub root: PathBuf,
}

impl Tree {
    /// A clone with the config (`.config/agent-harness.toml`) placed and only `files` tracked.
    pub fn new(files: &[(&str, &str)], config: &str) -> Tree {
        Tree::build(files, config, false)
    }

    /// A clone that also tracks the config file and has the location for the version's pinned files (`.agents/harness/`)
    /// created (the form used by the decision table for the reference-existence check).
    pub fn with_tracked_config(files: &[(&str, &str)], config: &str) -> Tree {
        Tree::build(files, config, true)
    }

    fn build(files: &[(&str, &str)], config: &str, track_config: bool) -> Tree {
        let scratch = Scratch::new("doc");
        let root = scratch.path.join("repo");
        fs::create_dir_all(&root).expect("clone");
        if track_config {
            fs::create_dir_all(root.join(".agents/harness")).expect("location of the version pin file");
        }
        write(&root, ".config/agent-harness.toml", config);
        for (rel, body) in files {
            write(&root, rel, body);
        }
        quiet_git(&root, &[OsStr::new("init"), OsStr::new("-q"), OsStr::new(".")]);
        let mut args: Vec<&OsStr> = vec![OsStr::new("add"), OsStr::new("--")];
        if track_config {
            args.push(OsStr::new(".config/agent-harness.toml"));
        }
        args.extend(files.iter().map(|(rel, _)| OsStr::new(*rel)));
        if args.len() > 2 {
            quiet_git(&root, &args);
        }
        Tree { scratch, root }
    }

    /// Rewrites the config file.
    pub fn config(&self, body: &str) {
        write(&self.root, ".config/agent-harness.toml", body);
    }

    /// Launches the tool at the clone root (a PATH containing only git; HOME is outside the clone).
    pub fn run(&self, name: &str, args: &[&str]) -> Output {
        self.run_env(name, args, &[])
    }

    /// Adds environment variables to `run` (such as TMPDIR for adr-next).
    pub fn run_env(&self, name: &str, args: &[&str], extra: &[(&str, String)]) -> Output {
        let mut full = vec![name];
        full.extend_from_slice(args);
        let home = self.scratch.path.join("home");
        fs::create_dir_all(&home).expect("HOME");
        let mut env = vec![
            ("HOME", home.display().to_string()),
            ("PATH", bare_path(&self.scratch.path)),
        ];
        env.extend(extra.iter().cloned());
        run_isolated(&self.root, &full, &env)
    }

    /// The tool's JSON answer.
    pub fn json(&self, name: &str, args: &[&str]) -> Value {
        json_of(&self.run(name, args))
    }

    /// Standard output.
    pub fn stdout(&self, name: &str, args: &[&str]) -> String {
        text(&self.run(name, args).stdout)
    }
}

/// A git that does not read the user's git config (and does not stop even if it fails).
pub fn quiet_git(root: &Path, args: &[&OsStr]) {
    let _ = Command::new("git")
        .args(args)
        .current_dir(root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output();
}

/// Places and tracks a file whose name is raw bytes (a name that is not UTF-8).
pub fn add_raw_name(root: &Path, name: &[u8], body: &str) {
    let name = OsStr::from_bytes(name);
    let path = root.join(name);
    fs::create_dir_all(path.parent().expect("parent")).expect("parent directory");
    fs::write(&path, body).expect("cannot write");
    quiet_git(root, &[OsStr::new("add"), OsStr::new("--"), name]);
}

/// Lists the failed cases and fails once.
pub fn report(failures: Vec<String>) {
    assert!(
        failures.is_empty(),
        "{} failures\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// Adds to `failures` the line of a case whose exit code is not `expected`, with what the tool printed.
pub fn note_exit_mismatch(failures: &mut Vec<String>, label: &str, done: &Output, expected: i32) {
    if done.status.code() != Some(expected) {
        failures.push(format!(
            "exit differs (expected={expected} actual={:?}): {label}  {}{}",
            done.status.code(),
            text(&done.stdout),
            text(&done.stderr)
        ));
    }
}

/// A string field of a line (empty if absent).
pub fn field<'a>(row: &'a Value, key: &str) -> &'a str {
    row[key].as_str().unwrap_or("")
}
