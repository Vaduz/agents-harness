//! The skeleton of the report: the rows of `--json` and the output for people.

use super::support::*;
use crate::common::*;
use serde_json::Value;

// `--json` has only JSON on standard output (the summary goes to standard error), rows are in id order with T first,
// and ids do not repeat. The exit code is 1 only when an item is a defect or partial.
#[test]
fn json_rows_are_sorted_and_exit_code_follows_fail() {
    let scratch = Scratch::new("doctor-json");
    let root = git_tree(&scratch, &[("README.md", "# probe\n")]);
    let done = run_isolated(&root, &["doctor", "--json"], &[]);
    let rows: Vec<Value> = serde_json::from_slice(&done.stdout).expect("standard output is not only JSON");
    let ids: Vec<String> = rows
        .iter()
        .map(|row| row["id"].as_str().unwrap_or("").to_string())
        .collect();
    let mut want = ids.clone();
    want.sort_by(|a, b| (!a.starts_with('T'), a).cmp(&(!b.starts_with('T'), b)));
    assert_eq!(ids, want, "order of the rows");
    let mut unique = ids.clone();
    unique.dedup();
    assert_eq!(unique.len(), ids.len(), "duplicate id");
    // The existing 7 keys keep their order and meaning, and `parent` and `severity` follow them, then `state`, with `conditions`
    // last (every row has it, an empty array for an item that has no conditions yet and for one out of the scope). A
    // child names its parent, a root has a null parent, and every severity is 1 to 4. Every item is there, skipped ones
    // included (50 items), and each cell is "pass", "fail", "missing" or null.
    let keys = [
        "id",
        "configured",
        "installed",
        "invocation",
        "evidence",
        "remediation",
        "refs",
        "parent",
        "severity",
        "state",
        "conditions",
    ];
    assert_eq!(rows.len(), 50, "all items are present");
    for row in &rows {
        for cell in CELLS {
            assert!(
                row[cell].is_null() || ["pass", "fail", "missing"].contains(&row[cell].as_str().unwrap_or("")),
                "{cell} of {}: {}",
                row["id"],
                row[cell]
            );
        }
        assert!(
            ["implemented", "defect", "partial", "missing", "disabled", "skipped"]
                .contains(&row["state"].as_str().unwrap_or("")),
            "state of {}: {}",
            row["id"],
            row["state"]
        );
        for key in keys {
            assert!(row.get(key).is_some(), "{} has no {key}", row["id"]);
        }
        assert!(
            (1..=4).contains(&row["severity"].as_i64().unwrap_or(0)),
            "{}",
            row["id"]
        );
    }
    // `serde_json` sorts the keys, so the order is read from the text (the keys of a row are at an indent of 4).
    let raw = text(&done.stdout);
    let at: Vec<usize> = keys
        .iter()
        .map(|key| raw.find(&format!("\n    \"{key}\":")).unwrap_or(usize::MAX))
        .collect();
    assert!(at.windows(2).all(|pair| pair[0] < pair[1]), "order of the keys: {at:?}");
    let parent_of = |id: &str| rows.iter().find(|row| row["id"] == id).map(|row| row["parent"].clone());
    assert_eq!(parent_of("C05"), Some(Value::String("C04-claude".into())));
    assert_eq!(parent_of("C13"), Some(Value::String("C12".into())));
    assert_eq!(parent_of("C12"), Some(Value::Null));
    assert!(
        text(&done.stderr).contains("項目 "),
        "the summary is not on standard error: {}",
        text(&done.stderr)
    );
    let any_failing = rows
        .iter()
        .any(|row| matches!(row["state"].as_str(), Some("defect" | "partial")));
    // This clone has no version pin, so T13 is a defect (a failing example).
    assert!(any_failing);
    assert_eq!(done.status.code(), Some(1));
    // There is no null cell without a reason and no fail without remediation (T03; rows that are out of scope or not
    // checked also have a reason).
    let by_id = rows_of(&done);
    assert_eq!(cells(&by_id, "T03"), [PASS, PASS, PASS], "{}", evidence(&by_id, "T03"));
}

/// A row of the output for people: an item, its mark, the word of its severity and the indent (in spaces) of the row.
struct Shown {
    id: String,
    mark: String,
    severity: String,
    column: usize,
}

/// An item of `--json`: the id, the id of the parent and the severity.
type Node = (String, Option<String>, i64);

/// Item rows (a mark, the severity word, then the id; the aggregate row of the summary is excluded), with the indent
/// of the row counted in spaces (the depth of the tree; the marks and the words are multi-byte and of different widths,
/// so the column of the id is not compared). The word of the severity is placed between the mark and the id, and the
/// word of a state (implemented, defect, ...) does not come first on a row (it is at the end, in brackets). The
/// mark and the word of each row are kept to be matched with `--json`. A skipped item has no row without `-v`.
fn shown_rows(piped: &str) -> Vec<Shown> {
    let marks = ["✓", "✗", "?", "○", "⊘", "—"];
    let words = ["implemented", "defect", "partial", "missing", "disabled", "skipped"];
    let severity_words = ["必須", "高", "中", "低"];
    piped
        .lines()
        .filter_map(|line| {
            let mut found = line.split_whitespace();
            let head = found.next()?;
            let word = found.next()?;
            let id = found.next()?;
            let is_item = id.starts_with(|c: char| c.is_ascii_uppercase());
            assert!(
                !(is_item && words.contains(&head)),
                "the verdict word came first on the line: {line}"
            );
            (marks.contains(&head) && is_item).then(|| {
                let mark_at = line.find(head).unwrap_or(0);
                let word_at = line[mark_at + head.len()..]
                    .find(word)
                    .map_or(0, |at| at + mark_at + head.len());
                let id_at = line[word_at + word.len()..]
                    .find(id)
                    .map_or(0, |at| at + word_at + word.len());
                assert!(
                    mark_at < word_at && word_at < id_at,
                    "not in the order mark, severity, id: {line}"
                );
                assert!(
                    severity_words.contains(&word),
                    "the severity word is not `必須`, `高`, `中` or `低`: {line}"
                );
                assert!(!line.contains('\u{1b}'), "{line}");
                Shown {
                    id: id.to_string(),
                    mark: head.to_string(),
                    severity: word.to_string(),
                    column: mark_at,
                }
            })
        })
        .collect()
}

/// The rows shown by default: every item but the skipped ones (a child of a skipped item is a root).
fn default_nodes(rows: &[Value]) -> Vec<Node> {
    rows.iter()
        .filter(|row| row["state"] != "skipped")
        .map(|row| {
            (
                row["id"].as_str().unwrap_or("").to_string(),
                row["parent"].as_str().map(str::to_string),
                row["severity"].as_i64().unwrap_or(0),
            )
        })
        .collect()
}

/// The expected order of the ids: a child follows its parent, and among the same parent the heavier severity comes
/// first (then T first, in id order).
fn arrange(nodes: &[Node], parent: Option<&str>, out: &mut Vec<String>) {
    let mut children: Vec<&Node> = nodes
        .iter()
        .filter(|(_, own, _)| match parent {
            Some(_) => own.as_deref() == parent,
            None => own.as_ref().is_none_or(|own| !nodes.iter().any(|(id, _, _)| id == own)),
        })
        .collect();
    children.sort_by_key(|(id, _, severity)| (*severity, !id.starts_with('T'), id.clone()));
    for (id, _, _) in children {
        out.push(id.clone());
        arrange(nodes, Some(id), out);
    }
}

/// The word on each row is the `severity` of that item in `--json` (1 required, 2 high, 3 medium, 4 low). A failing
/// example: a row without the word, or a word that differs from `--json`.
fn assert_severity_words(shown: &[Shown], nodes: &[Node]) {
    for row in shown {
        let (_, _, severity) = nodes
            .iter()
            .find(|(known, _, _)| *known == row.id)
            .expect("the item is in --json");
        let want = ["必須", "高", "中", "低"][usize::try_from(*severity).expect("severity is positive") - 1];
        assert_eq!(row.severity, want, "severity of {}", row.id);
    }
    assert_eq!(shown.len(), nodes.len(), "there is a row without a severity");
}

/// The mark on each row is the one of the `state` in `--json`. A failing example: a mark that differs from the state.
fn assert_state_marks(shown: &[Shown], rows: &[Value]) {
    for row in shown {
        let json = rows
            .iter()
            .find(|json| json["id"] == row.id.as_str())
            .expect("the item is in --json");
        let want = match json["state"].as_str().unwrap_or("") {
            "implemented" => "✓",
            "defect" => "✗",
            "partial" => "?",
            "missing" => "○",
            "disabled" => "⊘",
            other => panic!("a state that must not appear in the default output: {} {other}", row.id),
        };
        assert_eq!(row.mark, want, "mark of {}", row.id);
    }
}

/// A passing example of the tree: the children of C04-claude and C12 are under them. A failing example it rules out:
/// the flat order by id, in which T03 and T12 are last and C05 is not next to C04-claude.
fn assert_tree_indent(shown: &[Shown], piped: &str) {
    let ids: Vec<&str> = shown.iter().map(|row| row.id.as_str()).collect();
    let place = |id: &str| {
        ids.iter()
            .position(|known| *known == id)
            .unwrap_or_else(|| panic!("{id} is missing: {piped}"))
    };
    let column = |id: &str| shown[place(id)].column;
    for (child, parent) in [
        ("C05", "C04-claude"),
        ("C06", "C04-claude"),
        ("C07", "C04-claude"),
        ("C13", "C12"),
    ] {
        assert!(place(parent) < place(child), "{child} comes before {parent}");
        assert!(
            column(child) > column(parent),
            "{child} is not indented deeper than {parent}: {piped}"
        );
    }
    assert_eq!(
        column("C04-codex"),
        column("C04-claude"),
        "C04-codex is a sibling of C04-claude"
    );
    assert!(
        place("C05") < place("C04-codex") && place("C07") < place("T08"),
        "{ids:?}"
    );
    assert_ne!(
        ids.last().copied(),
        Some("T12"),
        "T03 and T12 are not grouped at the end"
    );
}

// Output for people: no color on a pipe or with NO_COLOR, and the content is the same except for the elapsed time. The
// rows are a tree: a child follows its parent and is indented, and among the same parent the heavier severity comes
// first (then T first, in id order). The expected order is rebuilt here from the `parent` and `severity` of `--json`, so
// it does not read the table in the code. The last line is the executable that ran doctor.
#[test]
fn human_output_has_no_color_on_pipe_and_is_a_tree_in_the_order_of_severity() {
    let scratch = Scratch::new("doctor-human");
    let root = git_tree(&scratch, &[("README.md", "# probe\n")]);
    let piped = text(&run_isolated(&root, &["doctor"], &[]).stdout);
    let no_color = text(&run_isolated(&root, &["doctor"], &[("NO_COLOR", "1".to_string())]).stdout);
    for output in [&piped, &no_color] {
        assert!(!output.contains('\u{1b}'), "color was used: {output}");
    }
    let shown = shown_rows(&piped);
    let json = run_isolated(&root, &["doctor", "--json"], &[]);
    let rows: Vec<Value> = serde_json::from_slice(&json.stdout).expect("standard output is not only JSON");
    let nodes = default_nodes(&rows);
    let mut want = Vec::new();
    arrange(&nodes, None, &mut want);
    let ids: Vec<String> = shown.iter().map(|row| row.id.clone()).collect();
    assert_eq!(ids, want, "order of the rows");
    assert_severity_words(&shown, &nodes);
    assert_state_marks(&shown, &rows);
    assert_tree_indent(&shown, &piped);
    // In the output for people, the summary is also on standard output (only with `--json` is it on standard error).
    assert!(
        piped
            .trim_end()
            .lines()
            .last()
            .is_some_and(|line| line.starts_with("harness: ")),
        "{piped}"
    );
}
