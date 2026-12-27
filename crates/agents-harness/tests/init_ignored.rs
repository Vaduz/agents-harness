//! `init` in a repository whose `.gitignore` ignores the harness's wiring: it stops before anything is written and says which line and what to put in (→ docs/decisions/restart.md#init-と-start-は-gitignore-に無視されたハーネスの配線を見つけて止める).
//! Failing and passing examples are kept in pairs (→ src/agents_harness/docs/checks.md#判定表は落ちる例と落ちない例を対で持つ).
//!
//! The standard input is not a terminal, so init does not ask. The terminal's questions are in the unit tests of `ignored` (`settle`). No mise is on PATH, and init never reaches the step that needs it in the stopping rows.

mod common;

use std::path::Path;
use std::process::{Command, Stdio};

use common::{Scratch, bin, git, text, write};

fn init(root: &Path, args: &[&str]) -> (Option<i32>, String) {
    init_in(root, args, common::LANG_JA)
}

/// `init` with the display language `lang`.
fn init_in(root: &Path, args: &[&str], lang: &str) -> (Option<i32>, String) {
    let done = Command::new(bin())
        .arg("init")
        .args(args)
        .current_dir(root)
        .stdin(Stdio::null())
        .env_clear()
        .envs(crate::common::profile_env())
        .env(common::LANG_ENV, lang)
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .expect("init");
    (
        done.status.code(),
        format!("{}{}", text(&done.stdout), text(&done.stderr)),
    )
}

#[test]
fn init_stops_before_writing_when_the_wiring_is_ignored_and_does_not_when_it_is_not() {
    let scratch = Scratch::new("init-ignored");
    // (label, the .gitignore, stops). Failing examples: the directory, an exception that cannot work, and the extension. Passing example: the contents with the exceptions that work.
    let rows: [(&str, &str, bool); 4] = [
        ("directory", ".claude/\n.env\n", true),
        (
            "exception under a directory",
            ".claude/\n!.claude/settings.json\n",
            true,
        ),
        ("extension", "*.json\n", true),
        (
            "working exceptions",
            ".claude/*\n!.claude/settings.json\n!.claude/skills\n",
            false,
        ),
    ];
    for (label, ignore, stops) in rows {
        let root = scratch.path.join(label.replace(' ', "-"));
        write(&root, ".gitignore", ignore);
        git(&root, &["init", "-q", "."]);
        for args in [&["--dry"][..], &[][..]] {
            let (code, said) = init(&root, args);
            assert_eq!(said.contains("無視されている"), stops, "{label} {args:?}: {said}");
            if stops {
                assert_eq!(code, Some(1), "{label} {args:?}: {said}");
                assert!(said.contains("git add -f"), "{label}: {said}");
            }
        }
        // Nothing but the `.gitignore` was written.
        if stops {
            let status = Command::new("git")
                .arg("-C")
                .arg(&root)
                .args(["status", "--porcelain"])
                .output()
                .unwrap();
            assert_eq!(text(&status.stdout).trim(), "?? .gitignore", "{label}");
        }
    }
}

/// The paths one line ignores are listed with the separator of the display language: ja keeps `、`, en prints `, ` and no Japanese character. The pair keeps the separator from being fixed in one language.
#[test]
fn the_ignored_paths_are_listed_with_the_separator_of_the_display_language() {
    let scratch = Scratch::new("init-ignored-lang");
    let root = scratch.path.join("repo");
    write(&root, ".gitignore", ".claude/\n");
    git(&root, &["init", "-q", "."]);
    let (code, ja) = init_in(&root, &["--dry"], common::LANG_JA);
    assert_eq!(code, Some(1), "{ja}");
    assert!(ja.contains("`.claude/settings.json`、`.claude/skills`"), "{ja}");
    let (code, en) = init_in(&root, &["--dry"], "en");
    assert_eq!(code, Some(1), "{en}");
    assert!(en.contains("`.claude/settings.json`, `.claude/skills`"), "{en}");
    assert!(!en.contains('、') && !en.contains('（') && !en.contains('）'), "{en}");
}
