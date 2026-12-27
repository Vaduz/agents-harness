//! T06 and T07 run the checkers of doc.

use super::support::*;
use crate::common::*;

// T06 and T07 run the checkers of doc. If [docs] is turned off, disabled; if there is no target
// .md, T06 is skipped.
#[test]
fn t06_t07_run_doc_checkers() {
    let scratch = Scratch::new("doctor-t06");
    let rows = doctor(&git_tree(&scratch, &[("README.md", "# probe\n")]));
    assert_eq!(cells(&rows, "T06"), [PASS, PASS, PASS], "{}", evidence(&rows, "T06"));
    assert_eq!(evidence(&rows, "T06")["targets"], 1);
    assert_eq!(cells(&rows, "T07"), [PASS, PASS, PASS], "{}", evidence(&rows, "T07"));
    // Failing example: unusable markup (a table).
    let table = Scratch::new("doctor-t06-table");
    let rows = doctor(&git_tree(
        &table,
        &[("README.md", "# probe\n\n| a | b |\n|---|---|\n| 1 | 2 |\n")],
    ));
    assert_eq!(cell(&rows, "T06", "invocation"), FAIL, "{}", evidence(&rows, "T06"));
    let off = Scratch::new("doctor-t06-off");
    let rows = doctor(&git_tree(
        &off,
        &[("README.md", "# probe\n"), (CONFIG, "[docs]\nenabled = false\n")],
    ));
    assert_eq!(cells(&rows, "T06"), [UNCHECKED, UNCHECKED, UNCHECKED]);
    assert_eq!(cells(&rows, "T07"), [UNCHECKED, UNCHECKED, UNCHECKED]);
    assert_eq!(state(&rows, "T06"), "disabled");
    assert_eq!(state(&rows, "T07"), "disabled");
    let empty = Scratch::new("doctor-t06-empty");
    let rows = doctor(&git_tree(&empty, &[("notes.txt", "probe\n")]));
    assert_eq!(cells(&rows, "T06"), [UNCHECKED, UNCHECKED, UNCHECKED]);
    assert_eq!(state(&rows, "T06"), "skipped");
}

#[test]
fn t06_and_t07_list_what_they_check_and_the_cells_with_nothing_to_check_stay_pass() {
    // Passing example: a clone with a plain README has, for T06 and T07, the condition of the cell that has nothing to check (the
    // settings and the installed cell, "pass" in the shared sentence) and the one of the invocation cell, every one "pass". Failing
    // examples: a README with a table fails only `markup.exit_zero` of T06 (the cells with nothing to check stay "pass", so the
    // values of the cells are [pass, pass, fail] as before), and the harness repository with no `.md` fails only
    // `claims.counted_docs` of T07.
    let scratch = Scratch::new("doctor-t06-conditions");
    let rows = doctor(&git_tree(&scratch, &[("README.md", "# probe\n")]));
    for (item, want) in [
        ("T06", ["configured.fixed", "installed.fixed", "markup.exit_zero"]),
        ("T07", ["configured.fixed", "installed.fixed", "claims.counted_docs"]),
    ] {
        let got: Vec<(String, String)> = conditions_of(&rows, item)
            .into_iter()
            .map(|(cell, id, result)| {
                assert_eq!(result, PASS, "{item} {cell} {id}");
                (cell, id)
            })
            .collect();
        let cells_of: Vec<&str> = got.iter().map(|(cell, _)| cell.as_str()).collect();
        assert_eq!(cells_of, ["configured", "installed", "invocation"], "{item}");
        let ids: Vec<&str> = got.iter().map(|(_, id)| id.as_str()).collect();
        assert_eq!(ids, want, "{item}");
    }
    let table = Scratch::new("doctor-t06-conditions-table");
    let rows = doctor(&git_tree(
        &table,
        &[("README.md", "# probe\n\n| a | b |\n|---|---|\n| 1 | 2 |\n")],
    ));
    assert_eq!(cells(&rows, "T06"), [PASS, PASS, FAIL]);
    let failed: Vec<String> = conditions_of(&rows, "T06")
        .into_iter()
        .filter(|(_, _, result)| result != PASS)
        .map(|(_, id, _)| id)
        .collect();
    assert_eq!(failed, ["markup.exit_zero"]);
    let harness = Scratch::new("doctor-t07-conditions-none");
    let rows = doctor(&harness_tree(&harness, &[(CONFIG, "[docs]\nenabled = true\n")]));
    let failed: Vec<String> = conditions_of(&rows, "T07")
        .into_iter()
        .filter(|(_, _, result)| result != PASS)
        .map(|(_, id, _)| id)
        .collect();
    assert_eq!(failed, ["claims.counted_docs"]);
    assert_eq!(cells(&rows, "T07"), [PASS, PASS, FAIL]);
}

/// The number of documents the checker itself reports: the leading integer of the summary line T06 keeps in its evidence
/// (`headline`, "<n> docs, ...").
fn checker_docs(rows: &Rows) -> u64 {
    evidence(rows, "T06")["headline"][0]
        .as_str()
        .and_then(|line| line.split_whitespace().next())
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("cannot read the summary line: {}", evidence(rows, "T06")))
}

// T06 counts the targets with the same selection as the checker, so a name that is not ASCII in `[docs.markup_exempt]` takes the
// file out of both counts. Passing example: the exempt `メモ.md` (a file with a table, which the checker would fail) leaves 1 target in
// T06 and in the checker, and T06 passes. Failing example: the same file without the entry makes both 2 and T06 fails. Before the
// two shared one selection, T06 listed the names quoted (`"\343\203..."`) and counted 2 for the exempt case too.
#[test]
fn t06_counts_a_non_ascii_name_as_the_checker_does() {
    const TABLE: &str = "# memo\n\n| a | b |\n|---|---|\n| 1 | 2 |\n";
    let exempt = Scratch::new("doctor-t06-non-ascii-exempt");
    let rows = doctor(&git_tree(
        &exempt,
        &[
            ("README.md", "# probe\n"),
            ("メモ.md", TABLE),
            (CONFIG, "[docs.markup_exempt]\n\"メモ.md\" = \"表を使う理由\"\n"),
        ],
    ));
    assert_eq!(cells(&rows, "T06"), [PASS, PASS, PASS], "{}", evidence(&rows, "T06"));
    assert_eq!(evidence(&rows, "T06")["targets"], 1, "{}", evidence(&rows, "T06"));
    assert_eq!(checker_docs(&rows), 1);

    let listed = Scratch::new("doctor-t06-non-ascii-listed");
    let rows = doctor(&git_tree(&listed, &[("README.md", "# probe\n"), ("メモ.md", TABLE)]));
    assert_eq!(cell(&rows, "T06", "invocation"), FAIL, "{}", evidence(&rows, "T06"));
    assert_eq!(evidence(&rows, "T06")["targets"], 2, "{}", evidence(&rows, "T06"));
    assert_eq!(checker_docs(&rows), 2);
}
