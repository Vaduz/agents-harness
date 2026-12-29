//! Running doctor and printing: the rows as JSON, and the run that prints for people or as JSON.

use std::io::IsTerminal;
use std::time::Instant;

use crate::pyjson::{self, value::Json as J};
use crate::{config, msg};

use super::collect::{Check, Dependent, collect};
use super::color::use_color;
use super::conditions::conds::Condition;
use super::refs::{Refs, feature_lines, parse_registry, references, registry_text};
use super::render::row_lines;
use super::row::{Row, State, Verdict, item_state};
use super::summary::summary_lines;
use super::tree::{item_parent, item_severity};
use super::{gh, h};

/// Turns a row into a JSON value (the key order is id, 3 cells, evidence, remediation, refs, parent, severity, state; the
/// parent is null for a root, and the parent and the severity are null for an id that is not in `TREE`).
pub fn row_json(row: &Row, refs: &Refs) -> J {
    let mut out = J::obj();
    out.set("id", row.id.as_str())
        .set("configured", cell_json(row.configured))
        .set("installed", cell_json(row.installed))
        .set("invocation", cell_json(row.invocation))
        .set("evidence", row.evidence.clone())
        .set("remediation", row.remediation.as_str())
        .set("refs", refs.to_json())
        .set("parent", J::from(item_parent(&row.id).map(str::to_string)))
        .set(
            "severity",
            item_severity(&row.id).map_or(J::Null, |severity| J::from(i64::from(severity))),
        )
        .set("state", item_state(row).as_str())
        .set(
            "conditions",
            J::Array(row.conditions.iter().map(Condition::to_json).collect()),
        );
    out
}

/// The value of a cell in `--json`: `pass`, `fail`, `missing`, or `null` for a cell that is not checked.
fn cell_json(value: Verdict) -> J {
    match value {
        Verdict::Unchecked => J::Null,
        other => J::from(other.as_str()),
    }
}

/// Runs doctor and prints. The return value is the exit code (1 if there is even one `defect` or `partial` item). `-v`
/// also shows the `skipped` items with the reason; `--json` always has every item and is not changed by `-v`.
pub fn run(args: &[String], tasks: &[Check], dependent: &[Dependent]) -> i32 {
    let started = Instant::now();
    // `--with-ai` lets the H items start the host agents and call AI. A value that names no item, and the flag in CI, stop
    // here with exit code 2 before anything is started.
    let mode = match h::host::with_ai::parse(args) {
        Ok(mode) => mode,
        Err(why) => {
            eprintln!("{why}");
            return 2;
        }
    };
    if mode.on() && crate::ci::in_environment().is_some() {
        eprintln!(
            "{}",
            msg!(
                "doctor.h.refused_in_ci",
                "{flag} は CI では使えない（AI の利用枠を消費するため）。何も起動していない",
                flag = h::host::with_ai::FLAG
            )
        );
        return 2;
    }
    h::host::with_ai::set_mode(mode.clone());
    let as_json = args.iter().any(|arg| arg == "--json");
    let verbose = args.iter().any(|arg| arg == "-v" || arg == "--verbose");
    gh::latest_run::set_local_only(args.iter().any(|arg| arg == "--local"));
    let color = !as_json && use_color(std::io::stdout().is_terminal());
    let root = config::repo_root::root();
    let is_harness = config::repo_root::declares_harness(root);
    let registry = registry_text(root, is_harness).unwrap_or_default();
    let (features, _error) = parse_registry(&registry);
    let lines = feature_lines(&registry);
    // The indent of a row that is shown: a row is indented under the nearest ancestor that is shown, so that a child of a
    // hidden (`skipped`) item stands at the place of the item (a parent is always emitted before its children).
    let mut shown_depth: Vec<(String, usize)> = Vec::new();
    let mut show = |row: &Row| {
        let hidden = item_state(row) == State::Skipped && !verbose;
        let mut ancestor = item_parent(&row.id);
        let mut depth = 0;
        while let Some(parent) = ancestor {
            if let Some((_, parent_depth)) = shown_depth.iter().find(|(id, _)| id == parent) {
                depth = parent_depth + 1;
                break;
            }
            ancestor = item_parent(parent);
        }
        if hidden {
            return;
        }
        shown_depth.push((row.id.clone(), depth));
        let refs = references(row, &features, &lines, is_harness);
        for text in row_lines(row, &refs, color, verbose, depth) {
            println!("{text}");
        }
    };
    let rows = collect(tasks, dependent, if as_json { None } else { Some(&mut show) });
    if as_json {
        let list: Vec<J> = rows
            .iter()
            .map(|row| row_json(row, &references(row, &features, &lines, is_harness)))
            .collect();
        println!("{}", pyjson::dump::dumps_with(&J::Array(list), Some(2), false));
    }
    let summary = summary_lines(&rows, started.elapsed().as_secs_f64(), color, verbose);
    for text in summary {
        if as_json {
            eprintln!("{text}");
        } else {
            println!("{text}");
        }
    }
    i32::from(rows.iter().any(|row| item_state(row).fails_the_run()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::doctor::conditions::conds::Conds;
    use crate::agents::doctor::fixtures::{PROBE_CONFIGURED, PROBE_DECLS, PROBE_INSTALLED, probe};
    use crate::agents::doctor::row::{FAIL, MISSING, PASS, UNCHECKED, skipped};
    use crate::here;

    // Passing and failing examples of the JSON: parent, severity and state come after the existing 7 keys, and a root and an id
    // that is not in the table have a null parent. An unchecked cell is null, a missing cell is "missing", and a skipped
    // row is listed among the items too (all 3 cells null, and state).
    #[test]
    fn row_json_adds_parent_severity_and_state_after_the_seven_keys() {
        let keys = |id: &str| -> Vec<String> {
            let J::Object(pairs) = row_json(&probe(id), &Refs::default()) else {
                panic!("not an object")
            };
            pairs.iter().map(|(key, _)| key.clone()).collect()
        };
        let expected = [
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
        assert_eq!(keys("C05"), expected);
        // `conditions` is there for every row, an empty array for a row with no condition (a row not judged by conditions, an item
        // out of the scope), and a row with conditions has them in the order they were given.
        let conditions = |row: &Row| match row_json(row, &Refs::default()).get("conditions") {
            Some(J::Array(items)) => items.len(),
            other => panic!("conditions is not an array: {other:?}"),
        };
        assert_eq!(conditions(&probe("C05")), 0);
        assert_eq!(conditions(&skipped("C16", "理由", None, here!("probe"))), 0);
        let mut conds = Conds::new(PROBE_DECLS);
        conds.check(&PROBE_CONFIGURED, "満たす", true);
        conds.check(&PROBE_INSTALLED, "", false);
        let judged = Row::new("T01", here!("probe")).judged(conds);
        assert_eq!(conditions(&judged), 2);
        assert_eq!(
            [judged.configured, judged.installed, judged.invocation],
            [PASS, FAIL, UNCHECKED]
        );
        let cells = |row: &Row| {
            let json = row_json(row, &Refs::default());
            ["configured", "installed", "invocation"].map(|cell| json.get(cell).cloned())
        };
        let mixed = Row::new("C05", here!("probe")).cells(PASS, MISSING, UNCHECKED);
        let [configured, installed, invocation] = cells(&mixed);
        assert_eq!(configured.as_ref().and_then(J::as_str), Some("pass"));
        assert_eq!(installed.as_ref().and_then(J::as_str), Some("missing"));
        assert!(matches!(invocation, Some(J::Null)));
        assert_eq!(
            row_json(&mixed, &Refs::default()).get("state").and_then(J::as_str),
            Some("partial")
        );
        let out = skipped("C16", "理由", None, here!("probe"));
        assert!(cells(&out).iter().all(|cell| matches!(cell, Some(J::Null))));
        assert_eq!(
            row_json(&out, &Refs::default()).get("state").and_then(J::as_str),
            Some("skipped")
        );
        let child = row_json(&probe("C05"), &Refs::default());
        assert_eq!(child.get("parent").and_then(J::as_str), Some("C04-claude"));
        assert!(matches!(child.get("severity"), Some(J::Int(1))));
        let root = row_json(&probe("C12"), &Refs::default());
        assert!(matches!(root.get("parent"), Some(J::Null)));
        let unknown = row_json(&probe("ZZ-probe"), &Refs::default());
        assert!(matches!(unknown.get("parent"), Some(J::Null)));
        assert!(matches!(unknown.get("severity"), Some(J::Null)));
    }
}
