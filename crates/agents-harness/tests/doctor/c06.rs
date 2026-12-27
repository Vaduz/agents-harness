//! C06: the rules of `[guard]` and the patterns that cannot be read.

use super::support::*;
use crate::common::*;

#[test]
fn c06_rules_and_unreadable_patterns() {
    let filled = "[guard]\nname = \"probe\"\nirreversible_scripts = [\"deploy\"]\n";
    let scratch = Scratch::new("doctor-c06");
    let rows = doctor(&harness_tree(&scratch, &[(CONFIG, filled)]));
    assert_eq!(cells(&rows, "C06"), [PASS, PASS, PASS], "{}", evidence(&rows, "C06"));
    assert!(evidence(&rows, "C06").get("unreadablePatterns").is_none());
    // Failing example: a regular expression that Rust's regex cannot read (lookahead). That rule never matches, so the
    // invocation cell is fail.
    let other = Scratch::new("doctor-c06-pattern");
    let config = format!("{filled}pipeline_name_pattern = \"(?=deploy)\"\n");
    let rows = doctor(&harness_tree(&other, &[(CONFIG, &config)]));
    assert_eq!(cell(&rows, "C06", "invocation"), FAIL);
    assert_eq!(
        evidence(&rows, "C06")["unreadablePatterns"]["pipeline_name_pattern"],
        "(?=deploy)"
    );
    // An empty config is missing as not set up.
    let empty = Scratch::new("doctor-c06-empty");
    let rows = doctor(&git_tree(&empty, &[(CONFIG, "")]));
    assert_eq!(cells(&rows, "C06"), [MISSING, MISSING, MISSING]);
    assert_eq!(state(&rows, "C06"), "missing");
}

#[test]
fn c06_with_no_rule_written_is_missing_by_the_condition_of_each_cell() {
    // An empty `[guard]`: the 3 cells are missing, each by the condition it has for that (the cell that has nothing to check, and the
    // one that asks for the scripts), with where to write as the reason, and no other condition is asked. Passing example: the
    // clone where everything holds has the same conditions of the 2 fixed cells, "pass".
    let scratch = Scratch::new("doctor-c06-empty-conditions");
    let rows = doctor(&git_tree(&scratch, &[(CONFIG, "")]));
    let want = [
        ("configured", "configured.fixed"),
        ("installed", "installed.fixed"),
        ("invocation", "scripts.written"),
    ]
    .map(|(cell, id)| (cell.to_string(), id.to_string(), MISSING.to_string()));
    assert_eq!(conditions_of(&rows, "C06"), want);
    assert!(condition(&rows, "C06", "configured.fixed").unwrap().1.contains(CONFIG));
    let rows = c0_clone("doctor-c06-filled-conditions", C0_GUARD, |_| {});
    for id in ["configured.fixed", "installed.fixed"] {
        assert_eq!(
            condition(&rows, "C06", id).map(|(r, _)| r),
            Some(PASS.to_string()),
            "{id}"
        );
    }
}
