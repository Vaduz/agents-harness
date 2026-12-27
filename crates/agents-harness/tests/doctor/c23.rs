//! C23 The ADR numbers.

use super::support::*;
use crate::common::*;

// C23: duplicate ADR numbers, and whether each can be reached from the index. missing if docs/adr/ does not exist (the
// seed was removed).
#[test]
fn c23_adr_numbers() {
    let readme = "# ADR\n\n- 0001-a.md\n- 0001-b.md\n";
    let scratch = Scratch::new("doctor-c23");
    let rows = doctor(&git_tree(
        &scratch,
        &[("docs/adr/README.md", readme), ("docs/adr/0001-a.md", "# a\n")],
    ));
    assert_eq!(cells(&rows, "C23"), [PASS, PASS, PASS], "{}", evidence(&rows, "C23"));
    // Failing example: numbers are duplicated.
    let dup = Scratch::new("doctor-c23-dup");
    let rows = doctor(&git_tree(
        &dup,
        &[
            ("docs/adr/README.md", readme),
            ("docs/adr/0001-a.md", "# a\n"),
            ("docs/adr/0001-b.md", "# b\n"),
        ],
    ));
    assert_eq!(cell(&rows, "C23", "invocation"), FAIL);
    assert_eq!(
        strings(&evidence(&rows, "C23")["duplicates"]["0001"]),
        ["0001-a.md", "0001-b.md"]
    );
    let none = Scratch::new("doctor-c23-none");
    let rows = doctor(&git_tree(&none, &[("README.md", "# probe\n")]));
    assert_eq!(cells(&rows, "C23"), [MISSING, MISSING, MISSING]);
    assert_eq!(state(&rows, "C23"), "missing");
}

// The conditions of C23. Passing example: a clone with unique numbers, an index that names every file and a working `adr-next --list`
// lists the five conditions as passing, and the document lists the same ones. Failing examples, each dropping one condition: a
// duplicated number fails only `numbers.unique` (the reason names the number); a file the index does not name fails only
// `index.listed` (the reason names the file); a clone with no `docs/adr/` has all five missing with the reason.
#[test]
fn c23_lists_the_conditions_of_its_cells() {
    let readme = "# ADR\n\n- 0001-a.md\n";
    let scratch = Scratch::new("doctor-c23-conds");
    let rows = doctor(&git_tree(
        &scratch,
        &[("docs/adr/README.md", readme), ("docs/adr/0001-a.md", "# a\n")],
    ));
    let ids: Vec<(String, String)> = conditions_of(&rows, "C23")
        .into_iter()
        .map(|(cell, id, result)| {
            assert_eq!(result, PASS, "{id}");
            (cell, id)
        })
        .collect();
    let want = [
        ("configured", "configured.fixed"),
        ("installed", "installed.fixed"),
        ("invocation", "numbers.unique"),
        ("invocation", "index.listed"),
        ("invocation", "adr_next.list"),
    ];
    assert_eq!(ids, want.map(|(c, id)| (c.to_string(), id.to_string())));
    assert_listed_conditions("C23", &rows, None);

    let dup = Scratch::new("doctor-c23-conds-dup");
    let rows = doctor(&git_tree(
        &dup,
        &[
            ("docs/adr/README.md", "# ADR\n\n- 0001-a.md\n- 0001-b.md\n"),
            ("docs/adr/0001-a.md", "# a\n"),
            ("docs/adr/0001-b.md", "# b\n"),
        ],
    ));
    let (result, reason) = condition(&rows, "C23", "numbers.unique").unwrap();
    assert_eq!((result.as_str(), reason.as_str()), (FAIL, "0001"));
    assert_eq!(condition(&rows, "C23", "index.listed").unwrap().0, PASS);
    assert_eq!(condition(&rows, "C23", "adr_next.list").unwrap().0, PASS);
    assert_eq!(cells(&rows, "C23"), [PASS, PASS, FAIL]);

    let unindexed = Scratch::new("doctor-c23-conds-unindexed");
    let rows = doctor(&git_tree(
        &unindexed,
        &[
            ("docs/adr/README.md", readme),
            ("docs/adr/0001-a.md", "# a\n"),
            ("docs/adr/0002-b.md", "# b\n"),
        ],
    ));
    let (result, reason) = condition(&rows, "C23", "index.listed").unwrap();
    assert_eq!((result.as_str(), reason.as_str()), (FAIL, "0002-b.md"));
    assert_eq!(condition(&rows, "C23", "numbers.unique").unwrap().0, PASS);

    let none = Scratch::new("doctor-c23-conds-none");
    let rows = doctor(&git_tree(&none, &[("README.md", "# probe\n")]));
    let all = conditions_of(&rows, "C23");
    assert_eq!(all.len(), 5);
    for (_, id, result) in all {
        assert_eq!(result, MISSING, "{id}");
        assert!(condition(&rows, "C23", &id).unwrap().1.contains("docs/adr/"), "{id}");
    }
}

// C23 reads the place of the ADRs from `[docs] adr_dir` (it used to look only at `docs/adr/`), and counts as ADRs the files whose
// name is an ADR's (4 digits and `-` at the start of a `.md` name; the same rule as `adr-next` and the check of `harness docs`).
// Failing examples: a duplicated number in the written place fails `numbers.unique`; without `adr_dir` the same files are missing
// (there is no `docs/adr/`). Passing examples: two files with a 2-digit or a 5-digit head are not ADRs, so they do not duplicate
// a number.
#[test]
fn c23_reads_the_configured_adr_dir_and_the_adr_file_name_rule() {
    let files = [
        ("notes/adr/README.md", "# ADR\n\n- 0001-a.md\n- 0001-b.md\n"),
        ("notes/adr/0001-a.md", "# a\n"),
        ("notes/adr/0001-b.md", "# b\n"),
    ];
    let mut configured: Vec<(&str, &str)> = files.to_vec();
    configured.push((".config/agent-harness.toml", "[docs]\nadr_dir = \"notes/adr\"\n"));
    let scratch = Scratch::new("doctor-c23-adr-dir");
    let rows = doctor(&git_tree(&scratch, &configured));
    assert_eq!(cell(&rows, "C23", "invocation"), FAIL, "{}", evidence(&rows, "C23"));
    assert_eq!(
        strings(&evidence(&rows, "C23")["duplicates"]["0001"]),
        ["0001-a.md", "0001-b.md"]
    );
    let unconfigured = Scratch::new("doctor-c23-adr-dir-unset");
    let rows = doctor(&git_tree(&unconfigured, &files));
    assert_eq!(cells(&rows, "C23"), [MISSING, MISSING, MISSING]);

    let odd = Scratch::new("doctor-c23-odd-names");
    let rows = doctor(&git_tree(
        &odd,
        &[
            ("docs/adr/README.md", "# ADR\n"),
            ("docs/adr/12-a.md", "# a\n"),
            ("docs/adr/12-b.md", "# b\n"),
            ("docs/adr/01245-a.md", "# a\n"),
            ("docs/adr/01245-b.md", "# b\n"),
        ],
    ));
    assert_eq!(cells(&rows, "C23"), [PASS, PASS, PASS], "{}", evidence(&rows, "C23"));
}

// When the written place of the ADRs is not in the clone, C23 names that place, not `docs/adr/` (even when `docs/adr/` exists), in the
// reason of every condition. Pair: without `adr_dir`, the same clone without `docs/adr/` names `docs/adr/`. C23 also reads the index
// from `[docs] adr_index`: an index that is written elsewhere and names the files passes `index.listed`; with no `adr_index`, the
// `README.md` in the place does not name them and fails.
#[test]
fn c23_names_the_place_it_read_and_reads_the_configured_index() {
    let scratch = Scratch::new("doctor-c23-place-absent");
    let rows = doctor(&git_tree(
        &scratch,
        &[
            (".config/agent-harness.toml", "[docs]\nadr_dir = \"notes/adr\"\n"),
            ("docs/adr/README.md", "# ADR\n\n- 0001-a.md\n"),
            ("docs/adr/0001-a.md", "# a\n"),
        ],
    ));
    assert_eq!(cells(&rows, "C23"), [MISSING, MISSING, MISSING]);
    let reason = condition(&rows, "C23", "numbers.unique").unwrap().1;
    assert!(reason.contains("notes/adr/"), "{reason}");
    assert!(!reason.contains("docs/adr/"), "{reason}");
    let none = Scratch::new("doctor-c23-place-absent-default");
    let rows = doctor(&git_tree(&none, &[("README.md", "# probe\n")]));
    assert!(
        condition(&rows, "C23", "numbers.unique")
            .unwrap()
            .1
            .contains("docs/adr/")
    );

    let files = [
        ("docs/adr/README.md", "# ADR\n"),
        ("docs/adr/0001-a.md", "# a\n"),
        ("notes/INDEX.md", "# ADR\n\n- 0001-a.md\n"),
    ];
    let mut configured: Vec<(&str, &str)> = files.to_vec();
    configured.push((".config/agent-harness.toml", "[docs]\nadr_index = \"notes/INDEX.md\"\n"));
    let indexed = Scratch::new("doctor-c23-index-configured");
    let rows = doctor(&git_tree(&indexed, &configured));
    assert_eq!(condition(&rows, "C23", "index.listed").unwrap().0, PASS);
    let unconfigured = Scratch::new("doctor-c23-index-default");
    let rows = doctor(&git_tree(&unconfigured, &files));
    let (result, reason) = condition(&rows, "C23", "index.listed").unwrap();
    assert_eq!((result.as_str(), reason.as_str()), (FAIL, "0001-a.md"));
}
