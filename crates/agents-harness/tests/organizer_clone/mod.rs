//! A tool-only directory (it is not an executable of its own): the Organizer's clone and Worker clones, a remote to push to, and the tasks log of the world. The executables that use it load it with `mod organizer_clone;`; it reads `crate::agent_world`, so they load `agent_world` too.

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

use crate::agent_world::World;
use crate::common::git;

/// The settings these cases keep unless they are about the flow: the push flow. The default of the setting is the PR flow, which needs a GitHub origin and `gh`; the cases of `pr_flow` write their own.
pub const PUSH_FLOW: &str = "[tasks]\nflow = \"push\"\n";

/// The Organizer's clone: a repository with one commit (and the settings of the push flow) and a remote that has it (so that nothing is left to push). It has no layout that names Workers, as in a repository that uses the layout
/// the harness delivers.
pub fn organizer_clone(world: &World, name: &str) -> PathBuf {
    let dir = world.clone_dir(name);
    fs::write(dir.join("README"), "site\n").unwrap();
    fs::create_dir_all(dir.join(".config")).unwrap();
    fs::write(dir.join(".config/agent-harness.toml"), PUSH_FLOW).unwrap();
    let remote = world.scratch.path.join(format!("remote-{name}.git"));
    git(
        &world.scratch.path,
        &["init", "-q", "--bare", "-b", "main", remote.to_str().unwrap()],
    );
    git(&dir, &["remote", "add", "origin", remote.to_str().unwrap()]);
    commit(&dir, "first");
    git(&dir, &["push", "-q", "origin", "main"]);
    dir
}

/// Worker `number` of the Organizer's clone: the sibling `<name><number>`, cloned from the Organizer's remote as `harness start` and `harness workers add` make it.
pub fn worker_clone(world: &World, organizer: &Path, number: u32) -> PathBuf {
    let origin = String::from_utf8(
        std::process::Command::new("git")
            .args(["-C", organizer.to_str().unwrap(), "remote", "get-url", "origin"])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    let name = organizer.file_name().unwrap().to_string_lossy().to_string();
    let dir = organizer.with_file_name(format!("{name}{number}"));
    git(
        &world.scratch.path,
        &["clone", "-q", origin.trim(), dir.to_str().unwrap()],
    );
    dir
}

/// Commits everything in `dir` (a commit with nothing new is made too: a case may write the settings the clone already has).
pub fn commit(dir: &Path, message: &str) {
    git(dir, &["add", "-A"]);
    git(
        dir,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            message,
        ],
    );
}

/// The file of the tasks log of the world's one repository.
pub fn log_file(world: &World) -> Option<PathBuf> {
    let root = world.state.join("agents-harness").join("tasks");
    let repo = fs::read_dir(root).ok()?.flatten().next()?.path();
    Some(repo.join("events.jsonl"))
}

/// The lines of the tasks log, as JSON.
pub fn events(world: &World) -> Vec<serde_json::Value> {
    log_file(world)
        .and_then(|file| fs::read_to_string(file).ok())
        .map_or_default(|text| {
            text.lines()
                .filter_map(|line| serde_json::from_str(line).ok())
                .collect()
        })
}

/// The names of the events, in order.
pub fn names(world: &World) -> Vec<String> {
    events(world)
        .iter()
        .map(|event| event["event"].as_str().unwrap_or_default().to_string())
        .collect()
}
