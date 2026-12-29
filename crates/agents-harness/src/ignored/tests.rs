//! Checks which harness files an ignore line ignores, and that the lines `fixes` gives let them through in a real git.
use std::fs;
use std::path::Path;
use std::process::Command;

use super::*;
use crate::tempdir::TempDir;

/// A git work tree with `ignore` as its root `.gitignore`.
fn repo(dir: &TempDir, name: &str, ignore: &str) -> std::path::PathBuf {
    let root = dir.path.join(name);
    fs::create_dir_all(&root).unwrap();
    let done = Command::new("git").args(["init", "-q"]).arg(&root).status().unwrap();
    assert!(done.success());
    fs::write(root.join(".gitignore"), ignore).unwrap();
    root
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_string()).collect()
}

const WIRING: [&str; 3] = [".claude/settings.json", ".claude/skills", ".codex/hooks.json"];

#[test]
fn an_ignore_line_that_matches_a_wiring_path_is_found_and_one_that_does_not_is_not() {
    let dir = TempDir::new("ignored-find-").unwrap();
    // (label, the root .gitignore, the paths found, whether a parent directory is excluded). Failing examples: the directory (`.claude/`, `.claude/*`), a pattern on the extension (`*.json`), and an
    // exception that cannot work because the directory stays excluded. Passing examples: unrelated lines, no `.gitignore` lines at all, and the exception after `.claude/*`.
    let rows: [(&str, &str, &[&str], bool); 7] = [
        (
            "directory",
            ".claude/\n.env\n",
            &[".claude/settings.json", ".claude/skills"],
            true,
        ),
        (
            "contents",
            ".claude/*\n",
            &[".claude/settings.json", ".claude/skills"],
            false,
        ),
        (
            "extension",
            "*.json\n",
            &[".claude/settings.json", ".codex/hooks.json"],
            false,
        ),
        (
            "exception under a directory",
            ".claude/\n!.claude/settings.json\n",
            &[".claude/settings.json", ".claude/skills"],
            true,
        ),
        ("unrelated", ".env\n.DS_Store\n", &[], false),
        ("empty", "", &[], false),
        (
            "exception after contents",
            ".claude/*\n!.claude/settings.json\n!.claude/skills\n",
            &[],
            false,
        ),
    ];
    for (label, ignore, want, excluded) in rows {
        let root = repo(&dir, &label.replace(' ', "-"), ignore);
        let found = find(&root, &strings(&WIRING)).unwrap();
        let got: Vec<&str> = found.iter().map(|item| item.path.as_str()).collect();
        assert_eq!(got, want, "{label}");
        assert_eq!(
            found.iter().all(|item| item.directory.is_some()) && !found.is_empty(),
            excluded,
            "{label}"
        );
    }
}

#[test]
fn a_tracked_file_is_not_found_because_it_reaches_the_other_clones() {
    let dir = TempDir::new("ignored-tracked-").unwrap();
    let root = repo(&dir, "tracked", ".claude/*\n");
    fs::create_dir_all(root.join(".claude")).unwrap();
    fs::write(root.join(".claude/settings.json"), "{}").unwrap();
    let added = Command::new("git")
        .args(["add", "-f", ".claude/settings.json"])
        .current_dir(&root)
        .status()
        .unwrap();
    assert!(added.success());
    let found = find(&root, &strings(&WIRING)).unwrap();
    let got: Vec<&str> = found.iter().map(|item| item.path.as_str()).collect();
    assert_eq!(got, [".claude/skills"]);
}

#[test]
fn the_lines_that_fixes_gives_let_the_paths_through() {
    let dir = TempDir::new("ignored-fix-").unwrap();
    // Each ignore source is fixed by the lines `fixes` gives, and then nothing is found. The outside rows are in `.git/info/exclude`, where the lines are not rewritten but added to the root `.gitignore`.
    for (label, ignore, exclude) in [
        ("directory", ".claude/\n.env\n", ""),
        ("contents", ".claude/*\n", ""),
        ("extension", "*.json\n.env\n", ""),
        ("both", ".claude/\n*.json\n", ""),
        ("outside directory", ".env\n", ".claude/\n"),
        ("outside extension", ".env\n", "*.json\n"),
    ] {
        let root = repo(&dir, &label.replace(' ', "-"), ignore);
        fs::write(root.join(".git/info/exclude"), exclude).unwrap();
        let paths = strings(&WIRING);
        let found = find(&root, &paths).unwrap();
        assert!(!found.is_empty(), "{label}");
        apply(&root, &fixes(&found)).unwrap();
        assert_eq!(find(&root, &paths).unwrap(), Vec::new(), "{label}");
        // `.claude/settings.local.json` is still ignored in the rewritten form: the reason the directory was ignored is kept.
        if ignore.starts_with(".claude") || exclude.starts_with(".claude") {
            let kept = find(&root, &strings(&[".claude/settings.local.json"])).unwrap();
            assert_eq!(kept.len(), 1, "{label}");
        }
    }
}

#[test]
fn a_line_in_a_subdirectory_gitignore_is_fixed_relative_to_that_directory() {
    let dir = TempDir::new("ignored-sub-").unwrap();
    let root = repo(&dir, "sub", "");
    fs::create_dir_all(root.join("pkg")).unwrap();
    fs::write(root.join("pkg/.gitignore"), ".claude/\n").unwrap();
    let paths = strings(&["pkg/.claude/settings.json"]);
    let found = find(&root, &paths).unwrap();
    let edits = fixes(&found);
    assert_eq!(edits[0].file, "pkg/.gitignore");
    assert_eq!(edits[0].rewrite.as_deref(), Some(".claude/*"));
    assert_eq!(edits[0].add, ["!.claude/settings.json".to_string()]);
    apply(&root, &edits).unwrap();
    assert_eq!(find(&root, &paths).unwrap(), Vec::new());
}

#[test]
fn the_text_names_the_line_the_paths_and_the_rewritten_form() {
    let dir = TempDir::new("ignored-text-").unwrap();
    let root = repo(&dir, "text", ".claude/\n");
    let found = find(&root, &strings(&WIRING)).unwrap();
    let text = report(&found, "harness init");
    for part in [
        ".gitignore の 1 行目 `.claude/`",
        "`.claude/settings.json`、`.claude/skills`",
        "`.claude/*` に書き換え",
        "`!.claude/settings.json`、`!.claude/skills`",
        "git add -f",
        "`harness init` をもう一度実行する",
    ] {
        assert!(text.contains(part), "{part}\n{text}");
    }
    assert!(!text.contains(".codex/hooks.json"), "{text}");
}

#[test]
fn more_than_the_listed_paths_are_counted() {
    let many: Vec<String> = (0..8).map(|n| format!(".agents/skills/s{n}")).collect();
    let line = Line {
        source: ".gitignore".to_string(),
        number: 1,
        pattern: "*.md".to_string(),
    };
    let found: Vec<Ignored> = many
        .iter()
        .map(|path| Ignored {
            path: path.clone(),
            line: line.clone(),
            directory: None,
        })
        .collect();
    let text = report(&found, "harness start");
    assert!(text.contains("ほか 3 件"), "{text}");
}

#[test]
fn the_paths_are_the_wiring_the_role_prompts_and_the_pin_and_not_the_documents() {
    let ledger = delivery::list::ledger().unwrap();
    let paths = wiring_paths(&ledger);
    for want in [
        ".claude/settings.json",
        ".claude/skills",
        ".codex/hooks.json",
        ".agents/hooks.json",
        ".agents/harness/prompts/worker.md",
        ".agents/harness/tmuxp.yaml",
        ".agents/harness/harness-pin.toml",
        ".config/mise/conf.d/agents-harness.toml",
    ] {
        assert!(paths.contains(&want.to_string()), "{want}");
    }
    assert!(paths.iter().all(|path| !path.starts_with(".agents/harness/docs/")));
}

#[test]
fn git_that_cannot_answer_is_an_error_not_an_empty_answer() {
    let dir = TempDir::new("ignored-outside-").unwrap();
    assert!(find(&dir.path, &strings(&WIRING)).is_err());
}

/// `settle` in a repository whose `.gitignore` excludes `.claude/`, with `answer` typed, and `before` run when the question is asked. Returns the result and the `.gitignore` afterwards.
fn settle_in(
    dir: &TempDir,
    name: &str,
    ask: bool,
    answer: &str,
    before: impl Fn(&Path),
) -> (Result<(), String>, String) {
    let root = repo(dir, name, ".claude/\n.env\n");
    write_wiring(&root);
    let ledger = delivery::list::ledger().unwrap();
    let mut asked = || {
        before(&root);
        answer.to_string()
    };
    let result = settle(&root, &ledger, ask, "harness init", &mut asked);
    (result, fs::read_to_string(root.join(".gitignore")).unwrap())
}

fn write_wiring(root: &Path) {
    fs::create_dir_all(root.join(".claude")).unwrap();
    fs::write(root.join(".claude/settings.json"), "{}").unwrap();
}

#[test]
fn a_yes_puts_the_lines_in_and_anything_else_stops_with_the_file_untouched() {
    let dir = TempDir::new("ignored-settle-").unwrap();
    let original = ".claude/\n.env\n";
    // (label, ask, typed, ok, the .gitignore afterwards). Failing examples: no terminal (not asked, stops with the whole text), a no, an empty line. Passing example: a yes rewrites the line and adds the exceptions.
    let rows: [(&str, bool, &str, bool, &str); 4] = [
        ("no terminal", false, "y\n", false, original),
        ("no", true, "n\n", false, original),
        ("empty", true, "\n", false, original),
        (
            "yes",
            true,
            "y\n",
            true,
            ".claude/*\n.env\n!.claude/settings.json\n!.claude/skills\n",
        ),
    ];
    for (label, ask, typed, ok, after) in rows {
        let (result, ignore) = settle_in(&dir, &label.replace(' ', "-"), ask, typed, |_| {});
        assert_eq!(result.is_ok(), ok, "{label}: {result:?}");
        assert_eq!(ignore, after, "{label}");
    }
}

#[test]
fn lines_that_do_not_let_the_wiring_through_stop_and_a_file_changed_meanwhile_is_not_rewritten() {
    let dir = TempDir::new("ignored-still-").unwrap();
    // Still ignored after the rewrite: a `.gitignore` inside the directory, which git reads only once the directory is no longer excluded, ignores everything in it.
    let (result, _) = settle_in(&dir, "still", true, "y\n", |root| {
        fs::write(root.join(".claude/.gitignore"), "*\n").unwrap();
    });
    let why = result.unwrap_err();
    assert!(
        why.contains("書き換えた後も、フックの設定などが無視されたまま") && why.contains(".claude/.gitignore"),
        "{why}"
    );
    // The line is not the one git reported any more: nothing is rewritten.
    let (result, ignore) = settle_in(&dir, "changed", true, "y\n", |root| {
        fs::write(root.join(".gitignore"), "# moved\n.claude/\n").unwrap();
    });
    let why = result.unwrap_err();
    assert!(why.contains("1 行目が `.claude/` でなくなっている"), "{why}");
    assert_eq!(ignore, "# moved\n.claude/\n");
}
