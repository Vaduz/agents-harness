//! C30 The runner of the steps is observed, and the conditions follow the steps and the records.

use super::support::*;
use crate::common::*;

// A clone whose `steps` are set and that has never run its checks (a fresh checkout: log/ is not kept in git) still
// has the invocation cell of C30 decided: doctor starts the runner in a temporary repository and sees its record there.
// A pair: the clone with the steps passes with no remediation and no log of its own; the clone with empty steps is not
// set up (missing).
#[test]
fn c30_is_observed_in_a_temporary_repository_not_in_the_history_of_the_clone() {
    let scratch = Scratch::new("doctor-c30-probe");
    let body = uncomment(&template(&scratch), "steps = []", STEPS);
    let root = git_tree(&scratch, &[(CONFIG, body.as_str())]);
    assert!(!root.join("log/test").exists(), "this clone has never run the checks");
    let rows = doctor(&root);
    assert_eq!(cells(&rows, "C30"), [PASS, PASS, PASS], "{}", evidence(&rows, "C30"));
    assert_eq!(state(&rows, "C30"), "implemented");
    assert_eq!(cell(&rows, "C30", "remediation"), "");
    assert_eq!(evidence(&rows, "C30")["probe"]["lines"], 1);
    assert!(!root.join("log/test").exists(), "doctor wrote a record into the clone");
    let rows = templated_rows("doctor-c30-empty", &[], |body| body);
    assert_eq!(cells(&rows, "C30"), [MISSING, MISSING, MISSING]);
}

#[test]
fn c30_conditions_follow_the_steps_and_the_records() {
    // Passing example: a clone with `steps` set has the one condition of each cell, all "pass" (the invocation cell has the
    // condition of the probe, not the one that copies the settings cell). Failing example (the pair): a clone with empty `steps`
    // and no record has the settings condition "missing" with its reason, the installed condition and the one of the invocation
    // cell that copy it "missing", and no condition of the probe.
    let scratch = Scratch::new("doctor-c30-conditions");
    let body = uncomment(&template(&scratch), "steps = []", STEPS);
    let rows = doctor(&git_tree(&scratch, &[(CONFIG, body.as_str())]));
    assert_eq!(cells(&rows, "C30"), [PASS, PASS, PASS], "{}", evidence(&rows, "C30"));
    assert_listed_conditions("C30", &rows, None);
    let got = conditions_of(&rows, "C30");
    assert_eq!(
        got,
        [
            ("configured", "set_up", PASS),
            ("installed", "installed.same_as_configured", PASS),
            ("invocation", "probe.records", PASS)
        ]
        .map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string()))
    );
    let rows = templated_rows("doctor-c30-conditions-empty", &[], |body| body);
    assert_eq!(cells(&rows, "C30"), [MISSING, MISSING, MISSING]);
    assert_eq!(
        cell_ids(&rows, "C30", "invocation"),
        ["invocation.same_as_configured"],
        "{:?}",
        conditions_of(&rows, "C30")
    );
    let (result, reason) = condition(&rows, "C30", "set_up").expect("set_up");
    assert_eq!(result, MISSING);
    assert!(reason.contains("まだ 1 度も回していない"), "{reason}");
    assert_eq!(ids_with(&rows, "C30", MISSING).len(), 3);
}
