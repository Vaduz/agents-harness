//! State of an item and the exit code.

use super::support::*;
use crate::common::*;

/// The set of the states the items of a run are in.
fn states_of(rows: &Rows) -> std::collections::BTreeSet<String> {
    rows.keys().map(|id| state(rows, id)).collect()
}

// The exit code is 1 only when an item is a defect or partial. A clone whose items are implemented, missing, disabled
// and skipped (a pair of the same clone with the tools C31 declares reported as installed) exits 0, however many items are
// missing; a partial item (the tools are not installed) makes it 1, and so does a defect (T02 reads a key that does not
// exist); each makes it 1 alone, so the failing item is the one named.
#[test]
fn exit_code_is_1_only_for_a_defect_or_a_partial_item() {
    let Some(mise) = ClosedMise::new("doctor-exit-code") else {
        eprintln!("no mise, so the exit code set is not run");
        return;
    };
    let clean = CleanTree::new(&mise, CLEAN_CONFIG);
    // Passing example: implemented, missing and skipped items only (12 items are missing, 10 are skipped).
    let (rows, code) = clean.rows();
    assert_eq!(failing_items(&rows), Vec::<String>::new());
    assert_eq!(code, 0, "{:?}", states_of(&rows));
    assert_eq!(
        states_of(&rows),
        ["implemented", "missing", "skipped"].map(String::from).into()
    );
    // Passing example: disabled joins them (the checks before commit are turned off), and the exit code stays 0.
    clean.settings(&format!("{CLEAN_CONFIG}\n[git.pre_commit]\nenabled = false\n"));
    let (rows, code) = clean.rows();
    assert_eq!(code, 0, "{:?}", failing_items(&rows));
    assert_eq!(
        ["C12", "C13", "C30"].map(|id| state(&rows, id)),
        ["disabled", "disabled", "disabled"]
    );
    assert!(states_of(&rows).contains("disabled"));
    // Failing example: a partial item. The same clone on the PATH where mise says that the declared tools are not
    // installed has C31 (and only the items that depend on the tools) partial, and exits 1.
    clean.settings(CLEAN_CONFIG);
    let (rows, code) = clean.rows_without_the_tools();
    assert_eq!(state(&rows, "C31"), "partial", "{}", evidence(&rows, "C31"));
    assert_eq!(cells(&rows, "C31"), [PASS, MISSING, PASS]);
    assert!(failing_items(&rows).iter().all(|id| rows[id]["state"] == "partial"));
    assert_eq!(code, 1);
    // Failing example: a defect. A key that does not exist makes T02 fail, and the exit code is 1 (the tools are reported
    // as installed again, so T02 is the only item).
    clean.settings(&format!("{CLEAN_CONFIG}\n[docs]\nno_such_key = 1\n"));
    let (rows, code) = clean.rows();
    assert_eq!(failing_items(&rows), ["T02"]);
    assert_eq!(state(&rows, "T02"), "defect");
    assert_eq!(code, 1);
}

// A skipped item has no row in the output for people unless `-v` is given (the summary says how many are left out); with
// `-v` it is there, in its place in the tree, with the mark `—`, the word skipped and the reason. `--json` always has all
// 50 items, with or without `-v`, and a skipped item there has null cells and `state` skipped. An item that is not
// skipped is shown either way.
#[test]
fn skipped_rows_are_shown_only_with_v_and_json_has_every_item() {
    let Some(mise) = ClosedMise::new("doctor-verbose") else {
        eprintln!("no mise, so the -v set is not run");
        return;
    };
    let clean = CleanTree::new(&mise, CLEAN_CONFIG);
    let plain = text(&clean.run(&["doctor"]).stdout);
    let verbose = text(&clean.run(&["doctor", "-v"]).stdout);
    let (rows, _) = clean.rows();
    let skipped: Vec<&String> = rows.keys().filter(|id| rows[*id]["state"] == "skipped").collect();
    assert!(skipped.len() >= 4, "{skipped:?}");
    // The id of an item is the third word of its row (after the mark and the word of the severity).
    let shown = |output: &str, id: &str| output.lines().any(|line| line.split_whitespace().nth(2) == Some(id));
    for id in &skipped {
        assert!(!shown(&plain, id), "skipped {id} was printed without -v");
        assert!(shown(&verbose, id), "skipped {id} is not printed with -v");
        let line = verbose
            .lines()
            .find(|line| line.split_whitespace().nth(2) == Some(id.as_str()))
            .expect("row");
        assert!(
            line.trim_start().starts_with('—') && line.contains("[skipped: "),
            "{line}"
        );
    }
    // The reason is in the brackets of the row itself, with no line of its own under it (a failing example: a line that
    // starts with the heading of the reason), and the summary of the default output says how many rows are left out.
    assert!(verbose.contains("[skipped: auto: package.json が無い]"), "{verbose}");
    assert!(
        !verbose.lines().any(|line| line.trim_start().starts_with("理由")),
        "{verbose}"
    );
    assert!(
        plain.contains(&format!(
            "skipped の {} 項目は出力していない（-v で理由と一緒に出力する）",
            skipped.len()
        )),
        "{plain}"
    );
    assert!(!verbose.contains("項目は出力していない"), "{verbose}");
    // The items that are not skipped are shown either way.
    for id in rows.keys().filter(|id| rows[*id]["state"] != "skipped") {
        assert!(shown(&plain, id) && shown(&verbose, id), "{id}");
    }
    // `--json` has all 50 items, with or without `-v`, and `-v` does not change them.
    let with_v = rows_of(&clean.run(&["doctor", "--json", "-v"]));
    assert_eq!(rows.len(), 50);
    assert_eq!(with_v.len(), 50);
    assert_eq!(rows.keys().collect::<Vec<_>>(), with_v.keys().collect::<Vec<_>>());
    for id in &skipped {
        assert_eq!(cells(&with_v, id), [UNCHECKED, UNCHECKED, UNCHECKED], "{id}");
        assert_eq!(state(&with_v, id), "skipped");
        assert!(
            evidence(&with_v, id)["reason"]
                .as_str()
                .is_some_and(|why| !why.is_empty()),
            "{id}"
        );
    }
}

// skipped: the repository kind or the language guard takes the item out of the scope, and no cell is checked (null) with
// the reason in `evidence.reason`. Failing example: T13 in a harness clone (it is the source of the delivery) and C16 in a
// clone with no package.json. Passing example: the same items in a derived clone and in a clone that has package.json
// with the checks written, which are checked.
#[test]
fn state_skipped_when_the_kind_or_the_language_takes_the_item_out() {
    let scratch = Scratch::new("doctor-state-skipped");
    let rows = doctor(&harness_tree(&scratch, &[]));
    assert_eq!(state(&rows, "T13"), "skipped");
    assert_eq!(cells(&rows, "T13"), [UNCHECKED, UNCHECKED, UNCHECKED]);
    assert!(
        evidence(&rows, "T13")["reason"]
            .as_str()
            .is_some_and(|why| !why.is_empty())
    );
    let other = Scratch::new("doctor-state-not-skipped");
    let rows = doctor(&git_tree(&other, &[("README.md", "# probe\n")]));
    assert_ne!(state(&rows, "T13"), "skipped");
    assert_ne!(cell(&rows, "T13", "configured"), UNCHECKED);
    let rows = node_rows(None);
    assert_eq!(state(&rows, "C16"), "skipped");
    assert!(
        evidence(&rows, "C16")["reason"]
            .as_str()
            .is_some_and(|why| !why.is_empty())
    );
    let rows = node_rows(Some("[\"exports\"]"));
    assert_ne!(state(&rows, "C16"), "skipped");
}

// disabled: a setting turned the item off, and it is shown (the cells are null, the reason in `evidence.reason`). Failing
// example: `[git.pre_commit] enabled = false` turns off C12, C13 and C30 together. Passing example: the clone without that
// setting has the 3 items missing (not disabled), because nothing is set up yet.
#[test]
fn state_disabled_when_a_setting_turns_the_item_off() {
    let off = Scratch::new("doctor-state-disabled");
    let rows = doctor(&git_tree(
        &off,
        &[
            ("README.md", "# probe\n"),
            (CONFIG, "[git.pre_commit]\nenabled = false\n"),
        ],
    ));
    for id in ["C12", "C13", "C30"] {
        assert_eq!(state(&rows, id), "disabled", "{id}");
        assert_eq!(cells(&rows, id), [UNCHECKED, UNCHECKED, UNCHECKED], "{id}");
        assert!(
            evidence(&rows, id)["reason"]
                .as_str()
                .is_some_and(|why| !why.is_empty()),
            "{id}"
        );
    }
    let on = Scratch::new("doctor-state-not-disabled");
    let rows = doctor(&git_tree(&on, &[("README.md", "# probe\n"), (CONFIG, "")]));
    for id in ["C12", "C13", "C30"] {
        assert_eq!(state(&rows, id), "missing", "{id}");
    }
}

// missing: no checked cell passes, because nothing is set up. Passing example (implemented): the same item once it is
// set up. Failing example: C06 with an empty `[guard]`, and C13 with no steps. Passing example: C06 with the rules filled
// (the harness clone launches the guard of the running executable), and C13 with a step in the plan.
#[test]
fn state_missing_until_the_item_is_set_up_and_implemented_after() {
    let empty = Scratch::new("doctor-state-missing");
    let rows = doctor(&git_tree(&empty, &[(CONFIG, "")]));
    assert_eq!(state(&rows, "C06"), "missing");
    assert_eq!(cells(&rows, "C06"), [MISSING, MISSING, MISSING]);
    assert!(!cell(&rows, "C06", "remediation").is_empty());
    let filled = "[guard]\nname = \"probe\"\nirreversible_scripts = [\"deploy\"]\n";
    let set_up = Scratch::new("doctor-state-implemented");
    let rows = doctor(&harness_tree(&set_up, &[(CONFIG, filled)]));
    assert_eq!(state(&rows, "C06"), "implemented", "{}", evidence(&rows, "C06"));
    let rows = templated_rows("doctor-state-c13-empty", &[], |body| body);
    assert_eq!(state(&rows, "C13"), "missing");
    let rows = templated_rows("doctor-state-c13-steps", &[], |body| {
        uncomment(&body, "steps = []", STEPS)
    });
    assert_eq!(state(&rows, "C13"), "implemented", "{}", evidence(&rows, "C13"));
}
