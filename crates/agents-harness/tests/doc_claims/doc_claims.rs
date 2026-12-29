//! Decision table for `claims` alone: only the identifier side blocks a commit, and the settings tables take effect.

use crate::common;
use crate::doc_tree::{Tree, field, report};
use crate::{SOURCE, froms};
use serde_json::Value;

const DOC: &str = "# 節\n\n`MISSING_NAME` と `KNOWN_NAME` を読む。見るのは 4 つ。\n";
const BASE: &str = "[docs]\nenabled = true\ncount_units = [\"つ\"]\n";

fn tokens(report: &Value) -> Vec<String> {
    report["missing"].as_array().map_or_else(Vec::new, |rows| {
        rows.iter().map(|row| field(row, "token").to_string()).collect()
    })
}

/// The identifier side blocks a commit (exit 1 unless declared). Countable claims do not block. Can be turned off in
/// the config.
#[test]
fn behaviour() {
    let mut failures = Vec::new();
    let tree = Tree::new(&[("a.md", DOC), ("src.py", SOURCE)], BASE);
    let done = tree.run("claims", &[]);
    if done.status.code() != Some(1) {
        failures.push(format!(
            "does not fail although there is an undeclared identifier: {:?}",
            done.status.code()
        ));
    }
    let stdout = common::text(&done.stdout);
    if !stdout.contains("宣言の無い識別子はエラーにする") {
        failures.push(format!(
            "the summary line does not say it ran in blocking mode: {stdout}"
        ));
    }
    let relaxed = tree.run("claims", &["--no-gate"]);
    if relaxed.status.code() != Some(0) || !common::text(&relaxed.stdout).contains("失敗にしない") {
        failures.push(format!(
            "--no-gate does not turn blocking off: {:?}",
            relaxed.status.code()
        ));
    }
    let body = tree.run("claims", &["--json"]);
    if body.status.code() != Some(0) {
        failures.push(format!("--json does not end with exit 0: {:?}", body.status.code()));
    }
    let found = common::json_of(&body);
    if tokens(&found) != ["MISSING_NAME"] {
        failures.push(format!(
            "the list of nonexistent identifiers differs: {:?}",
            tokens(&found)
        ));
    }
    if found["claims"].as_array().map_or(0, Vec::len) != 1 {
        failures.push(format!("the number of countable claims differs: {}", found["claims"]));
    }

    // Given a target, only that .md is checked.
    let tree = Tree::new(
        &[
            ("a.md", DOC),
            ("b.md", "# 節\n\n`OTHER_NAME` を読む。\n"),
            ("src.py", SOURCE),
        ],
        BASE,
    );
    let found = tree.json("claims", &["b.md", "--json"]);
    if found["docs"] != 1 || tokens(&found) != ["OTHER_NAME"] {
        failures.push(format!(
            "not narrowed although a target is given: {} docs {:?}",
            found["docs"],
            tokens(&found)
        ));
    }

    // Declaring with a reason passes and also removes the entry from the list. An entry with an empty reason is not
    // treated as a declaration.
    let declared = format!("{BASE}\n[docs.identifier_placeholders]\n\"MISSING_NAME\" = \"外部プロダクトの名前\"\n");
    let tree = Tree::new(&[("a.md", DOC), ("src.py", SOURCE)], &declared);
    let code = tree.run("claims", &[]).status.code();
    let found = tree.json("claims", &["--json"]);
    if code != Some(0) || !tokens(&found).is_empty() {
        failures.push(format!("fails although declared: {code:?} {:?}", tokens(&found)));
    }
    let no_reason = format!("{BASE}\n[docs.identifier_placeholders]\n\"MISSING_NAME\" = \"\"\n");
    let tree = Tree::new(&[("a.md", DOC), ("src.py", SOURCE)], &no_reason);
    if tree.run("claims", &[]).status.code() != Some(1) {
        failures.push("accepted a declaration with an empty reason".to_string());
    }

    // Looks up [docs.exempt].
    let tree = Tree::new(
        &[("a.md", DOC), ("src.py", SOURCE)],
        &format!("{BASE}\n[docs.exempt]\n\"a.md\" = \"検査しない\"\n"),
    );
    let found = tree.json("claims", &["--json"]);
    if found["docs"] != 0 || !tokens(&found).is_empty() {
        failures.push(format!(
            "[docs.exempt] is not applied: {} docs {:?}",
            found["docs"],
            tokens(&found)
        ));
    }

    // Exclusion per directory. Includes a pair with a file whose name merely starts with the same spelling.
    let dir_files = [("note/a.md", DOC), ("note-extra.md", DOC), ("src.py", SOURCE)];
    let found = Tree::new(&dir_files, BASE).json("claims", &["--json"]);
    if found["docs"] != 2 {
        failures.push(format!("the targets before exempting are not 2: {}", found["docs"]));
    }
    let found = Tree::new(
        &dir_files,
        &format!("{BASE}\n[docs.exempt_dirs]\n\"note/\" = \"中身が毎日増減する置き場\"\n"),
    )
    .json("claims", &["--json"]);
    if found["docs"] != 1 || froms(&found) != ["note-extra.md"] {
        failures.push(format!(
            "[docs.exempt_dirs] is applied wrongly: {} docs {:?}",
            found["docs"],
            froms(&found)
        ));
    }

    // With enabled = false it does not run. If the unit is empty, the second section is not printed.
    let tree = Tree::new(&[("a.md", DOC), ("src.py", SOURCE)], "[docs]\nenabled = false\n");
    let done = tree.run("claims", &[]);
    if done.status.code() != Some(0) || !common::text(&done.stdout).contains("enabled = false") {
        failures.push(format!("ran with enabled = false: {}", common::text(&done.stdout)));
    }
    let tree = Tree::new(&[("a.md", DOC), ("src.py", SOURCE)], "[docs]\nenabled = true\n");
    let stdout = tree.stdout("claims", &[]);
    if !stdout.contains("count_units が空") {
        failures.push(format!("the notice for an empty unit list is missing: {stdout}"));
    }
    report(failures);
}

/// A name written by a seed skill passes if that repo itself declares it.
#[test]
fn seed_declaration() {
    let base = "[docs]\nenabled = true\n";
    let own = format!("{base}\n[docs.identifier_placeholders]\n\"MISSING_NAME\" = \"seed の skill が書く名前\"\n");
    let files = [(".agents/skills/fix-issue/SKILL.md", DOC), ("src.py", SOURCE)];
    let mut failures = Vec::new();
    for (label, toml, should_fail) in [
        ("passes when that repo declares it", own.as_str(), false),
        ("fails when not declared", base, true),
    ] {
        let found = Tree::new(&files, toml).json("claims", &["--json"]);
        if froms(&found).is_empty() == should_fail {
            failures.push(format!("expected={should_fail} actual={:?}  {label}", froms(&found)));
        }
    }
    report(failures);
}

/// A named document that cannot be read fails also with `--json`, which then names it on standard error instead of saying that
/// it does not fail. The pair: a document that can be read keeps the note and ends with 0.
#[test]
fn json_on_a_missing_document_fails_and_names_it() {
    let tree = Tree::new(&[("a.md", DOC), ("src.py", SOURCE)], BASE);
    let note = "--json は一覧を出力するだけで、失敗にしない";
    let done = tree.run("claims", &["no-such.md", "--json"]);
    let err = common::text(&done.stderr);
    assert_eq!(done.status.code(), Some(1), "{err}");
    assert!(err.contains("no-such.md  [unreadable]") && !err.contains(note), "{err}");
    let done = tree.run("claims", &["a.md", "--json"]);
    let err = common::text(&done.stderr);
    assert_eq!(done.status.code(), Some(0), "{err}");
    assert!(err.contains(note), "{err}");
}
