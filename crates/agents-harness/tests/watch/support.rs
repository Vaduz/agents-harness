//! The tools the tables of `harness watch` and `harness sessions` share: the clone with fake tools (`FakeClone`, `setup`), the way `harness` is run in it, the record of a live session, and the listing that shows a run wrote nothing.

use crate::common::{LANG_ENV, Scratch, bin, git_tree, write_exec};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

pub const CONFIG: &str = ".config/agent-harness.toml";

pub const TOOLS: [&str; 8] = ["git", "gh", "claude", "curl", "ssh-add", "tmux", "mise", "open"];

/// The switches of the machine sections (tools, services, ssh) set to off. The skeleton tests below are about the loop, the log, and the arguments, not about
/// what a section reads; with a section on, `watch` would ask api.github.com and the status pages, which a decision table must not do. `setup` puts these
/// lines at the head of the `[watch]` section of every clone it makes.
pub const MACHINE_OFF: &str = "tools = false\nservices = false\nssh_agent = false\n";

/// `files` with `MACHINE_OFF` at the head of the `[watch]` section of the settings file (the section is added when the file has none).
pub fn quiet(files: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut found = false;
    let mut out: Vec<(String, String)> = files
        .iter()
        .map(|(name, body)| {
            if *name != CONFIG {
                return ((*name).to_string(), (*body).to_string());
            }
            found = true;
            let body = if body.contains("[watch]\n") {
                body.replacen("[watch]\n", &format!("[watch]\n{MACHINE_OFF}"), 1)
            } else {
                format!("{body}\n[watch]\n{MACHINE_OFF}")
            };
            (CONFIG.to_string(), body)
        })
        .collect();
    if !found {
        out.push((CONFIG.to_string(), format!("[watch]\n{MACHINE_OFF}")));
    }
    out
}

/// A clone with a directory of fake tools: the clone root, the PATH holding only the fakes, the file the fakes record their calls in, and a HOME.
pub struct FakeClone {
    pub root: PathBuf,
    pub path: String,
    pub calls: PathBuf,
    pub home: PathBuf,
}

/// A `FakeClone` whose settings file carries `files` (with `MACHINE_OFF`).
pub fn setup(scratch: &Scratch, files: &[(&str, &str)]) -> FakeClone {
    setup_with(scratch, &quiet(files))
}

/// `setup` for a clone whose settings file is written as given.
pub fn setup_with(scratch: &Scratch, files: &[(String, String)]) -> FakeClone {
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(name, body)| (name.as_str(), body.as_str()))
        .collect();
    let root = git_tree(scratch, &files);
    let bin_dir = scratch.path.join("fake-bin");
    let calls = scratch.path.join("calls.txt");
    for tool in TOOLS {
        write_exec(
            &bin_dir.join(tool),
            &format!("#!/bin/sh\necho \"{tool} $*\" >> \"{}\"\nexit 99\n", calls.display()),
        );
    }
    // `codex` is the one tool the observation may start, and only as `codex app-server` (the quota reads the limits through it). It records its calls in a file of
    // its own, and fails at once, so a machine with no usable codex is the case that is run.
    write_exec(
        &bin_dir.join("codex"),
        &format!(
            "#!/bin/sh\necho \"codex $*\" >> \"{}\"\nexit 99\n",
            codex_calls(&calls).display()
        ),
    );
    let home = scratch.path.join("home");
    fs::create_dir_all(home.join("tmp")).unwrap();
    FakeClone {
        root,
        path: bin_dir.display().to_string(),
        calls,
        home,
    }
}

/// The file the fake `codex` records its calls in.
pub fn codex_calls(calls: &Path) -> PathBuf {
    calls.with_file_name("codex-calls.txt")
}

/// Whether `text` has a character of Japanese (kana, kanji, or the full-width marks).
pub fn has_japanese(text: &str) -> bool {
    text.chars()
        .any(|c| matches!(c, '\u{3000}'..='\u{30ff}' | '\u{4e00}'..='\u{9fff}' | '\u{ff00}'..='\u{ff60}'))
}

pub fn command(root: &Path, args: &[&str], path: &str, home: &Path, lang: &str) -> Command {
    let mut command = Command::new(bin());
    command
        .args(args)
        .current_dir(root)
        .stdin(Stdio::null())
        .env_clear()
        .envs(crate::common::profile_env())
        .env(LANG_ENV, lang)
        .env("PATH", path)
        .env("HOME", home)
        // The cache files of the quota go under the temp directory: here it is inside HOME, so the listing of HOME sees a file written there.
        .env("TMPDIR", home.join("tmp"));
    command
}

pub fn run(root: &Path, args: &[&str], path: &str, home: &Path) -> Output {
    command(root, args, path, home, "ja").output().expect("cannot start")
}

/// Every path under `dir` (relative), so that a file written anywhere shows up as a difference.
pub fn listing(dir: &Path) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(current) = pending.pop() {
        for entry in fs::read_dir(&current).unwrap().flatten() {
            let path = entry.path();
            found.insert(path.strip_prefix(dir).unwrap().display().to_string());
            if path.is_dir() && !path.is_symlink() {
                pending.push(path);
            }
        }
    }
    found
}

/// A `~/.claude/sessions/<pid>.json` in the shape Claude Code writes.
pub fn claude_record(pid: u32, session: &str, cwd: &str, extra: &str) -> String {
    format!(
        r#"{{"pid":{pid},"sessionId":"{session}","cwd":"{cwd}","status":"busy","statusUpdatedAt":1781236689097,"version":"2.1.172","entrypoint":"cli"{extra}}}"#
    )
}

/// The live session of this test (its record names the test process, which `harness` can signal) with the conversation record `lines`, or with none when `lines` is None.
pub fn put_live_session(home: &Path, lines: Option<&str>) {
    let sessions = home.join(".claude/sessions");
    fs::create_dir_all(&sessions).unwrap();
    let live = std::process::id();
    fs::write(
        sessions.join(format!("{live}.json")),
        claude_record(live, "live-conv", "/work/site", ""),
    )
    .unwrap();
    if let Some(lines) = lines {
        let projects = home.join(".claude/projects/-work-site");
        fs::create_dir_all(&projects).unwrap();
        fs::write(projects.join("live-conv.jsonl"), lines).unwrap();
    }
}

pub fn bar_of(panel: &serde_json::Value) -> (u64, Vec<String>) {
    let activity = &panel["sessions"][0]["activity"];
    (
        activity["tickSeconds"].as_u64().expect("a tick length"),
        activity["ticks"]
            .as_array()
            .expect("ticks")
            .iter()
            .map(|tick| tick.as_str().unwrap().to_string())
            .collect(),
    )
}
