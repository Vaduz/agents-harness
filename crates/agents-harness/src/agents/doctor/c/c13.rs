//! C13: the steps of the checks before commit.

use crate::agents::doctor::common::draft::Draft;
use crate::agents::doctor::common::is_harness;
use crate::agents::doctor::common::spawn::own_command;
use crate::agents::doctor::conditions::conds::{Conds, Outcome};
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Exc, Per, Reach, fixed_pass};
use crate::agents::doctor::conditions::reused_decls::PROCESS_TIMED_OUT;
use crate::agents::doctor::conditions::words::{Arg, Label};
use crate::agents::doctor::row::{Origin, Row, not_set_up};
use crate::agents::doctor::words::list;
use crate::config::{self};
use crate::i18n::Lang;
use crate::pyjson::value::Json as J;
use crate::{here, msg, msg_in};

use super::pre_commit::{
    PlanRun, PreCommitSettings, disabled_row, plan_of, pre_commit_settings, step_ids, steps_empty_note,
};

/// The reason that a condition is `missing` when no step is declared: the item is not used yet.
fn steps_empty_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.c13.cond.empty",
        "step が 1 つも書かれていない（このリポジトリのチェックがまだ無い）"
    )
}

const STEPS_EMPTY: Exc = Exc {
    name: "steps_empty",
    outcome: Outcome::Missing,
    arg: Arg::None,
    reason: steps_empty_reason,
};

static STEPS_DECLARED: Decl = Decl {
    id: "steps.declared",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c13.cond.steps_declared",
            "[git.pre_commit] steps に、テーブル形式の step が 1 つ以上書かれている"
        )
    },
    exceptions: &[STEPS_EMPTY],
    reach: Reach::Always,
};

/// The runner that runs the steps is this executable itself, so the cell has nothing to check.
static RUNNER: Decl = fixed_pass("installed.fixed", "installed", &[STEPS_EMPTY]);

static PLAN_BUILT: Decl = Decl {
    id: "plan.built",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c13.cond.plan_built",
            "`check all --plan --json` が実行計画を作れる（stage した内容で step を絞らない）"
        )
    },
    exceptions: &[STEPS_EMPTY, PROCESS_TIMED_OUT],
    reach: Reach::Always,
};

static STEP_IN_PLAN: Decl = Decl {
    id: "in_plan",
    cell: CellOf::One("invocation"),
    per: Per::Runtime(Label::Step),
    text: |lang, step| {
        msg_in!(
            lang,
            "doctor.c13.cond.step_in_plan",
            "step {step} が実行計画の lane にある",
            step = step
        )
    },
    exceptions: &[PROCESS_TIMED_OUT],
    reach: Reach::Always,
};

/// The declarations of C13, in the order they are shown.
pub static DECLS: &[&Decl] = &[&STEPS_DECLARED, &RUNNER, &PLAN_BUILT, &STEP_IN_PLAN];

/// The conditions of a row once steps are declared: `invocation` conditions are given by the caller, the other two cells
/// hold structurally (steps are declared; the runner is this executable).
fn declared_conds() -> Conds {
    let mut conds = Conds::new(DECLS);
    conds.check(&STEPS_DECLARED, "", true);
    conds.check(&RUNNER, "", true);
    conds
}

/// The row for the case where no step is declared: the item is not set up (all 3 cells are missing), with how to fill
/// `steps`. What the empty list means depends on whether this is the harness repository.
fn empty_steps_row(origin: Origin) -> Vec<Row> {
    let mut evidence = J::obj();
    evidence.set("note", steps_empty_note());
    let tail = if is_harness() {
        msg!(
            "doctor.c13.harness_tail",
            "ハーネス自身のチェックは harness check --harness が実行するので、空でも commit の前のチェックは実行される"
        )
    } else {
        msg!(
            "doctor.c13.derived_tail",
            "空のあいだは、commit の前にこのリポジトリのチェックが 1 つも実行されない"
        )
    };
    let mut conds = Conds::new(DECLS);
    // The conditions of each step have no member when no step is declared.
    for decl in DECLS.iter().filter(|decl| decl.per == Per::One) {
        conds.put_exc(decl, "", "steps_empty", "");
    }
    vec![
        not_set_up(
            "C13",
            evidence,
            msg!(
                "doctor.c13.fill_steps",
                "{path} の [git.pre_commit] steps に、このリポジトリ自身のチェックを書くと、この項目を点検する。{tail}",
                path = config::load::CONFIG_REL,
                tail = tail
            ),
            origin,
        )
        .judged(conds),
    ]
}

/// The step ids in the plan's lanes (the plan's `lanes` object maps a lane to an array of ids), sorted, without
/// duplicates. Empty if there is no plan or its `lanes` is not an object.
fn plan_ids(plan: Option<&J>) -> Vec<String> {
    let mut ids: Vec<String> = plan
        .and_then(|plan| plan.get(crate::checks::report::LANES_KEY))
        .and_then(|lanes| match lanes {
            J::Object(pairs) => Some(
                pairs
                    .iter()
                    .flat_map(|(_, ids)| match ids {
                        J::Array(items) => items
                            .iter()
                            .filter_map(|id| id.as_str().map(str::to_string))
                            .collect::<Vec<_>>(),
                        _ => Vec::new(),
                    })
                    .collect(),
            ),
            _ => None,
        })
        .unwrap_or_default();
    ids.sort();
    ids.dedup();
    ids
}

/// The declared ids that are strings, in the order of the settings, without duplicates (the first one stays).
fn step_names(declared: &[J]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for id in declared.iter().filter_map(J::as_str) {
        if !names.iter().any(|name| name == id) {
            names.push(id.to_string());
        }
    }
    names
}

/// The declared ids (strings only) that are not in `in_plan`, sorted, without duplicates.
fn missing_ids(declared: &[J], in_plan: &[String]) -> Vec<String> {
    let mut missing: Vec<String> = declared
        .iter()
        .filter_map(|id| id.as_str().map(str::to_string))
        .filter(|id| !in_plan.contains(id))
        .collect();
    missing.sort();
    missing.dedup();
    missing
}

/// The evidence of the comparison: the declared ids, the ids in the plan, the ones missing from it, and the plan itself
/// (null if it could not be read).
fn plan_evidence(declared: Vec<J>, in_plan: Vec<String>, missing: Vec<String>, plan: Option<J>) -> J {
    let mut evidence = J::obj();
    evidence
        .set("declared", J::Array(declared))
        .set("inPlan", in_plan)
        .set("missing", missing)
        .set("plan", plan.unwrap_or(J::Null));
    evidence
}

/// The conditions of a row whose plan was built (or could not be read): the plan is built, and each declared step is in it unless it
/// is one of `missing`.
fn plan_conds(names: &[String], built: bool, missing: &[String]) -> Conds {
    let mut conds = declared_conds();
    conds.check(&PLAN_BUILT, "", built);
    for step in names {
        conds.check(&STEP_IN_PLAN, step, !missing.contains(step));
    }
    conds
}

/// The row when the plan was not built in time. Nothing was read from the plan, so no step is "missing" from it: the
/// "invocation" cell is not checked, and there is no remediation.
fn timed_out_row(declared: Vec<J>, origin: Origin) -> Row {
    let names = step_names(&declared);
    let mut draft = Draft::of(declared_conds(), plan_evidence(declared, Vec::new(), Vec::new(), None));
    let shown = own_command("check all --plan --json");
    draft.put_timed_out(&PLAN_BUILT, "", &shown);
    for step in &names {
        draft.put_timed_out(&STEP_IN_PLAN, step, &shown);
    }
    draft.row("C13", origin)
}

/// The remediation: which declared steps are not in the plan. Empty if none is missing.
fn missing_remediation(missing: &[String]) -> String {
    if missing.is_empty() {
        return String::new();
    }
    msg!(
        "doctor.c13.missing",
        "{path} に書いた step が実行計画に無い: {steps}。`harness check all --plan --json` の出力を確認し、その step の書き方を直す",
        path = config::load::CONFIG_REL,
        steps = list(missing)
    )
}

/// C13: whether the configured steps are in the plan that is actually returned. The steps, in order: the settings (if
/// the checks before commit are off, the disabled row), the declared ids (if there are none,
/// `empty_steps_row`), the plan that this executable builds (`plan_of`, with `all` so that what is staged does not
/// narrow it) and the ids in it (`plan_ids`), the declared
/// ids missing from it (`missing_ids`), the evidence (`plan_evidence`) and the remediation (`missing_remediation`),
/// then the one row. The plan is built by running this executable, so the row is what the checks before commit would
/// run for a commit that is not documentation-only.
pub fn check_c13() -> Vec<Row> {
    let origin = || here!("check_c13");
    let PreCommitSettings { enabled, steps, .. } = pre_commit_settings();
    if !enabled {
        return disabled_row("C13", origin());
    }
    let declared = step_ids(&steps);
    if declared.is_empty() {
        return empty_steps_row(origin());
    }
    let PlanRun { plan, timed_out, .. } = plan_of(&["all"]);
    if timed_out {
        return vec![timed_out_row(declared, origin())];
    }
    let in_plan = plan_ids(plan.as_ref());
    let missing = missing_ids(&declared, &in_plan);
    let conds = plan_conds(&step_names(&declared), plan.is_some(), &missing);
    let remediation = missing_remediation(&missing);
    vec![
        Row::new("C13", origin())
            .judged(conds)
            .evidence(plan_evidence(declared, in_plan, missing, plan))
            .remediation(remediation),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::doctor::row::PASS;
    use crate::pyjson::{dump::dumps_compact, load::loads};
    use crate::test_support::strings;

    fn json(text: &str) -> J {
        loads(text).expect("JSON")
    }

    // With no step declared the item is not set up: all 3 cells are missing, and the remediation says where to fill the
    // steps. (The neighbour, a declared step, is the pass row of `check_c13`, which needs this executable to build a plan.)
    #[test]
    fn with_no_step_declared_all_cells_are_missing() {
        use crate::agents::doctor::row::MISSING;

        let rows = empty_steps_row(crate::here!("test"));
        assert_eq!(
            (rows[0].configured, rows[0].installed, rows[0].invocation),
            (MISSING, MISSING, MISSING)
        );
        assert!(rows[0].remediation.contains("[git.pre_commit]"));
    }

    // The ids come from every lane, sorted, without duplicates. A pair of examples per way of having none: no plan, a
    // plan with no `lanes`, a `lanes` that is not an object, and a lane that is not an array (it is skipped, the other
    // lanes still count).
    #[test]
    fn the_plan_ids_come_from_every_lane() {
        let plan = json(r#"{"lanes": {"fast": ["b", "a"], "slow": ["a", "c"], "odd": "x", "num": [1, "d"]}}"#);
        assert_eq!(plan_ids(Some(&plan)), strings(&["a", "b", "c", "d"]));
        assert!(plan_ids(None).is_empty());
        assert!(plan_ids(Some(&json(r#"{"other": 1}"#))).is_empty());
        assert!(plan_ids(Some(&json(r#"{"lanes": ["a"]}"#))).is_empty());
    }

    // A declared id is missing if the plan does not have it. Ids that are not strings are not counted, and the result
    // is sorted without duplicates; with every id in the plan, nothing is missing.
    #[test]
    fn a_declared_id_is_missing_if_the_plan_lacks_it() {
        let declared = vec![J::from("z"), J::from("a"), J::Null, J::from("z"), J::from("b")];
        assert_eq!(missing_ids(&declared, &strings(&["b"])), strings(&["a", "z"]));
        assert!(missing_ids(&declared, &strings(&["a", "b", "z"])).is_empty());
        assert!(missing_ids(&[], &[]).is_empty());
    }

    // The evidence has the four keys, with a null plan when the plan could not be read.
    #[test]
    fn the_evidence_has_four_keys_and_a_null_plan_when_unread() {
        let read = plan_evidence(
            vec![J::from("a")],
            strings(&["a"]),
            Vec::new(),
            Some(json(r#"{"lanes": {}}"#)),
        );
        assert_eq!(
            dumps_compact(&read, false),
            r#"{"declared":["a"],"inPlan":["a"],"missing":[],"plan":{"lanes":{}}}"#
        );
        let unread = plan_evidence(vec![J::from("a")], Vec::new(), strings(&["a"]), None);
        assert_eq!(
            dumps_compact(&unread, false),
            r#"{"declared":["a"],"inPlan":[],"missing":["a"],"plan":null}"#
        );
    }

    // The remediation is empty when nothing is missing, and names the missing steps otherwise.
    #[test]
    fn the_remediation_names_the_missing_steps() {
        assert!(missing_remediation(&[]).is_empty());
        let text = missing_remediation(&strings(&["lint", "docs"]));
        assert!(text.contains("lint") && text.contains("docs"), "{text}");
    }

    // A step that is not in the plan fails only its own condition (failing example), while the steps that are in it pass; a plan that
    // could not be read fails the plan and every step. The order is the order of the settings.
    #[test]
    fn a_step_that_is_not_in_the_plan_fails_only_its_own_condition() {
        let names = strings(&["zed", "alpha", "mid"]);
        let result = |conds: Conds| -> Vec<(String, Outcome)> {
            conds.into_vec().into_iter().map(|c| (c.id, c.outcome)).collect()
        };
        let partial = result(plan_conds(&names, true, &strings(&["alpha"])));
        assert_eq!(
            partial[2..],
            [
                ("plan.built".to_string(), Outcome::Pass),
                ("zed.in_plan".to_string(), Outcome::Pass),
                ("alpha.in_plan".to_string(), Outcome::Fail),
                ("mid.in_plan".to_string(), Outcome::Pass),
            ]
        );
        let unread = result(plan_conds(&names, false, &names));
        assert!(unread[2..].iter().all(|(_, outcome)| *outcome == Outcome::Fail));
        assert_eq!(unread.len(), 6);
    }

    // The names of the declared steps keep the order of the settings, keep the first of a repeated one, and leave out what is not a
    // string.
    #[test]
    fn step_names_keep_the_order_and_drop_repeats() {
        let declared = vec![J::from("b"), J::Null, J::from("a"), J::from("b")];
        assert_eq!(step_names(&declared), strings(&["b", "a"]));
        assert!(step_names(&[]).is_empty());
    }

    // A plan that was not built in time says nothing about the steps: no step is reported missing and the cell is not
    // checked. The pair is a plan that was read without the step, which names it as missing.
    #[test]
    fn a_plan_that_timed_out_reports_no_missing_step() {
        use crate::agents::doctor::row::UNCHECKED;
        let row = timed_out_row(vec![J::from("lint")], here!("test"));
        assert_eq!((row.configured, row.installed, row.invocation), (PASS, PASS, UNCHECKED));
        assert!(row.remediation.is_empty());
        assert_eq!(row.evidence.get("missing"), Some(&J::Array(Vec::new())));
        assert_eq!(row.evidence.get("timedOut"), Some(&J::Bool(true)));
        // Every condition of the plan, and that of the step, is not checked (a step is not called missing from a plan that was not read).
        let ids: Vec<(String, crate::agents::doctor::conditions::conds::Outcome)> =
            row.conditions.iter().map(|c| (c.id.clone(), c.outcome)).collect();
        assert!(ids.contains(&(
            "lint.in_plan".to_string(),
            crate::agents::doctor::conditions::conds::Outcome::NotChecked
        )));
        assert!(ids.contains(&(
            "plan.built".to_string(),
            crate::agents::doctor::conditions::conds::Outcome::NotChecked
        )));
        let missing = missing_ids(&[J::from("lint")], &[]);
        assert!(missing_remediation(&missing).contains("lint"));
    }
}
