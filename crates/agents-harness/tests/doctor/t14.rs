//! T14 Execute permission of directly launched files.

use super::support::*;
use crate::common::*;

/// Builds and runs the T14 clone. `change` replaces (path, execute permission), and `extra` is the files to add.
fn t14_rows(change: Option<(&str, bool)>, extra: &[(&str, &str, bool)]) -> Rows {
    let scratch = Scratch::new("doctor-t14");
    doctor(&t14_root(&scratch, change, extra))
}

#[test]
fn t14_passes_when_shebang_and_mode_agree() {
    let rows = t14_rows(None, &[]);
    assert_eq!(
        cells(&rows, "T14"),
        [PASS, PASS, UNCHECKED],
        "{}",
        evidence(&rows, "T14")
    );
    assert_eq!(state(&rows, "T14"), "implemented");
    assert!(evidence(&rows, "T14")["notCheckedHere"]["invocation"].is_string());
}

#[test]
fn t14_catches_bootstrap_without_exec() {
    let rows = t14_rows(Some(("src/agents_harness/bin/bootstrap", false)), &[]);
    assert_eq!(cell(&rows, "T14", "installed"), FAIL);
    assert_eq!(cell(&rows, "T14", "configured"), FAIL);
    let found = evidence(&rows, "T14");
    assert!(strings(&found["shebangWithoutExec"]).contains(&"src/agents_harness/bin/bootstrap".to_string()));
    assert!(
        strings(&found["executableMismatch"])
            .iter()
            .any(|row| row.contains(".agents/harness/bin/bootstrap"))
    );
}

#[test]
fn t14_catches_case_without_exec_and_part_with_exec() {
    let rows = t14_rows(Some(("tests/x-cases.py", false)), &[]);
    assert_eq!(cell(&rows, "T14", "installed"), FAIL);
    assert_eq!(cell(&rows, "T14", "configured"), PASS);
    assert!(strings(&evidence(&rows, "T14")["shebangWithoutExec"]).contains(&"tests/x-cases.py".to_string()));
    let rows = t14_rows(Some(("tests/helper.py", true)), &[]);
    assert_eq!(cell(&rows, "T14", "installed"), FAIL);
    assert!(strings(&evidence(&rows, "T14")["execWithoutShebang"]).contains(&"tests/helper.py".to_string()));
}

// An executable in the delivery location (prompts/) is not in the ledger's executable.
#[test]
fn t14_catches_runnable_delivered_file_missing_from_ledger() {
    let rows = t14_rows(None, &[("src/agents_harness/prompts/run.sh", "#!/bin/sh\n", true)]);
    assert_eq!(cell(&rows, "T14", "configured"), FAIL);
    assert_eq!(cell(&rows, "T14", "installed"), PASS);
    assert!(
        strings(&evidence(&rows, "T14")["executableMismatch"])
            .iter()
            .any(|row| row.contains(".agents/harness/prompts/run.sh"))
    );
}

#[test]
fn t14_is_skipped_in_derived_tree() {
    let scratch = Scratch::new("doctor-t14-derived");
    let rows = doctor(&git_tree(&scratch, &[("README.md", "# probe\n")]));
    assert_eq!(cells(&rows, "T14"), [UNCHECKED, UNCHECKED, UNCHECKED]);
    assert_eq!(state(&rows, "T14"), "skipped");
}

#[test]
fn t14_lists_a_condition_for_each_check_and_names_only_the_one_that_fails() {
    // Passing example: a clone where the shebangs and the modes agree lists the two conditions, "pass", and nothing for the invocation
    // cell (it is never checked); a derived clone (T14 is skipped) lists none, so the document's "only in the harness repository"
    // is the row's. Failing examples, each with only its own condition not "pass": a script that a test runs without the execute
    // permission (the shebang condition, naming the file), a delivered file that is executable and not in the list (the list
    // condition, naming it), and a delivered script that loses its permission (both).
    let rows = t14_rows(None, &[]);
    assert_eq!(
        conditions_of(&rows, "T14"),
        [
            ("configured".to_string(), "ledger.matches".to_string(), PASS.to_string()),
            ("installed".to_string(), "shebang.matches".to_string(), PASS.to_string())
        ]
    );
    let derived = Scratch::new("doctor-t14-listed");
    let derived_rows = doctor(&git_tree(&derived, &[("README.md", "# probe\n")]));
    assert!(conditions_of(&derived_rows, "T14").is_empty());
    assert_listed_conditions("T14", &derived_rows, Some(&rows));

    let failed = |rows: &Rows| -> Vec<String> {
        results_of(rows, "T14")
            .into_iter()
            .filter(|(_, result)| result != PASS)
            .map(|(id, _)| id)
            .collect()
    };
    let rows = t14_rows(Some(("tests/x-cases.py", false)), &[]);
    assert_eq!(failed(&rows), ["shebang.matches"]);
    assert!(condition_reason(&rows, "T14", "shebang.matches").contains("tests/x-cases.py"));
    assert_eq!(cells(&rows, "T14"), [PASS, FAIL, UNCHECKED]);
    let rows = t14_rows(None, &[("src/agents_harness/prompts/run.sh", "#!/bin/sh\n", true)]);
    assert_eq!(failed(&rows), ["ledger.matches"]);
    assert!(condition_reason(&rows, "T14", "ledger.matches").contains(".agents/harness/prompts/run.sh"));
    assert_eq!(cells(&rows, "T14"), [FAIL, PASS, UNCHECKED]);
    let rows = t14_rows(Some(("src/agents_harness/bin/bootstrap", false)), &[]);
    assert_eq!(failed(&rows), ["ledger.matches", "shebang.matches"]);
    assert_eq!(cells(&rows, "T14"), [FAIL, FAIL, UNCHECKED]);
}

// A list of delivered files that cannot be read must not pass `ledger.matches`: there is nothing to compare against. Failing
// examples (each with the reason in the condition and in `ledgerError`, the item a defect, and the shebang condition still
// judged): a row without `to`, a row with a wrong form, an empty file, and no file. Passing example: the same clone with the
// real list passes (`t14_passes_when_shebang_and_mode_agree`), and a derived clone is still skipped
// (`t14_is_skipped_in_derived_tree`).
#[test]
fn t14_fails_the_list_condition_when_the_list_of_delivered_files_cannot_be_read() {
    let real = package_file("src/agents_harness/harness-delivery.toml");
    let without_to: String = {
        let mut dropped = false;
        let mut kept = String::new();
        for line in real.lines() {
            let hit = !dropped && line.trim_start().starts_with("to = ");
            dropped |= hit;
            if !hit {
                kept.push_str(line);
                kept.push('\n');
            }
        }
        kept
    };
    assert_ne!(without_to, real, "the to line was not removed");
    let cases: [(&str, Option<&str>); 4] = [
        ("a row without to", Some(&without_to)),
        ("a wrong form", Some("deliver = [\n")),
        ("an empty file", Some("")),
        ("no file", None),
    ];
    for (name, ledger) in cases {
        let scratch = Scratch::new("doctor-t14-unreadable");
        let rows = doctor(&t14_root_with_ledger(&scratch, None, &[], ledger));
        assert_eq!(
            cells(&rows, "T14"),
            [FAIL, PASS, UNCHECKED],
            "{name}: {}",
            evidence(&rows, "T14")
        );
        assert_eq!(state(&rows, "T14"), "defect", "{name}");
        assert!(
            condition_reason(&rows, "T14", "ledger.matches").contains("harness-delivery.toml"),
            "{name}: {}",
            condition_reason(&rows, "T14", "ledger.matches")
        );
        assert!(evidence(&rows, "T14")["ledgerError"].is_string(), "{name}");
        assert!(
            strings(&evidence(&rows, "T14")["executableMismatch"]).is_empty(),
            "{name}"
        );
    }
}
