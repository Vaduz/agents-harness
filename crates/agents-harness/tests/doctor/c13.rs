//! C13: the steps that the plan contains.

use super::support::*;
use crate::common::*;

#[test]
fn c13_plan_contains_declared_steps() {
    // Passing example: a declared step is in the plan, and each cell lists its conditions as passing: the step is declared, the
    // cell with nothing to check, the plan is built, and one condition for the step. The document lists the same ones.
    // Failing example: with `steps` empty every cell is missing, for the reason that no step is declared, and there is no condition
    // for a step.
    let rows = templated_rows("doctor-c13", &[], |body| uncomment(&body, "steps = []", STEPS));
    assert_eq!(cells(&rows, "C13"), [PASS, PASS, PASS], "{}", evidence(&rows, "C13"));
    assert_eq!(strings(&evidence(&rows, "C13")["inPlan"]), ["own"]);
    let all: Vec<(String, String, String)> = conditions_of(&rows, "C13");
    let want = [
        ("configured", "steps.declared"),
        ("installed", "installed.fixed"),
        ("invocation", "plan.built"),
        ("invocation", "own.in_plan"),
    ];
    assert_eq!(
        all.iter()
            .map(|(c, id, r)| (c.as_str(), id.as_str(), r.as_str()))
            .collect::<Vec<_>>(),
        want.iter().map(|(c, id)| (*c, *id, PASS)).collect::<Vec<_>>()
    );
    assert_listed_conditions("C13", &rows, None);
    let rows = templated_rows("doctor-c13-empty", &[], |body| body);
    assert_eq!(cells(&rows, "C13"), [MISSING, MISSING, MISSING]);
    assert_eq!(state(&rows, "C13"), "missing");
    let ids: Vec<String> = conditions_of(&rows, "C13").into_iter().map(|(_, id, _)| id).collect();
    assert_eq!(ids, ["steps.declared", "installed.fixed", "plan.built"]);
    assert!(
        conditions_of(&rows, "C13")
            .iter()
            .all(|(_, _, result)| result == MISSING),
        "{:?}",
        conditions_of(&rows, "C13")
    );
    assert!(
        condition(&rows, "C13", "steps.declared")
            .unwrap()
            .1
            .contains("step が 1 つも宣言されていない")
    );
}

#[test]
fn c13_conditions_are_shown_by_v_in_the_display_language() {
    // `-v` lists the conditions of C13 under the cells: the sentence for a step carries the step, and the cell with nothing to check
    // says so, in Japanese and in English. Failing example: without `-v` neither sentence is shown.
    let scratch = Scratch::new("doctor-c13-verbose");
    let body = uncomment(&template(&scratch), "steps = []", STEPS);
    let root = git_tree(&scratch, &[(CONFIG, body.as_str())]);
    let run = |args: &[&str], lang: &str| text(&run_isolated(&root, args, &[(LANG_ENV, lang.to_string())]).stdout);
    let plain = run(&["doctor", "--local"], "ja");
    assert!(!plain.contains("が計画の lane に載っている"), "{plain}");
    let ja = run(&["doctor", "-v", "--local"], "ja");
    assert!(ja.contains("✓ step own が計画の lane に載っている"), "{ja}");
    assert!(ja.contains("✓ この観点で確認するものは無い（常に pass）"), "{ja}");
    let en = run(&["doctor", "-v", "--local"], "en");
    assert!(en.contains("✓ step own is in a lane of the plan"), "{en}");
    assert!(en.contains("✓ nothing is checked in this aspect (always pass)"), "{en}");
    assert!(!en.contains("が計画の lane に載っている"), "{en}");
}

#[test]
fn c13_lists_a_condition_for_each_step_in_the_order_of_the_settings() {
    // Each step has its own condition, in the order the settings give (not sorted), and a step written twice has one. Failing
    // example: the same settings sorted would put `alpha` first.
    let steps = "steps = [{ id = \"zed\", cmd = \"true\", lane = \"static\" }, { id = \"alpha\", cmd = \"true\", lane = \"static\" }]";
    let rows = templated_rows("doctor-c13-order", &[], |body| uncomment(&body, "steps = []", steps));
    let ids: Vec<String> = conditions_of(&rows, "C13")
        .into_iter()
        .filter(|(cell, _, _)| cell == "invocation")
        .map(|(_, id, _)| id)
        .collect();
    assert_eq!(ids, ["plan.built", "zed.in_plan", "alpha.in_plan"]);
}
