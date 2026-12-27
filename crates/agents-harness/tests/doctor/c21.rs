//! C21 The document checker.

use super::support::*;
use crate::common::*;

// C21: if a table of contents exists, run the document checker. If there is none, missing as not configured.
#[test]
fn c21_docs_checker() {
    let scratch = Scratch::new("doctor-c21");
    let rows = doctor(&git_tree(&scratch, &[("AGENTS.md", "# 目次\n")]));
    assert_eq!(cells(&rows, "C21"), [PASS, PASS, PASS], "{}", evidence(&rows, "C21"));
    // Failing example: the link target of the table of contents does not exist.
    let broken = Scratch::new("doctor-c21-broken");
    let rows = doctor(&git_tree(
        &broken,
        &[("AGENTS.md", "# 目次\n\n- [無い文書](./missing.md#無い節)\n")],
    ));
    assert_eq!(cell(&rows, "C21", "invocation"), FAIL, "{}", evidence(&rows, "C21"));
    let none = Scratch::new("doctor-c21-none");
    let rows = doctor(&git_tree(&none, &[("README.md", "# probe\n")]));
    assert_eq!(cells(&rows, "C21"), [MISSING, MISSING, MISSING]);
    assert_eq!(state(&rows, "C21"), "missing");
}

// The conditions of C21. Passing example: a clone with an index lists the fixed condition of each of the settings and installed
// cells and the exit code of `harness docs` as passing, and the document lists the same ones. Failing example: a broken link fails
// only the exit code (the two fixed conditions stay passing); a clone with no index file has the three conditions missing with the
// reason that the index is not set.
#[test]
fn c21_lists_the_conditions_of_its_cells() {
    let scratch = Scratch::new("doctor-c21-conds");
    let rows = doctor(&git_tree(&scratch, &[("AGENTS.md", "# 目次\n")]));
    let ids: Vec<(String, String)> = conditions_of(&rows, "C21")
        .into_iter()
        .map(|(cell, id, result)| {
            assert_eq!(result, PASS, "{id}");
            (cell, id)
        })
        .collect();
    let want = [
        ("configured", "configured.fixed"),
        ("installed", "installed.fixed"),
        ("invocation", "docs.exit_zero"),
    ];
    assert_eq!(ids, want.map(|(c, id)| (c.to_string(), id.to_string())));
    assert_listed_conditions("C21", &rows, None);

    let broken = Scratch::new("doctor-c21-conds-broken");
    let rows = doctor(&git_tree(
        &broken,
        &[("AGENTS.md", "# 目次\n\n- [無い文書](./missing.md#無い節)\n")],
    ));
    assert_eq!(condition(&rows, "C21", "docs.exit_zero").unwrap().0, FAIL);
    assert_eq!(condition(&rows, "C21", "configured.fixed").unwrap().0, PASS);
    assert_eq!(condition(&rows, "C21", "installed.fixed").unwrap().0, PASS);
    assert_eq!(cells(&rows, "C21"), [PASS, PASS, FAIL]);

    let none = Scratch::new("doctor-c21-conds-none");
    let rows = doctor(&git_tree(&none, &[("README.md", "# probe\n")]));
    for id in ["configured.fixed", "installed.fixed", "docs.exit_zero"] {
        let (result, reason) = condition(&rows, "C21", id).unwrap();
        assert_eq!(result, MISSING, "{id}");
        assert!(reason.contains("[docs] index"), "{id}: {reason}");
    }
}
