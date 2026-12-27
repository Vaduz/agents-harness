//! Decision table: every action in the CI workflow that the harness delivers is pinned to a full commit SHA, with the tag
//! it was taken from added as a comment (→ docs/decisions/delivery.md#ハーネスが届ける-workflow-の-action-は-commit-の-sha-で固定し-tag-を注釈で添える).
//!
//! The table scans `src/agents_harness/ci/` and `src/agents_harness/locales/<language>/ci/`. A tag can be moved to another
//! commit afterwards, so a workflow that points at an action by tag runs contents different from what the harness checked.
//! Nothing fails when that happens, so it is stopped here. Each rule has a pair of examples: one the scan stops, and one
//! it lets through. This table does not ask GitHub whether the SHA is the commit the annotated tag points at; that is
//! compared by hand when the SHA is raised (→ docs/development.md#届ける-workflow-の-action-の-sha-を上げる).

use std::fs;
use std::path::{Path, PathBuf};

/// One `uses:` line: the 1-based line, the value before the comment, and the comment (without the `#`).
struct Uses {
    line: usize,
    value: String,
    comment: String,
}

/// The `uses:` lines of a workflow. A comment line is not looked at, and a `- ` before the key is allowed.
fn uses_lines(text: &str) -> Vec<Uses> {
    let mut found = Vec::new();
    for (index, raw) in text.lines().enumerate() {
        let trimmed = raw.trim_start();
        if trimmed.starts_with('#') {
            continue;
        }
        let body = trimmed.strip_prefix("- ").map_or(trimmed, str::trim_start);
        let Some(rest) = body.strip_prefix("uses:") else {
            continue;
        };
        let (value, comment) = match rest.split_once(" #") {
            Some((value, comment)) => (value.trim(), comment.trim()),
            None => (rest.trim(), ""),
        };
        found.push(Uses {
            line: index + 1,
            value: value.to_string(),
            comment: comment.to_string(),
        });
    }
    found
}

/// The tag in the annotation: `v` and a digit first (`v7`, `v7.0.1`, `v1.2.3-rc.1`).
fn is_tag_annotation(comment: &str) -> bool {
    let mut chars = comment.chars();
    chars.next() == Some('v')
        && chars.next().is_some_and(|c| c.is_ascii_digit())
        && !comment.contains(char::is_whitespace)
}

/// Why the line is stopped, or `None` when it passes. A local action (`./path`) has no version to pin and passes.
fn problem(uses: &Uses) -> Option<String> {
    if uses.value.starts_with("./") {
        return None;
    }
    let Some((_, reference)) = uses.value.split_once('@') else {
        return Some("does not point to a commit with `@`".to_string());
    };
    let full_sha = reference.len() == 40 && reference.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'));
    if !full_sha {
        return Some(format!(
            "`@{reference}` is not a 40-digit lowercase SHA (a tag, branch or short SHA can point to another commit after being moved or overwritten)"
        ));
    }
    if !is_tag_annotation(&uses.comment) {
        return Some("the annotation with the tag it was taken from (in the `# v7.0.1` form) is missing".to_string());
    }
    None
}

/// The stopped lines of a workflow: `line: reason`.
fn stopped(text: &str) -> Vec<String> {
    uses_lines(text)
        .iter()
        .filter_map(|uses| problem(uses).map(|why| format!("{}: {} ({})", uses.line, uses.value, why)))
        .collect()
}

const SHA: &str = "3d3c42e5aac5ba805825da76410c181273ba90b1";

fn one(line: &str) -> Vec<String> {
    stopped(&format!("jobs:\n  a:\n    steps:\n{line}\n"))
}

#[test]
fn a_full_sha_with_a_tag_annotation_is_let_through() {
    assert!(one(&format!("      - uses: actions/checkout@{SHA} # v7.0.1")).is_empty());
    assert!(
        one(&format!("      - uses: actions/checkout@{SHA} # v7")).is_empty(),
        "a major-only tag passes too"
    );
    assert!(
        one(&format!("      - uses: owner/repo/sub/dir@{SHA} # v1.2.3-rc.1")).is_empty(),
        "an action path and a prerelease tag pass too"
    );
    assert!(
        one(&format!("        uses: actions/checkout@{SHA} # v7.0.1")).is_empty(),
        "a uses line without `- ` passes too"
    );
}

#[test]
fn a_tag_a_branch_and_a_short_sha_are_stopped() {
    assert_eq!(one("      - uses: actions/checkout@v7").len(), 1, "a tag is rejected");
    assert_eq!(
        one("      - uses: actions/checkout@v7.0.1 # v7.0.1").len(),
        1,
        "a tag is rejected even with an annotation"
    );
    assert_eq!(
        one("      - uses: actions/checkout@main").len(),
        1,
        "a branch is rejected"
    );
    assert_eq!(
        one("      - uses: actions/checkout@3d3c42e # v7.0.1").len(),
        1,
        "a short SHA is rejected"
    );
    assert_eq!(
        one(&format!(
            "      - uses: actions/checkout@{} # v7.0.1",
            SHA.to_uppercase()
        ))
        .len(),
        1,
        "an uppercase SHA is rejected"
    );
    assert_eq!(
        one(&format!("      - uses: actions/checkout@{SHA}0 # v7.0.1")).len(),
        1,
        "41 digits are rejected"
    );
    assert_eq!(
        one("      - uses: actions/checkout").len(),
        1,
        "a value without `@` is rejected"
    );
}

#[test]
fn a_sha_without_the_tag_it_was_taken_from_is_stopped() {
    assert_eq!(
        one(&format!("      - uses: actions/checkout@{SHA}")).len(),
        1,
        "rejected when there is no annotation"
    );
    assert_eq!(
        one(&format!("      - uses: actions/checkout@{SHA} # pinned")).len(),
        1,
        "an annotation that is not a tag is rejected"
    );
    assert_eq!(
        one(&format!("      - uses: actions/checkout@{SHA} # v7 and more")).len(),
        1,
        "an annotation with words after the tag is rejected"
    );
}

#[test]
fn a_local_action_a_comment_line_and_other_keys_are_not_looked_at() {
    assert!(
        one("      - uses: ./.github/actions/local").is_empty(),
        "a local action passes"
    );
    assert!(
        one("      # uses: actions/checkout@v7").is_empty(),
        "uses on a comment line is not checked"
    );
    assert!(
        one("      - run: echo uses-actions/checkout@v7").is_empty(),
        "a line without the uses key is not checked"
    );
    assert!(
        one("      - name: uses: x").is_empty(),
        "a line with uses: inside a value is not checked"
    );
}

/// The `.yml` files under `src/agents_harness/ci/` and `src/agents_harness/locales/<language>/ci/`.
fn delivered_workflows() -> Vec<PathBuf> {
    let package = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/agents_harness");
    let mut dirs = vec![package.join("ci")];
    let mut languages: Vec<PathBuf> = fs::read_dir(package.join("locales"))
        .expect("cannot read locales/")
        .map(|entry| entry.expect("entry of locales/").path())
        .collect();
    languages.sort();
    dirs.extend(
        languages
            .into_iter()
            .map(|dir| dir.join("ci"))
            .filter(|dir| dir.is_dir()),
    );
    let mut files = Vec::new();
    for dir in dirs {
        let mut entries: Vec<PathBuf> = fs::read_dir(&dir)
            .expect("cannot read ci/")
            .map(|entry| entry.expect("entry of ci/").path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "yml"))
            .collect();
        entries.sort();
        files.extend(entries);
    }
    files
}

#[test]
fn the_delivered_workflows_pin_every_action_to_a_commit() {
    let files = delivered_workflows();
    assert!(
        files.len() >= 2,
        "cannot find the delivered workflows (ja and en): {files:?}"
    );
    let mut found = Vec::new();
    for path in &files {
        let text = fs::read_to_string(path).expect("cannot read the workflow");
        assert!(
            !uses_lines(&text).is_empty(),
            "{} has no uses: line (the scan matched nothing)",
            path.display()
        );
        for why in stopped(&text) {
            found.push(format!("{}:{why}", path.display()));
        }
    }
    assert!(
        found.is_empty(),
        "actions in delivered workflows are not pinned to a commit SHA: {found:#?}"
    );
}

#[test]
fn the_translation_pins_the_same_commits_as_the_original() {
    let package = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/agents_harness");
    let pairs = |path: &Path| -> Vec<(String, String)> {
        let text = fs::read_to_string(path).expect("cannot read the workflow");
        uses_lines(&text).into_iter().map(|u| (u.value, u.comment)).collect()
    };
    let mut translations = 0;
    for path in delivered_workflows() {
        if !path.starts_with(package.join("locales")) {
            continue;
        }
        translations += 1;
        let original = package.join("ci").join(path.file_name().expect("file name"));
        assert_eq!(
            pairs(&path),
            pairs(&original),
            "uses: in {} differs from the original (keep the SHA and the annotation tag the same in the translation and the original)",
            path.display()
        );
    }
    assert!(translations >= 1, "cannot find a translated workflow");
}
