//! C05: the probes of the hook, which ignore the merge state.

use std::fs;

use super::support::*;
use crate::common::*;

#[test]
fn c05_probes_ignore_merge_state() {
    // A clone in the harness form (decided by the guard of the executable running doctor).
    let scratch = Scratch::new("doctor-c05");
    let root = harness_tree(&scratch, &[]);
    assert_eq!(cells(&doctor(&root), "C05"), [PASS, PASS, PASS]);
    // Even a clone in the middle of a merge does not fail, because the decision is made in a temporary clone.
    fs::write(root.join(".git/MERGE_HEAD"), format!("{}\n", "0".repeat(40))).unwrap();
    let rows = doctor(&root);
    assert_eq!(cells(&rows, "C05"), [PASS, PASS, PASS], "{}", evidence(&rows, "C05"));
}

/// The setting is on and there is no list to compare with: a note on an item that passes, not a defect.
#[test]
fn c05_says_when_no_name_can_be_compared() {
    let scratch = Scratch::new("doctor-c05-names");
    let setting = "[guard]\nprivate_names = true\n";
    let root = harness_tree(&scratch, &[(".config/agent-harness.toml", setting)]);
    fs::write(scratch.path.join("empty"), "# no name yet\n").unwrap();
    fs::write(scratch.path.join("listed"), "made-up-name\n").unwrap();
    let note = |list: &str| {
        let env = [(
            "AGENTS_HARNESS_PRIVATE_NAMES",
            scratch.path.join(list).display().to_string(),
        )];
        let done = run_isolated(&root, &["doctor", "--json"], &env);
        let rows = rows_of(&done);
        assert_t03_passes(&rows);
        assert_eq!(cells(&rows, "C05"), [PASS, PASS, PASS]);
        rows["C05"]["remediation"].as_str().unwrap_or_default().to_string()
    };
    assert!(note("empty").contains("private_names"), "{}", note("empty"));
    assert!(note("absent").contains("absent"), "{}", note("absent"));
    assert_eq!(note("listed"), "");
}
