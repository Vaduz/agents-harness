//! T05 The checkers, the fragment and the table agree.

use super::support::*;
use crate::common::*;
use serde_json::Value;

#[test]
fn t05_follows_the_node_places() {
    // A derived clone is out of scope.
    let scratch = Scratch::new("doctor-t05-derived");
    let rows = doctor(&git_tree(&scratch, &[("README.md", "# probe\n")]));
    assert_eq!(cells(&rows, "T05"), [UNCHECKED, UNCHECKED, UNCHECKED]);
    assert_eq!(state(&rows, "T05"), "skipped");
    // A clone in the harness form with all the Node locations removed is skipped (the language guard).
    let gone = Scratch::new("doctor-t05-gone");
    let rows = doctor(&harness_tree(&gone, &[]));
    assert_eq!(
        cells(&rows, "T05"),
        [UNCHECKED, UNCHECKED, UNCHECKED],
        "{}",
        evidence(&rows, "T05")
    );
    assert_eq!(state(&rows, "T05"), "skipped");
    // Failing example: only some exist (leftovers from removal).
    let part = Scratch::new("doctor-t05-part");
    let rows = doctor(&harness_tree(
        &part,
        &[("src/agents_harness/code/check-exports.ts", "export {};\n")],
    ));
    assert_eq!(cells(&rows, "T05"), [FAIL, FAIL, FAIL]);
    assert_eq!(state(&rows, "T05"), "defect");
    assert!(strings(&evidence(&rows, "T05")["missingPlaces"]).contains(&"src/agents_harness/deps/".to_string()));
}

fn t05_remediation(rows: &Rows) -> String {
    rows["T05"]["remediation"].to_string()
}

#[test]
fn t05_passes_when_the_checkers_the_fragment_and_the_table_agree_and_names_each_disagreement() {
    // Passing example: every checker exists, the fragment declares a script calling each subcommand, and the table points at the checker.
    let rows = t05_rows("doctor-t05-agree", |_| {});
    assert_eq!(cells(&rows, "T05"), [PASS, PASS, PASS], "{}", rows["T05"]);
    assert_eq!(evidence(&rows, "T05")["checks"]["cycles"]["file"], Value::Bool(true));
    // Failing example: the fragment lacks a script for a checker.
    let rows = t05_rows("doctor-t05-undeclared", |files| {
        for (rel, body) in files.iter_mut() {
            if rel.ends_with("package.fragment.json") {
                *body = body.replace("\"check:cycles\"", "\"check:other\"");
            }
        }
    });
    assert_eq!(cells(&rows, "T05"), [PASS, FAIL, FAIL]);
    assert!(t05_remediation(&rows).contains("check:cycles"), "{}", rows["T05"]);
    assert_eq!(evidence(&rows, "T05")["checks"]["cycles"]["declared"], "");
    // Failing example: the script is declared but calls another subcommand.
    let rows = t05_rows("doctor-t05-wrong-call", |files| {
        for (rel, body) in files.iter_mut() {
            if rel.ends_with("package.fragment.json") {
                *body = body.replace("bootstrap mocks", "bootstrap deps");
            }
        }
    });
    assert_eq!(cells(&rows, "T05"), [PASS, FAIL, FAIL]);
    assert!(t05_remediation(&rows).contains("check:mocks"), "{}", rows["T05"]);
    // Failing example: a checker file is gone while the place around it stays.
    let rows = t05_rows("doctor-t05-no-checker", |files| {
        files.retain(|(rel, _)| !rel.ends_with("code/check-mocks.ts"));
    });
    assert_eq!(cells(&rows, "T05"), [PASS, FAIL, FAIL]);
    assert_eq!(evidence(&rows, "T05")["checks"]["mocks"]["file"], Value::Bool(false));
    assert!(t05_remediation(&rows).contains("check-mocks.ts"), "{}", rows["T05"]);
    // Failing example: a name in `[node] checks` has no checker.
    let rows = t05_rows("doctor-t05-unknown-name", |files| {
        files.push((
            CONFIG.to_string(),
            "[node]\nchecks = [\"exports\", \"bogus\"]\n".to_string(),
        ));
    });
    assert_eq!(cells(&rows, "T05"), [PASS, FAIL, FAIL]);
    assert!(t05_remediation(&rows).contains("bogus"), "{}", rows["T05"]);
    // Failing example: a fragment that is not JSON is reported as unreadable, not as a pass.
    let rows = t05_rows("doctor-t05-unreadable", |files| {
        for (rel, body) in files.iter_mut() {
            if rel.ends_with("package.fragment.json") {
                *body = "{ not json".to_string();
            }
        }
    });
    assert_eq!(cells(&rows, "T05"), [FAIL, FAIL, FAIL]);
    assert_eq!(state(&rows, "T05"), "defect");
    assert!(
        evidence(&rows, "T05")["error"]
            .as_str()
            .is_some_and(|error| !error.is_empty()),
        "{}",
        rows["T05"]
    );
}

#[test]
fn t05_fails_instead_of_skipping_when_node_is_forced_on_without_its_tools() {
    // Passing example (the pair of the existing skipped example): all the places are gone and nothing forces them, so the item is skipped.
    // Failing example: `[node] enabled = true` with every place gone is a defect that names the setting, not a skip.
    let scratch = Scratch::new("doctor-t05-forced");
    let rows = doctor(&harness_tree(&scratch, &[(CONFIG, "[node]\nenabled = true\n")]));
    assert_eq!(cells(&rows, "T05"), [FAIL, FAIL, FAIL], "{}", rows["T05"]);
    assert_eq!(state(&rows, "T05"), "defect");
    assert_eq!(evidence(&rows, "T05")["nodeEnabled"], Value::Bool(true));
    assert!(t05_remediation(&rows).contains("enabled = true"), "{}", rows["T05"]);
}

/// The conditions of an item as (cell, id, result), for the ids that start with `prefix` (all of them for an empty prefix).
fn conditions_with(rows: &Rows, item: &str, prefix: &str) -> Vec<(String, String, String)> {
    conditions_of(rows, item)
        .into_iter()
        .filter(|(_, id, _)| id.starts_with(prefix))
        .collect()
}

/// The conditions of T05 that are not "pass", as (id, result).
fn not_passed_conditions(rows: &Rows) -> Vec<(String, String)> {
    conditions_of(rows, "T05")
        .into_iter()
        .filter(|(_, _, result)| result != PASS)
        .map(|(_, id, result)| (id, result))
        .collect()
}

/// The `.checks.known` conditions of T05, as (id, result).
fn known_conditions(rows: &Rows) -> Vec<(String, String)> {
    conditions_of(rows, "T05")
        .into_iter()
        .filter(|(_, id, _)| id.ends_with(".checks.known"))
        .map(|(_, id, result)| (id, result))
        .collect()
}

/// A clone whose fragment (`package.fragment.json`) is rewritten by `body`.
fn t05_rows_with_fragment(label: &str, body: impl Fn(&str) -> String) -> Rows {
    t05_rows(label, |files| {
        for (rel, text) in files.iter_mut() {
            if rel.ends_with("package.fragment.json") {
                *text = body(text);
            }
        }
    })
}

/// A passing clone has every condition "pass" (2 of the settings, 4 for each of the 4 checkers, the one that repeats the
/// settings, and the one of the invocation cell).
fn assert_every_condition_passes(rows: &Rows) {
    let all = conditions_of(rows, "T05");
    assert!(all.iter().all(|(_, _, result)| result == PASS), "{all:?}");
    assert_eq!(all.len(), 2 + 1 + 16 + 1, "{all:?}");
    for name in ["exports", "cycles", "mocks", "deps"] {
        for kind in ["checker.file", "script.declared", "script.calls", "table.points"] {
            let id = format!("{name}.{kind}");
            assert!(
                all.iter().any(|(cell, have, _)| cell == "installed" && *have == id),
                "{id}"
            );
        }
    }
}

/// One condition for each name: two names make two, an empty list makes none (the pair).
fn assert_a_condition_for_each_name(rows: &Rows) {
    let named = t05_rows("doctor-t05-conditions-named", |files| {
        files.push((
            CONFIG.to_string(),
            "[node]\nchecks = [\"exports\", \"deps\"]\n".to_string(),
        ));
    });
    assert_eq!(
        known_conditions(&named),
        [
            ("exports.checks.known".to_string(), PASS.to_string()),
            ("deps.checks.known".to_string(), PASS.to_string())
        ]
    );
    assert!(known_conditions(rows).is_empty());
}

fn assert_undeclared_script_fails() {
    let undeclared = t05_rows_with_fragment("doctor-t05-conditions-undeclared", |body| {
        body.replace("\"check:cycles\"", "\"check:other\"")
    });
    assert_eq!(
        not_passed_conditions(&undeclared),
        [
            ("cycles.script.declared".to_string(), FAIL.to_string()),
            ("cycles.script.calls".to_string(), UNCHECKED.to_string()),
            ("invocation.same_as_installed".to_string(), FAIL.to_string()),
        ]
    );
    let (_, reason) = condition(&undeclared, "T05", "cycles.script.calls").expect("condition");
    assert!(reason.contains("check:cycles"), "{reason}");
}

fn assert_wrong_call_fails() {
    let wrong = t05_rows_with_fragment("doctor-t05-conditions-wrong-call", |body| {
        body.replace("bootstrap mocks", "bootstrap deps")
    });
    assert_eq!(
        not_passed_conditions(&wrong),
        [
            ("mocks.script.calls".to_string(), FAIL.to_string()),
            ("invocation.same_as_installed".to_string(), FAIL.to_string()),
        ]
    );
    let (_, reason) = condition(&wrong, "T05", "mocks.script.calls").expect("condition");
    assert!(reason.contains("bootstrap deps"), "{reason}");
}

fn assert_missing_checker_file_fails() {
    let no_file = t05_rows("doctor-t05-conditions-no-file", |files| {
        files.retain(|(rel, _)| !rel.ends_with("code/check-mocks.ts"));
    });
    assert_eq!(
        not_passed_conditions(&no_file),
        [
            ("mocks.checker.file".to_string(), FAIL.to_string()),
            ("invocation.same_as_installed".to_string(), FAIL.to_string()),
        ]
    );
}

fn assert_unknown_name_fails() {
    let bogus = t05_rows("doctor-t05-conditions-bogus", |files| {
        files.push((
            CONFIG.to_string(),
            "[node]\nchecks = [\"exports\", \"bogus\"]\n".to_string(),
        ));
    });
    assert_eq!(
        not_passed_conditions(&bogus),
        [
            ("bogus.checks.known".to_string(), FAIL.to_string()),
            ("invocation.same_as_installed".to_string(), FAIL.to_string()),
        ]
    );
}

fn assert_unreadable_fragment_fails() {
    let unreadable = t05_rows_with_fragment("doctor-t05-conditions-unreadable", |_| "{ not json".to_string());
    assert_eq!(
        not_passed_conditions(&unreadable),
        [
            ("fragment.readable".to_string(), FAIL.to_string()),
            ("installed.same_as_configured".to_string(), FAIL.to_string()),
            ("invocation.same_as_installed".to_string(), FAIL.to_string()),
        ]
    );
    assert!(conditions_with(&unreadable, "T05", "exports.").is_empty());
    let (_, reason) = condition(&unreadable, "T05", "fragment.readable").expect("condition");
    assert!(!reason.is_empty());
}

/// Places that are gone fail the first condition, with the places as the reason (the pair of the skipped clone above).
fn assert_gone_places_fail() {
    let scratch = Scratch::new("doctor-t05-conditions-forced");
    let forced = doctor(&harness_tree(&scratch, &[(CONFIG, "[node]\nenabled = true\n")]));
    assert_eq!(cells(&forced, "T05"), [FAIL, FAIL, FAIL]);
    assert_eq!(
        not_passed_conditions(&forced),
        [
            ("places.intact".to_string(), FAIL.to_string()),
            ("installed.same_as_configured".to_string(), FAIL.to_string()),
            ("invocation.same_as_installed".to_string(), FAIL.to_string()),
        ]
    );
    let (_, reason) = condition(&forced, "T05", "places.intact").expect("condition");
    assert!(reason.contains("src/agents_harness/deps/"), "{reason}");
}

// Passing example: a clone where the checkers, the fragment and the table agree has, for each of the 4 checkers, its file,
// its declared script, the call and the table (4 conditions each), the 2 of the settings, the one that repeats the settings
// in the installed cell, and the one of the invocation cell, every one "pass". A name in `[node] checks` adds one
// condition (`<name>.checks.known`). Failing examples: each disagreement makes that one condition "fail" (the call of a script that
// does not exist is "null", for there is no script to read), and the invocation cell, which repeats the installed cell, fails
// with it. A fragment that cannot be read fails the settings and the two cells that repeat it, with the error as the reason;
// the conditions of the checkers are not listed then.
#[test]
fn t05_lists_the_conditions_of_the_checkers_and_names_the_one_that_fails() {
    let rows = t05_rows("doctor-t05-conditions", |_| {});
    assert_every_condition_passes(&rows);
    assert_a_condition_for_each_name(&rows);
    assert_undeclared_script_fails();
    assert_wrong_call_fails();
    assert_missing_checker_file_fails();
    assert_unknown_name_fails();
    assert_unreadable_fragment_fails();
    assert_gone_places_fail();
}
