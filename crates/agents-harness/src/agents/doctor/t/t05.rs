//! T05: the agreement between the checkers and the fragment that declares them.
//!
//! `check_t05` calls the stage functions in this order: `package_row` (1, skipped) → `node_places`, `without_seed`
//! and `places_row` (2, the tools removed from the clone) → `read_fragment` and `unreadable_row` (3, the fragment) →
//! `entry_row`, `declared_problems` and `target_problem` (4, one checker at a time) → `unknown_check_problems` (5, the
//! names in `[node] checks`) → the final row.

use crate::agents::doctor::conditions::words::{Arg, Label};
use std::path::{Path, PathBuf};

use crate::agents::doctor::common::cell::shown;
use crate::agents::doctor::common::seed::absent_template_files;
use crate::agents::doctor::common::settings::value_json;
use crate::agents::doctor::common::{is_harness, root};
use crate::agents::doctor::conditions::conds::{Conds, Outcome};
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Exc, Form, Per, Reach, same_as_configured};
use crate::agents::doctor::row::{Origin, Row, skipped};
use crate::agents::doctor::words::{list, notes};
use crate::data::PACKAGE_DIR;
use crate::here;
use crate::i18n::Lang;
use crate::pyjson::value::Json as J;
use crate::pytext::py_repr_str;
use crate::{msg, msg_in};

use super::py_repr::py_repr;
use crate::agents::doctor::node::NODE_CHECKS;

/// Subcommand → the location of the checker (package-relative). It reads the destination of the bun row of the table in
/// cli.
fn entry_table() -> Vec<(&'static str, &'static str)> {
    crate::cli::COMMANDS
        .iter()
        .filter_map(|command| match command.kind {
            crate::cli::Kind::Bun(target) => Some((command.name, target)),
            _ => None,
        })
        .collect()
}

/// Makes a path into the form of an existing path (Python's `resolve()`. As it is if it does not exist).
fn resolved(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

/// The names of the checkers, in the order of `NODE_CHECKS` (the set of the conditions that are made for each checker; a test
/// keeps it the same as `NODE_CHECKS`).
const CHECKER_NAMES: [&str; 4] = ["exports", "cycles", "mocks", "deps"];

fn undeclared_reason(lang: Lang, name: &str) -> String {
    msg_in!(
        lang,
        "doctor.t05.cond.undeclared",
        "package.fragment.json に check:{name} が無いので、確認していない",
        name = name
    )
}

static PLACES_INTACT: Decl = Decl {
    id: "places.intact",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t05.cond.places_intact",
            "Node のツールのディレクトリがそろっている（一部だけが無い状態でも、[node] enabled = true なのに無い状態でもない）"
        )
    },
    exceptions: &[],
    reach: Reach::Only(Form::Harness),
};

static FRAGMENT_READABLE: Decl = Decl {
    id: "fragment.readable",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t05.cond.fragment_readable",
            "package.fragment.json が読める"
        )
    },
    exceptions: &[],
    reach: Reach::Only(Form::Harness),
};

static INSTALLED_SAME_AS_CONFIGURED: Decl = same_as_configured(
    "installed.same_as_configured",
    "installed",
    |lang, _| {
        msg_in!(
            lang,
            "doctor.t05.cond.installed_same_as_configured",
            "「設定」の条件をすべて満たしている（満たさなければ、チェッカーの条件は確認しない）"
        )
    },
    Reach::Only(Form::Harness),
);

static CHECKER_FILE: Decl = Decl {
    id: "checker.file",
    cell: CellOf::One("installed"),
    per: Per::Fixed(&CHECKER_NAMES),
    text: |lang, name| {
        msg_in!(
            lang,
            "doctor.t05.cond.checker_file",
            "チェッカー {name} のファイルがある",
            name = name
        )
    },
    exceptions: &[],
    reach: Reach::Only(Form::Harness),
};

static SCRIPT_DECLARED: Decl = Decl {
    id: "script.declared",
    cell: CellOf::One("installed"),
    per: Per::Fixed(&CHECKER_NAMES),
    text: |lang, name| {
        msg_in!(
            lang,
            "doctor.t05.cond.script_declared",
            "package.fragment.json に check:{name} のスクリプトがある",
            name = name
        )
    },
    exceptions: &[],
    reach: Reach::Only(Form::Harness),
};

static SCRIPT_CALLS: Decl = Decl {
    id: "script.calls",
    cell: CellOf::One("installed"),
    per: Per::Fixed(&CHECKER_NAMES),
    text: |lang, name| {
        msg_in!(
            lang,
            "doctor.t05.cond.script_calls",
            "package.fragment.json の check:{name} がサブコマンド（{entry} {name}）を呼び出している",
            name = name,
            entry = crate::githooks::ENTRY
        )
    },
    exceptions: &[Exc {
        name: "undeclared",
        outcome: Outcome::NotChecked,
        arg: Arg::Name,
        reason: undeclared_reason,
    }],
    reach: Reach::Only(Form::Harness),
};

static TABLE_POINTS: Decl = Decl {
    id: "table.points",
    cell: CellOf::One("installed"),
    per: Per::Fixed(&CHECKER_NAMES),
    text: |lang, name| {
        msg_in!(
            lang,
            "doctor.t05.cond.table_points",
            "サブコマンド {name} の対応表の行き先が、チェッカーである",
            name = name
        )
    },
    exceptions: &[],
    reach: Reach::Only(Form::Harness),
};

// One for each name in `[node] checks`, so a clone whose list is empty has none (the number is shown by a test that lists names).
static CHECKS_KNOWN: Decl = Decl {
    id: "checks.known",
    cell: CellOf::One("installed"),
    per: Per::Runtime(Label::Name),
    text: |lang, name| {
        msg_in!(
            lang,
            "doctor.t05.cond.checks_known",
            "[node] checks の {name} に対応するチェッカーがある",
            name = name
        )
    },
    exceptions: &[],
    reach: Reach::Only(Form::Harness),
};

static INVOCATION_SAME_AS_INSTALLED: Decl = Decl {
    id: "invocation.same_as_installed",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t05.cond.invocation_same_as_installed",
            "「実体」と同じ条件（チェッカー自体は実行しない）"
        )
    },
    exceptions: &[],
    reach: Reach::Only(Form::Harness),
};

/// The declarations of T05, in the order they are shown.
pub static DECLS: &[&Decl] = &[
    &PLACES_INTACT,
    &FRAGMENT_READABLE,
    &INSTALLED_SAME_AS_CONFIGURED,
    &CHECKER_FILE,
    &SCRIPT_DECLARED,
    &SCRIPT_CALLS,
    &TABLE_POINTS,
    &CHECKS_KNOWN,
    &INVOCATION_SAME_AS_INSTALLED,
];

/// T05: whether the names in `[node] checks`, the checkers themselves, the scripts of package.fragment.json, and the
/// table of subcommands agree. `skipped` for a clone in the package form.
pub fn check_t05() -> Vec<Row> {
    let origin = || here!("check_t05");
    if !is_harness() {
        return vec![package_row(origin())];
    }
    let root = root();
    let gone = crate::languages::node::missing_places(root, Some("node"));
    let seed_gone = absent_template_files(&gone);
    let places = without_seed(node_places(), &seed_gone);
    let gone = without_seed(gone, &seed_gone);
    if let Some(row) = places_row(&places, &gone, origin()) {
        return vec![row];
    }
    let mut conds = Conds::new(DECLS);
    conds.check(&PLACES_INTACT, "", true);
    let scripts_dir = root.join(PACKAGE_DIR);
    let fragment = scripts_dir.join("package.fragment.json");
    let mut evidence = J::obj();
    evidence.set("fragment", shown(&fragment));
    if !seed_gone.is_empty() {
        evidence.set("absentSeed", seed_gone.clone());
    }
    let data = match read_fragment(&fragment) {
        Ok(data) => data,
        Err(error) => return vec![unreadable_row(evidence, error, origin())],
    };
    conds.check(&FRAGMENT_READABLE, "", true);
    conds.same_as(&INSTALLED_SAME_AS_CONFIGURED, "configured");
    let scripts = data.get("scripts").cloned().unwrap_or(serde_json::Value::Null);
    let table = entry_table();
    let mut problems = Vec::new();
    let mut rows = J::obj();
    for (name, _ident, rel) in NODE_CHECKS {
        let path = root.join(rel);
        let declared = scripts
            .get(format!("check:{name}"))
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        let target = table
            .iter()
            .find(|(known, _)| *known == name)
            .map_or("", |(_, target)| *target);
        rows.set(name, entry_row(path.exists(), declared, target));
        conds.check(&CHECKER_FILE, name, path.exists());
        if !path.exists() {
            problems.push(msg!("doctor.t05.missing_checker", "{path} が無い", path = rel));
        }
        script_conds(&mut conds, name, declared);
        problems.extend(declared_problems(name, declared));
        let problem = target_problem(name, rel, target, &scripts_dir, &path);
        let reason = if problem.is_some() {
            shown_target(target)
        } else {
            String::new()
        };
        conds.put(
            &TABLE_POINTS,
            name,
            if problem.is_none() {
                Outcome::Pass
            } else {
                Outcome::Fail
            },
            reason,
        );
        problems.extend(problem);
    }
    evidence.set("checks", rows);
    let wanted: Vec<crate::config::value::Value> = crate::languages::node::checks("node").unwrap_or_default();
    evidence.set("configured", J::Array(wanted.iter().map(value_json).collect()));
    problems.extend(unknown_check_problems(&wanted));
    for name in &wanted {
        let text = name.python_str();
        let known = NODE_CHECKS.iter().any(|(known, _, _)| *known == text);
        conds.check(&CHECKS_KNOWN, &text, known);
    }
    conds.same_as(&INVOCATION_SAME_AS_INSTALLED, "installed");
    vec![
        Row::new("T05", origin())
            .judged(conds)
            .evidence(evidence)
            .remediation(notes(&problems)),
    ]
}

/// The row for a clone in the package form: the checkers, the fragment, and the table of subcommands are in the package,
/// so this item does not apply (`skipped`).
fn package_row(origin: Origin) -> Row {
    let mut extra = J::obj();
    extra.set("treeForm", "package");
    skipped(
        "T05",
        &msg!(
            "doctor.t05.package",
            "package の形の clone には、Node のチェッカー・package.fragment.json・サブコマンドの対応表が無い（package の中にある）。整合性はハーネスのリポジトリの T05 が点検する"
        ),
        Some(extra),
        origin,
    )
}

/// The places of the Node tools (the location of the checkers and the files around them).
fn node_places() -> Vec<&'static str> {
    crate::languages::node::PLACES
        .iter()
        .find(|(name, _)| *name == "node")
        .map_or(&[][..], |(_, places)| places)
        .to_vec()
}

/// Drops the places that are seed files absent from the clone (a seed file is copied only at the first time, so its
/// absence is not a removal).
fn without_seed<'a>(places: Vec<&'a str>, seed_gone: &[String]) -> Vec<&'a str> {
    places
        .into_iter()
        .filter(|place| !seed_gone.iter().any(|s| s == place))
        .collect()
}

/// The row for a clone whose Node tools are removed: `skipped` if all the places are gone and `[node] enabled` does not
/// force them, a defect (all cells fail) if only some are gone or the setting forces them. `None` if no place is gone.
fn places_row(places: &[&str], gone: &[&str], origin: Origin) -> Option<Row> {
    if places.is_empty() || gone.is_empty() {
        return None;
    }
    let forced = crate::languages::node::switch("node") == Ok(crate::languages::node::Switch::On);
    if gone.len() == places.len() && !forced {
        let mut extra = J::obj();
        extra.set("places", J::strings(places));
        return Some(skipped(
            "T05",
            &msg!(
                "doctor.t05.removed",
                "Node のツールをディレクトリごと削除している（docs/harness/overview.md の「使わないなら消す」を実行した clone）"
            ),
            Some(extra),
            origin,
        ));
    }
    let mut evidence = J::obj();
    evidence
        .set("places", J::strings(places))
        .set("missingPlaces", J::strings(gone))
        .set("nodeEnabled", forced);
    let remediation = if forced {
        msg!(
            "doctor.t05.enabled_without_tools",
            "[node] enabled = true なのに Node のツールが無い（設定か clone のどちらかを直す）: {places}",
            places = list(gone)
        )
    } else {
        msg!(
            "doctor.t05.partly_removed",
            "Node のツールのディレクトリの一部だけが無い（削除を完了するか、削除しすぎたものを戻す）: {places}",
            places = list(gone)
        )
    };
    let mut conds = Conds::new(DECLS);
    conds.put(&PLACES_INTACT, "", Outcome::Fail, list(gone));
    conds.same_as(&INSTALLED_SAME_AS_CONFIGURED, "configured");
    conds.same_as(&INVOCATION_SAME_AS_INSTALLED, "installed");
    Some(
        Row::new("T05", origin)
            .judged(conds)
            .evidence(evidence)
            .remediation(remediation),
    )
}

/// Reads package.fragment.json as JSON (the error is the text shown in the evidence).
fn read_fragment(fragment: &Path) -> Result<serde_json::Value, String> {
    std::fs::read_to_string(fragment)
        .map_err(|err| crate::reasons::os_error(&err, fragment))
        .and_then(|text| {
            serde_json::from_str::<serde_json::Value>(&text).map_err(|err| crate::reasons::json_error(&text, &err))
        })
}

/// The row for a fragment that cannot be read.
fn unreadable_row(mut evidence: J, error: String, origin: Origin) -> Row {
    let mut conds = Conds::new(DECLS);
    conds.check(&PLACES_INTACT, "", true);
    conds.put(&FRAGMENT_READABLE, "", Outcome::Fail, error.as_str());
    conds.same_as(&INSTALLED_SAME_AS_CONFIGURED, "configured");
    conds.same_as(&INVOCATION_SAME_AS_INSTALLED, "installed");
    evidence.set("error", error);
    Row::new("T05", origin)
        .judged(conds)
        .evidence(evidence)
        .remediation(msg!(
            "doctor.t05.fragment_unreadable",
            "package.fragment.json が読めない"
        ))
}

/// The evidence of one checker: whether the file exists, the script declared in the fragment, and the destination in
/// the table of subcommands.
fn entry_row(exists: bool, declared: &str, target: &str) -> J {
    let mut row = J::obj();
    row.set("file", exists).set("declared", declared).set("entry", target);
    row
}

/// The problems of the script declared for a checker: not declared, or not calling the subcommand.
fn declared_problems(name: &str, declared: &str) -> Vec<String> {
    let call = format!("{} {name}", crate::githooks::ENTRY);
    if declared.is_empty() {
        vec![msg!(
            "doctor.t05.undeclared",
            "package.fragment.json に check:{name} が無い",
            name = name
        )]
    } else if !declared.contains(&call) {
        vec![msg!(
            "doctor.t05.not_calling",
            "package.fragment.json の check:{name} がサブコマンド（{call}）を呼び出していない: {declared}",
            name = name,
            call = call,
            declared = declared
        )]
    } else {
        Vec::new()
    }
}

/// The conditions of the script declared for a checker: it is declared, and it calls the subcommand. The second is not checked
/// when the first fails (there is no script to read).
fn script_conds(conds: &mut Conds, name: &str, declared: &str) {
    if declared.is_empty() {
        conds.put(&SCRIPT_DECLARED, name, Outcome::Fail, "");
        conds.put_exc(&SCRIPT_CALLS, name, "undeclared", name);
    } else {
        conds.put(&SCRIPT_DECLARED, name, Outcome::Pass, "");
        let calls = declared.contains(&format!("{} {name}", crate::githooks::ENTRY));
        let reason = if calls { "" } else { declared };
        conds.put(
            &SCRIPT_CALLS,
            name,
            if calls { Outcome::Pass } else { Outcome::Fail },
            reason,
        );
    }
}

/// How a destination in the table of subcommands is shown: the destination, or that the table has none.
fn shown_target(target: &str) -> String {
    if target.is_empty() {
        msg!("doctor.t05.not_in_table", "（対応表に無い）")
    } else {
        target.to_string()
    }
}

/// The problem of the destination in the table of subcommands: not in the table, or not pointing at the checker.
fn target_problem(name: &str, rel: &str, target: &str, scripts_dir: &Path, path: &Path) -> Option<String> {
    if !target.is_empty() && resolved(&scripts_dir.join(target)) == resolved(path) {
        return None;
    }
    Some(msg!(
        "doctor.t05.wrong_target",
        "サブコマンド {name} の行き先が {path} ではない: {target}",
        name = name,
        path = rel,
        target = shown_target(target)
    ))
}

/// The problems of the names in `[node] checks` that have no checker.
fn unknown_check_problems(wanted: &[crate::config::value::Value]) -> Vec<String> {
    wanted
        .iter()
        .filter(|name| {
            let text = name.python_str();
            !NODE_CHECKS.iter().any(|(known, _, _)| *known == text)
        })
        .map(|name| {
            let shown_name = match name {
                crate::config::value::Value::Str(text) => py_repr_str(text),
                other => py_repr(other),
            };
            msg!(
                "doctor.t05.no_checker",
                "[node] checks の {name} に対応するチェッカーが無い",
                name = shown_name
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{
        CHECKER_NAMES, DECLS, SCRIPT_CALLS, SCRIPT_DECLARED, declared_problems, package_row, places_row, script_conds,
        target_problem, unknown_check_problems, unreadable_row, without_seed,
    };
    use crate::agents::doctor::conditions::conds::{Conds, Outcome};
    use crate::agents::doctor::node::NODE_CHECKS;
    use crate::agents::doctor::row::{FAIL, State, item_state};
    use crate::config::value::Value;
    use crate::here;
    use crate::pyjson::value::Json as J;
    use std::path::Path;

    // A clone in the package form has none of the Node tools, so the row is `skipped` with the reason in the evidence
    // (falsifying: a state other than `skipped` makes the item count against the clone; passing: the reason is there).
    #[test]
    fn the_package_form_is_skipped_with_a_reason() {
        let row = package_row(here!("test"));
        assert_eq!(item_state(&row), State::Skipped);
        assert!(row.evidence.get("reason").is_some());
    }

    // Only some of the Node places gone is a defect with a remediation; no place gone is no row (falsifying: a partly
    // removed set that is skipped hides the leftover; passing: a clone that lost nothing has no row to report).
    #[test]
    fn some_places_gone_is_a_defect_and_none_gone_is_no_row() {
        let row = places_row(&["a", "b"], &["a"], here!("test")).expect("row");
        assert_eq!(item_state(&row), State::Defect);
        assert!(!row.remediation.is_empty());
        assert!(places_row(&["a", "b"], &[], here!("test")).is_none());
    }

    #[test]
    fn a_place_that_is_an_absent_seed_file_is_dropped() {
        let seed_gone = vec!["tsconfig.json".to_string()];
        assert_eq!(
            without_seed(vec!["tsconfig.json", "bunfig.toml"], &seed_gone),
            vec!["bunfig.toml"]
        );
    }

    #[test]
    fn no_place_is_dropped_without_an_absent_seed_file() {
        assert_eq!(without_seed(vec!["a", "b"], &[]), vec!["a", "b"]);
    }

    #[test]
    fn a_script_calling_the_subcommand_has_no_problem() {
        let declared = format!("{} exports", crate::githooks::ENTRY);
        assert!(declared_problems("exports", &declared).is_empty());
    }

    #[test]
    fn a_script_that_is_missing_or_calls_another_subcommand_has_one_problem() {
        assert_eq!(declared_problems("exports", "").len(), 1);
        assert_eq!(declared_problems("exports", "echo hi").len(), 1);
    }

    #[test]
    fn a_target_that_is_not_in_the_table_is_a_problem() {
        let dir = Path::new("/nonexistent-t05/scripts");
        assert!(target_problem("exports", "code/x.ts", "", dir, &dir.join("code/x.ts")).is_some());
    }

    #[test]
    fn a_target_pointing_at_the_checker_is_not_a_problem_and_another_one_is() {
        let dir = Path::new("/nonexistent-t05/scripts");
        let path = dir.join("code/x.ts");
        assert!(target_problem("exports", "code/x.ts", "code/x.ts", dir, &path).is_none());
        assert!(target_problem("exports", "code/x.ts", "code/y.ts", dir, &path).is_some());
    }

    #[test]
    fn only_the_names_without_a_checker_are_problems() {
        let wanted = vec![
            Value::Str("exports".to_string()),
            Value::Str("nonexistent".to_string()),
            Value::Int(1),
        ];
        assert_eq!(unknown_check_problems(&wanted).len(), 2);
        assert!(unknown_check_problems(&wanted[..1]).is_empty());
    }

    // The set of the conditions made for each checker is the set of `NODE_CHECKS`, in the same order (failing example: a checker
    // added to `NODE_CHECKS` and not to the declarations would be a checker whose conditions are never listed).
    #[test]
    fn the_checkers_of_the_declarations_are_those_of_node_checks() {
        let names: Vec<&str> = NODE_CHECKS.iter().map(|(name, _, _)| *name).collect();
        assert_eq!(names, CHECKER_NAMES);
    }

    fn outcomes(conds: Conds) -> Vec<(String, Outcome)> {
        conds.into_vec().into_iter().map(|c| (c.id, c.outcome)).collect()
    }

    // The conditions of a script: a script that calls the subcommand passes both; one that calls another subcommand passes the
    // first and fails the second (the script is the reason); one that is not declared fails the first and leaves the second
    // not checked (there is no script to read).
    #[test]
    fn the_conditions_of_a_script_follow_what_the_fragment_declares() {
        let call = format!("{} exports", crate::githooks::ENTRY);
        let run = |declared: &str| {
            let mut conds = Conds::new(DECLS);
            script_conds(&mut conds, "exports", declared);
            outcomes(conds)
        };
        assert_eq!(
            run(&call),
            [
                ("exports.script.declared".to_string(), Outcome::Pass),
                ("exports.script.calls".to_string(), Outcome::Pass)
            ]
        );
        assert_eq!(
            run("echo hi"),
            [
                ("exports.script.declared".to_string(), Outcome::Pass),
                ("exports.script.calls".to_string(), Outcome::Fail)
            ]
        );
        assert_eq!(
            run(""),
            [
                ("exports.script.declared".to_string(), Outcome::Fail),
                ("exports.script.calls".to_string(), Outcome::NotChecked)
            ]
        );
        assert!(SCRIPT_DECLARED.exceptions.is_empty() && SCRIPT_CALLS.exceptions.len() == 1);
    }

    // A row that cannot go on has 3 cells that fail by its conditions: the places that are gone fail the first condition, a
    // fragment that cannot be read fails the second, and the two cells that repeat them fail with them (a pair: the row that
    // has no problem in its places and reads the fragment is not made here).
    #[test]
    fn a_row_that_cannot_go_on_fails_the_three_cells_by_its_conditions() {
        let gone = places_row(&["a", "b"], &["a"], here!("test")).expect("row");
        assert_eq!((gone.configured, gone.installed, gone.invocation), (FAIL, FAIL, FAIL));
        let ids: Vec<(&str, Outcome)> = gone.conditions.iter().map(|c| (c.id.as_str(), c.outcome)).collect();
        assert_eq!(
            ids,
            [
                ("places.intact", Outcome::Fail),
                ("installed.same_as_configured", Outcome::Fail),
                ("invocation.same_as_installed", Outcome::Fail)
            ]
        );
        assert_eq!(gone.conditions[0].reason, "a");
        let unread = unreadable_row(J::obj(), "壊れている".to_string(), here!("test"));
        assert_eq!(
            (unread.configured, unread.installed, unread.invocation),
            (FAIL, FAIL, FAIL)
        );
        assert_eq!(unread.conditions[0].outcome, Outcome::Pass);
        assert_eq!(unread.conditions[1].id, "fragment.readable");
        assert_eq!(unread.conditions[1].reason, "壊れている");
        assert!(unread.conditions.iter().skip(1).all(|c| c.outcome == Outcome::Fail));
    }
}
