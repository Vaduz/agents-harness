//! T10 Boundary between the harness and derived repositories.

use super::support::*;
use crate::common::*;

#[test]
fn t10_reads_the_template_ledger_in_harness_tree() {
    let scratch = Scratch::new("doctor-t10");
    let ledger = package_file("src/agents_harness/harness-template.toml");
    let rows = doctor(&harness_tree(
        &scratch,
        &[("src/agents_harness/harness-template.toml", &ledger)],
    ));
    assert_eq!(cells(&rows, "T10"), [PASS, PASS, UNCHECKED]);
    assert!(evidence(&rows, "T10")["notCheckedHere"]["invocation"].is_string());
    assert!(evidence(&rows, "T10")["units"].as_u64().is_some_and(|count| count > 0));
    assert!(evidence(&rows, "T10")["seed"].as_u64().is_some_and(|count| count > 0));
    // The conditions of the harness form: the ledger can be read, the installed cell has nothing to check, and the delivered files are
    // not compared (not checked, with the reason).
    assert_eq!(
        conditions_of(&rows, "T10"),
        [
            ("configured", "harness.ledger.readable", PASS),
            ("installed", "harness.installed.fixed", PASS),
            ("invocation", "harness.sync.compared", "null"),
        ]
        .map(|(c, id, r)| (c.to_string(), id.to_string(), r.to_string()))
    );
    assert!(
        condition(&rows, "T10", "harness.sync.compared")
            .unwrap()
            .1
            .contains("届ける元")
    );
    // Failing example: no boundary ledger.
    let other = Scratch::new("doctor-t10-gone");
    let rows = doctor(&harness_tree(&other, &[]));
    assert_eq!(cell(&rows, "T10", "configured"), FAIL);
    // Only the condition of the ledger is not `pass`: the others keep their results.
    assert_eq!(
        not_passed(&rows, "T10"),
        [
            ("configured".to_string(), "harness.ledger.readable".to_string()),
            ("invocation".to_string(), "harness.sync.compared".to_string())
        ]
    );
    assert_eq!(condition(&rows, "T10", "harness.ledger.readable").unwrap().0, FAIL);
    assert_eq!(condition(&rows, "T10", "harness.installed.fixed").unwrap().0, PASS);
    // Failing example: not the ledger form (a seed list in the previous manifest form).
    let old = Scratch::new("doctor-t10-old");
    let rows = doctor(&harness_tree(
        &old,
        &[("src/agents_harness/harness-template.toml", "seed = [\"AGENTS.md\"]\n")],
    ));
    assert_eq!(cell(&rows, "T10", "configured"), FAIL);
}

// Derived clone: the configured cell is fail if there is no delivered ledger. In a clone without bootstrap, sync --check
// is not run, and the invocation cell is not checked (null) with a reason (sync --check of a clone that has delivered
// files is checked by init_derived_tree_items).
#[test]
fn t10_derived_tree_without_bootstrap() {
    let Some(mise) = ClosedMise::new("doctor-t10-derived") else {
        eprintln!("no mise, so the T10 derived-clone set is not run");
        return;
    };
    mise.install(VERSION);
    let tree = DerivedTree::build(&mise, VERSION);
    let rows = rows_of(&tree.run(None, &["doctor", "--json"]));
    assert_eq!(cell(&rows, "T10", "configured"), FAIL);
    assert_eq!(cell(&rows, "T10", "invocation"), UNCHECKED);
    assert_eq!(state(&rows, "T10"), "defect");
    // The invocation condition is not checked (not `missing`, which would change the value of the cell), with the absence of the
    // bootstrap as its reason, and the settings condition fails: the list of delivered files is not there.
    let (result, reason) = condition(&rows, "T10", "sync.check_exit_zero").expect("condition");
    assert_eq!(result, "null");
    assert!(
        reason.contains("bootstrap（.agents/harness/bin/bootstrap）が無い"),
        "{reason}"
    );
    assert_eq!(condition(&rows, "T10", "pin.delivered").unwrap().0, FAIL);
    assert!(
        evidence(&rows, "T10")["notCheckedHere"]["invocation"]
            .as_str()
            .is_some_and(|why| why.contains("bootstrap（.agents/harness/bin/bootstrap）が無い"))
    );
}
