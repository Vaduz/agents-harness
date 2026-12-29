//! C07: the cases of the guard.

use super::support::*;
use crate::common::*;

#[test]
fn c07_lists_what_it_found_in_a_derived_clone_that_cannot_start() {
    // A derived clone with no decision table: every package condition is missing, with the file as the reason (the item is not set
    // up). The pair, a clone with the file and no pinned version: the file exists, the launching fails with the problem, and
    // guard-cases is not checked, with the reason that the cell before it failed.
    let scratch = Scratch::new("doctor-c07-nocases");
    let rows = doctor(&git_tree(&scratch, &[("README.md", "# probe\n")]));
    assert_eq!(cells(&rows, "C07"), [MISSING, MISSING, MISSING]);
    let found = conditions_of(&rows, "C07");
    assert_eq!(found.len(), 3);
    for (_, id, result) in &found {
        assert_eq!(result, MISSING, "{id}");
        assert!(
            condition(&rows, "C07", id)
                .unwrap()
                .1
                .contains(".config/agent-harness-cases.toml"),
            "{id}"
        );
    }
    let other = Scratch::new("doctor-c07-nopin");
    let rows = doctor(&git_tree(
        &other,
        &[(
            ".config/agent-harness-cases.toml",
            "[[config]]\nexpect = \"deny\"\ncommand = \"git add -A\"\n",
        )],
    ));
    assert_eq!(cells(&rows, "C07"), [PASS, FAIL, UNCHECKED]);
    assert_eq!(condition(&rows, "C07", "cases.exists").unwrap().0, PASS);
    assert_eq!(condition(&rows, "C07", "install.launchable").unwrap().0, FAIL);
    let (result, reason) = condition(&rows, "C07", "guard_cases.passes").unwrap();
    assert_eq!(result, "null");
    assert!(reason.contains("固定したバージョンを起動できない"), "{reason}");
    // The harness form without the file of its decision table: the file fails and the other two are not checked, with the cascade.
    let harness = Scratch::new("doctor-c07-harness-nocases");
    let rows = doctor(&harness_tree(&harness, &[]));
    assert_eq!(cells(&rows, "C07"), [FAIL, UNCHECKED, UNCHECKED]);
    assert_eq!(condition(&rows, "C07", "harness.cases.exists").unwrap().0, FAIL);
    for id in ["harness.installed.fixed", "harness.cases.run"] {
        let (result, reason) = condition(&rows, "C07", id).unwrap();
        assert_eq!(result, "null", "{id}");
        assert!(reason.contains("設定の欄が fail"), "{id}: {reason}");
    }
}

#[test]
fn c07_guard_cases_forms() {
    // In the harness repository form, if the guard's decision table is missing, the configured cell is fail.
    let scratch = Scratch::new("doctor-c07-harness");
    let rows = doctor(&harness_tree(&scratch, &[]));
    assert_eq!(cell(&rows, "C07", "configured"), FAIL);
    assert!(cell(&rows, "C07", "remediation").contains("crates/agents-harness/tests/hook_guard.rs"));
    // Passing example: if the decision table exists, doctor does not run it, and treats the invocation cell as not
    // checked (null), showing the stage that runs it as the reason (notCheckedHere). The development environment
    // (.venv) is not needed.
    let present = Scratch::new("doctor-c07-harness-rust");
    let rows = doctor(&harness_tree(
        &present,
        &[("crates/agents-harness/tests/hook_guard.rs", "// 判定表\n")],
    ));
    assert_eq!(
        cells(&rows, "C07"),
        [PASS, PASS, UNCHECKED],
        "{}",
        evidence(&rows, "C07")
    );
    assert_eq!(state(&rows, "C07"), "implemented");
    let reason = evidence(&rows, "C07")["notCheckedHere"]["invocation"]
        .as_str()
        .unwrap_or("");
    assert!(reason.contains("check --harness の rust-test のステップ"), "{reason}");
    // Failing example: in a derived clone, if only the .py form exists, it is the same as having no decision table:
    // missing with the seed named (the .py is not looked at).
    let py = Scratch::new("doctor-c07-py");
    let rows = doctor(&git_tree(
        &py,
        &[(".config/agent-harness-cases.py", "CONFIG_CASES = []\n")],
    ));
    assert_eq!(cells(&rows, "C07"), [MISSING, MISSING, MISSING]);
    assert_eq!(state(&rows, "C07"), "missing");
    assert!(evidence(&rows, "C07").get("pythonCases").is_none());
    assert_eq!(
        strings(&evidence(&rows, "C07")["absentSeed"]),
        [".config/agent-harness-cases.toml"]
    );
    // Passing example: if the .toml exists, it is looked at, and the .py beside it changes nothing.
    let both = Scratch::new("doctor-c07-both");
    let rows = doctor(&git_tree(
        &both,
        &[
            (".config/agent-harness-cases.py", "CONFIG_CASES = []\n"),
            (".config/agent-harness-cases.toml", "# 行は無い\n"),
        ],
    ));
    assert_ne!(cell(&rows, "C07", "configured"), FAIL);
    assert!(evidence(&rows, "C07").get("absentSeed").is_none());
    // If neither exists, missing as there is no seed.
    let none = Scratch::new("doctor-c07-none");
    let rows = doctor(&git_tree(&none, &[("README.md", "# probe\n")]));
    assert_eq!(
        strings(&evidence(&rows, "C07")["absentSeed"]),
        [".config/agent-harness-cases.toml"]
    );
}
