//! The layouts and environment that the unit tests of the children build from.
use std::fmt::Write as _;

use crate::launch::Env;

pub(super) const ROLE: &str = ".agents/harness/prompts/worker.md";
pub(super) const SESSION: &str = "session_name: ${AGENT_REPO_NAME}\nstart_directory: ${AGENT_REPO_ROOT}\n\nwindows:\n";
/// A Codex Worker pane. codex update comes first, and AGENT_ROLE is before the second codex.
pub(super) const CODEX_LINE: &str =
    "codex update && AGENT_ROLE=worker codex ${AGENT_CODEX_WORKER_FLAGS} -c developer_instructions=\"$(cat {role})\"";

pub(super) fn env() -> Env {
    [
        ("AGENT_REPO_ROOT", "/repo"),
        ("AGENT_REPO_NAME", "repo"),
        ("AGENT_WORKER_FLAGS", "-w"),
        ("AGENT_CODEX_WORKER_FLAGS", "-s read-only"),
    ]
    .iter()
    .map(|(key, value)| (key.to_string(), value.to_string()))
    .collect()
}

pub(super) fn yaml(windows: &[String]) -> String {
    format!("{SESSION}{}", windows.concat())
}

pub(super) fn window(name: &str, panes: &str, directory: &str) -> String {
    let mut head = format!("  - window_name: {name}\n");
    if !directory.is_empty() {
        let _ = writeln!(head, "    start_directory: {directory}");
    }
    format!("{head}    panes:\n{panes}")
}

/// Places what a launch needs in `root` (the layout, the role prompts, the wiring of the guard), except the file `skip`. `git_work_tree` also makes `root` a git work tree whose `.gitignore` is `ignore`.
pub(super) fn launchable(root: &std::path::Path, layout: &str, skip: &str, ignore: Option<&str>) {
    let files = [
        layout,
        ".agents/harness/prompts/organizer.md",
        ".agents/harness/prompts/worker.md",
        crate::delivery::required::CLAUDE_SETTINGS,
        ".agents/hooks.json",
    ];
    for file in files.into_iter().filter(|file| *file != skip) {
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "x").unwrap();
    }
    for (link, target) in [
        (".claude/skills", "../.agents/skills"),
        (".codex/hooks.json", "../.agents/hooks.json"),
    ] {
        if link != skip {
            let path = root.join(link);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::os::unix::fs::symlink(target, path).unwrap();
        }
    }
    if let Some(ignore) = ignore {
        let done = std::process::Command::new("git")
            .args(["init", "-q"])
            .arg(root)
            .status()
            .unwrap();
        assert!(done.success());
        std::fs::write(root.join(".gitignore"), ignore).unwrap();
    }
}
