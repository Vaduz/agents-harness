//! Checks when a repository is ready to launch after a failed init: which missing or ignored file makes it not ready.
use super::*;
use crate::start::fixtures::launchable;
use crate::tempdir::TempDir;

const LAYOUT: &str = ".agents/harness/tmuxp.yaml";

#[test]
fn a_repository_is_ready_only_with_the_layout_the_role_prompts_and_the_wiring_not_ignored() {
    let dir = TempDir::new("start-ready-").unwrap();
    // (label, the file left out, the root .gitignore, ready). Failing examples: each of the layout, a role prompt, the settings and a link missing; the wiring ignored by a directory line, and by an exception
    // that cannot work. Passing examples: everything there, unrelated ignore lines, and the exceptions that work.
    let rows: [(&str, &str, &str, bool); 10] = [
        ("everything", "", ".env\n", true),
        ("no layout", LAYOUT, ".env\n", false),
        (
            "no organizer prompt",
            ".agents/harness/prompts/organizer.md",
            ".env\n",
            false,
        ),
        ("no worker prompt", ".agents/harness/prompts/worker.md", ".env\n", false),
        ("no settings", ".claude/settings.json", ".env\n", false),
        ("no skills link", ".claude/skills", ".env\n", false),
        ("no hooks link", ".codex/hooks.json", ".env\n", false),
        ("ignored directory", "", ".claude/\n", false),
        (
            "exception under a directory",
            "",
            ".claude/\n!.claude/settings.json\n",
            false,
        ),
        (
            "working exceptions",
            "",
            ".claude/*\n!.claude/settings.json\n!.claude/skills\n",
            true,
        ),
    ];
    for (label, skip, ignore, ready_now) in rows {
        let root = dir.path.join(label.replace(' ', "-"));
        std::fs::create_dir_all(&root).unwrap();
        launchable(&root, LAYOUT, skip, Some(ignore));
        assert_eq!(ready(&root, LAYOUT), ready_now, "{label}");
    }
}
