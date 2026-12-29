//! The checker items leave their decision tables to `check --harness`: the reason that doctor does not run them.

use super::support::*;
use crate::common::*;
use serde_json::Value;

// The decision tables of the checker items. doctor does not run decision tables. In
// the harness repository form, it gives as the reason the stage of check --harness that runs the decision tables and
// the decision-table file, and the invocation cell is decided by the checker's result (it does not fail even in a
// clone without the development environment (.venv)). In a derived clone, it shows only that the decision
// tables are not delivered.
#[test]
fn checker_items_leave_the_cases_to_check_harness() {
    const FILES: [(&str, &str); 3] = [
        (CONFIG, "[docs]\nenabled = true\n"),
        ("AGENTS.md", "# 目次\n"),
        (".agents/skills/a/SKILL.md", SKILL),
    ];
    const ITEMS: [(&str, &str); 5] = [
        ("T02", "crates/agents-harness/tests/doc_common.rs"),
        ("T06", "crates/agents-harness/tests/doc_markup.rs"),
        ("T07", "crates/agents-harness/tests/doc_claims.rs"),
        ("C21", "crates/agents-harness/tests/doc_docs.rs"),
        ("C03", "crates/agents-harness/src/skill/frontmatter.rs"),
    ];
    let scratch = Scratch::new("doctor-cases-harness");
    let root = harness_tree(&scratch, &FILES);
    assert!(!root.join(".venv").exists());
    let rows = doctor(&root);
    for (id, file) in ITEMS {
        let found = evidence(&rows, id);
        let reason = found["casesNotRun"].as_str().unwrap_or("");
        assert!(
            reason.contains(file) && reason.contains("check --harness の rust-test のステップ"),
            "{id}: {found}"
        );
        assert_eq!(found["casesExit"], Value::Null, "{id}");
        assert_eq!(cells(&rows, id), [PASS, PASS, PASS], "{id}: {found}");
    }
    // The paired side: in a derived clone, show only the reason that the decision tables are not delivered, and do not
    // name locations in the harness repository.
    let derived = Scratch::new("doctor-cases-derived");
    let rows = doctor(&git_tree(&derived, &FILES));
    for (id, _) in ITEMS {
        let found = evidence(&rows, id);
        let reason = found["casesNotRun"].as_str().unwrap_or("");
        assert!(
            reason.starts_with("ハーネスを入れたリポジトリには、テーブルテストは導入されない")
                && !reason.contains("crates/"),
            "{id}: {found}"
        );
        assert_eq!(cells(&rows, id), [PASS, PASS, PASS], "{id}: {found}");
    }
}
