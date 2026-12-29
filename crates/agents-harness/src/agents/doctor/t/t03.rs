//! T03: the consistency of doctor itself.

use crate::agents::doctor::conditions::conds::{Conds, Outcome, duplicated_ids};
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Per, Reach, same_as_configured};
use crate::agents::doctor::conditions::registry::declared;
use crate::agents::doctor::conditions::reused_decls::same_values_text;
use crate::agents::doctor::row::{CELLS, FAIL, MISSING, NOT_CHECKED, Row, Scope, State, UNCHECKED, item_state};
use crate::agents::doctor::tree::TREE;
use crate::agents::doctor::words::{list, notes};
use crate::here;
use crate::pyjson::value::Json as J;
use crate::{msg, msg_in};

/// The items that may keep a note in the remediation while they are `implemented`: each note says something the user
/// may do to improve a thing that already works (fill an optional setting, update a CLI, the next default language, or
/// name the jobs that doctor cannot read so that they can be written in a form it can confirm, or say that the cases that
/// depend on `[guard] name` were not run, or name the leftover allow rules of an earlier path that only the user can
/// delete, or say that this machine has no list of the names that the setting is there to stop), never a task of checking
/// or running what doctor can check itself. Any other `implemented` item has an empty remediation.
const NOTE_ITEMS: [&str; 14] = [
    "C04-claude",
    "C05",
    "C07",
    "C31",
    "C33",
    "GH",
    "GH-token",
    "T09",
    "T12",
    "T13",
    "T15",
    "T16",
    "T17",
    "T18",
];

/// The conditions of T03: one for each kind of problem it looks at, in the configured cell. A condition is `pass` when the
/// kind has nothing to list, and `fail` with what it lists (items or cells) as the reason otherwise. The installed and invocation
/// cells repeat the configured cell (the 3 cells of T03 have one value).
static UNIQUE_IDS: Decl = Decl {
    id: "ids.unique",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| msg_in!(lang, "doctor.t03.cond.ids_unique", "項目の id が重複していない"),
    exceptions: &[],
    reach: Reach::Always,
};

static FAIL_HAS_REMEDIATION: Decl = Decl {
    id: "fail.has_remediation",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t03.cond.fail_has_remediation",
            "fail の観点がある項目には、次にすることがある"
        )
    },
    exceptions: &[],
    reach: Reach::Always,
};

static MISSING_HAS_NEXT_STEP: Decl = Decl {
    id: "missing.has_next_step",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t03.cond.missing_has_next_step",
            "missing の観点がある項目には、次にすることがある"
        )
    },
    exceptions: &[],
    reach: Reach::Always,
};

static UNCHECKED_HAS_REASON: Decl = Decl {
    id: "unchecked.has_reason",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t03.cond.unchecked_has_reason",
            "確認しない観点には、理由（evidence の notCheckedHere）がある"
        )
    },
    exceptions: &[],
    reach: Reach::Always,
};

static OUT_OF_SCOPE_HAS_REASON: Decl = Decl {
    id: "out_of_scope.has_reason",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t03.cond.out_of_scope_has_reason",
            "対象外の項目（disabled・skipped）には、理由がある"
        )
    },
    exceptions: &[],
    reach: Reach::Always,
};

static HAS_CHECKED_CELL: Decl = Decl {
    id: "checked_cell.exists",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t03.cond.checked_cell_exists",
            "確認した観点が 1 つも無い項目が無い（タイムアウトの行を除く）"
        )
    },
    exceptions: &[],
    reach: Reach::Always,
};

static HAS_CHECKED_CELL_UNLESS_TIMED_OUT: Decl = Decl {
    id: "checked_cell.timed_out",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t03.cond.checked_cell_timed_out",
            "外部のプロセスのタイムアウトで、確認した観点が 1 つも無くなった項目が無い"
        )
    },
    exceptions: &[],
    reach: Reach::Always,
};

static NO_TASK_ON_IMPLEMENTED: Decl = Decl {
    id: "implemented.no_task",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t03.cond.implemented_no_task",
            "implemented の項目の次にすることは、ユーザに作業を求めない（注を持てる項目を除く）"
        )
    },
    exceptions: &[],
    reach: Reach::Always,
};

static CONDITIONS_DECLARED: Decl = Decl {
    id: "conditions.declared",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t03.cond.conditions_declared",
            "条件は、その項目の宣言にある"
        )
    },
    exceptions: &[],
    reach: Reach::Always,
};

static CONDITIONS_PRESENT: Decl = Decl {
    id: "conditions.present",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t03.cond.conditions_present",
            "対象の項目には条件がある（例外で停止した行を除く）"
        )
    },
    exceptions: &[],
    reach: Reach::Always,
};

static CONDITION_IDS_UNIQUE: Decl = Decl {
    id: "conditions.ids_unique",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t03.cond.conditions_ids_unique",
            "項目の中で条件の id が重複していない"
        )
    },
    exceptions: &[],
    reach: Reach::Always,
};

static CELLS_AGREE: Decl = Decl {
    id: "conditions.cells_agree",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t03.cond.conditions_cells_agree",
            "観点の結果が、その観点の条件から決まる結果と一致する"
        )
    },
    exceptions: &[],
    reach: Reach::Always,
};

static INSTALLED_SAME_AS_CONFIGURED: Decl = same_as_configured(
    "installed.same_as_configured",
    "installed",
    same_values_text,
    Reach::Always,
);

static INVOCATION_SAME_AS_CONFIGURED: Decl = same_as_configured(
    "invocation.same_as_configured",
    "invocation",
    same_values_text,
    Reach::Always,
);

/// The declarations of T03, in the order they are shown.
pub static DECLS: &[&Decl] = &[
    &UNIQUE_IDS,
    &FAIL_HAS_REMEDIATION,
    &MISSING_HAS_NEXT_STEP,
    &UNCHECKED_HAS_REASON,
    &OUT_OF_SCOPE_HAS_REASON,
    &HAS_CHECKED_CELL,
    &HAS_CHECKED_CELL_UNLESS_TIMED_OUT,
    &NO_TASK_ON_IMPLEMENTED,
    &CONDITIONS_DECLARED,
    &CONDITIONS_PRESENT,
    &CONDITION_IDS_UNIQUE,
    &CELLS_AGREE,
    &INSTALLED_SAME_AS_CONFIGURED,
    &INVOCATION_SAME_AS_CONFIGURED,
];

/// T03: whether the report of doctor itself reaches the next action of the reader. It looks at duplicate item ids, `fail`
/// cells with no remediation, `missing` cells with no next step, cells that are not checked with no reason for it, items out
/// of the scope (`disabled`, `skipped`) with no reason, items with no cell that is checked, and `implemented` items that
/// hand the user something to do (a remediation on an item not in `NOTE_ITEMS`). It also looks at the conditions of the cells:
/// a condition that is not from a declaration of its item, an item of `TREE` that is in the scope and has no conditions (a row
/// stopped by an exception is not counted), an id repeated in an item, and a cell whose value is not the one its conditions give.
pub fn check_t03(rows: &[Row]) -> Row {
    let origin = here!("check_t03");
    let found = Findings::scan(rows);
    Row::new("T03", origin)
        .judged(found.conditions())
        .evidence(found.evidence(rows.len()))
        .remediation(notes(&found.problems()))
}

/// What T03 found in the rows, kind by kind. A list is empty when its kind has nothing to list.
#[derive(Default)]
struct Findings {
    duplicated: Vec<String>,
    silent_fail: Vec<String>,
    silent_missing: Vec<String>,
    silent_unchecked: Vec<String>,
    silent_scope: Vec<String>,
    no_checked_cell: Vec<String>,
    no_checked_cell_timed_out: Vec<String>,
    task_on_implemented: Vec<String>,
    conditions_undeclared: Vec<String>,
    conditions_missing: Vec<String>,
    duplicated_conditions: Vec<String>,
    conditions_disagree: Vec<String>,
}

impl Findings {
    /// Looks at every row.
    fn scan(rows: &[Row]) -> Self {
        let mut found = Findings {
            duplicated: repeated_ids(rows),
            ..Findings::default()
        };
        for row in rows {
            found.scan_row(row);
        }
        found
    }

    /// Looks at one row: an item out of the scope only needs a reason; an active item is looked at for its conditions, for the cells
    /// it checked, and for what it tells the reader.
    fn scan_row(&mut self, row: &Row) {
        if row.scope != Scope::Active {
            let has_reason = row.evidence.get("reason").is_some_and(J::truthy);
            if !has_reason {
                self.silent_scope
                    .push(format!("{}/{}", row.id, item_state(row).as_str()));
            }
            return;
        }
        self.scan_conditions(row);
        self.scan_checked_cells(row);
        if item_state(row) == State::Implemented
            && !row.remediation.is_empty()
            && !NOTE_ITEMS.contains(&row.id.as_str())
        {
            self.task_on_implemented.push(row.id.clone());
        }
        self.scan_silent_cells(row);
    }

    /// The conditions of an active row: that they come from the declarations of the item, that an item of `TREE` has some (a row
    /// that crashed is not counted), that their ids are not repeated, and that each cell has the value its conditions give.
    fn scan_conditions(&mut self, row: &Row) {
        let decls = declared(&row.id);
        if row
            .conditions
            .iter()
            .any(|c| !decls.is_some_and(|d| d.iter().any(|decl| std::ptr::eq(*decl, c.decl))))
        {
            self.conditions_undeclared.push(row.id.clone());
        }
        let crashed = row.evidence.get("crash").is_some();
        if !crashed && row.conditions.is_empty() && TREE.iter().any(|(id, _, _)| *id == row.id.as_str()) {
            self.conditions_missing.push(row.id.clone());
        }
        if !duplicated_ids(&row.conditions).is_empty() {
            self.duplicated_conditions.push(row.id.clone());
        }
        if !row.conditions.is_empty() {
            let judged = Conds::of(&row.conditions);
            for cell in CELLS {
                if judged.verdict(cell) != row.cell(cell) {
                    self.conditions_disagree.push(format!("{}/{cell}", row.id));
                }
            }
        }
    }

    /// Whether the row checked a cell at all. A row that met a timeout (`timedOut`) has no checked cell because the process did not
    /// end in time, not because the item was written wrong, so it is told with its own cause.
    fn scan_checked_cells(&mut self, row: &Row) {
        if CELLS.iter().all(|cell| row.cell(cell) == UNCHECKED) {
            if row.evidence.get("timedOut") == Some(&J::Bool(true)) {
                self.no_checked_cell_timed_out.push(row.id.clone());
            } else {
                self.no_checked_cell.push(row.id.clone());
            }
        }
    }

    /// The cells that say nothing to the reader: a cell that is not checked with no reason, a `fail` or `missing` cell with no
    /// remediation.
    fn scan_silent_cells(&mut self, row: &Row) {
        let reasons = row.evidence.get(NOT_CHECKED);
        for cell in CELLS {
            let value = row.cell(cell);
            if value == UNCHECKED {
                if reasons.is_none_or(|r| !r.get(cell).is_some_and(J::truthy)) {
                    self.silent_unchecked.push(format!("{}/{cell}", row.id));
                }
            } else if row.remediation.is_empty() {
                if value == FAIL {
                    self.silent_fail.push(format!("{}/{cell}", row.id));
                } else if value == MISSING {
                    self.silent_missing.push(format!("{}/{cell}", row.id));
                }
            }
        }
    }

    /// The evidence of the row: the number of items, then each list under its name.
    fn evidence(&self, items: usize) -> J {
        let mut evidence = J::obj();
        evidence
            .set("items", items)
            .set("duplicatedIds", self.duplicated.clone())
            .set("failWithoutRemediation", self.silent_fail.clone())
            .set("missingWithoutNextStep", self.silent_missing.clone())
            .set("uncheckedWithoutReason", self.silent_unchecked.clone())
            .set("outOfScopeWithoutReason", self.silent_scope.clone())
            .set("noCheckedCell", self.no_checked_cell.clone())
            .set("noCheckedCellTimedOut", self.no_checked_cell_timed_out.clone())
            .set("taskOnImplemented", self.task_on_implemented.clone())
            .set("conditionsUndeclared", self.conditions_undeclared.clone())
            .set("conditionsMissing", self.conditions_missing.clone())
            .set("duplicatedConditionIds", self.duplicated_conditions.clone())
            .set("conditionsDisagree", self.conditions_disagree.clone());
        evidence
    }

    /// The sentences for the reader, one for each kind that has something to list.
    fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        if !self.duplicated.is_empty() {
            problems.push(msg!(
                "doctor.t03.duplicated",
                "項目 id が重複している（実装の誤り）: {ids}",
                ids = list(&self.duplicated)
            ));
        }
        if !self.silent_fail.is_empty() {
            problems.push(msg!(
                "doctor.t03.silent_fail",
                "fail なのに次にすることが無い: {cells}",
                cells = list(&self.silent_fail)
            ));
        }
        if !self.silent_missing.is_empty() {
            problems.push(msg!(
                "doctor.t03.silent_missing",
                "missing なのに次にすることが無い: {cells}",
                cells = list(&self.silent_missing)
            ));
        }
        if !self.silent_unchecked.is_empty() {
            problems.push(msg!(
                "doctor.t03.silent_unchecked",
                "確認しない観点なのに理由が無い: {cells}",
                cells = list(&self.silent_unchecked)
            ));
        }
        if !self.silent_scope.is_empty() {
            problems.push(msg!(
                "doctor.t03.silent_scope",
                "対象外の項目（disabled・skipped）なのに理由が無い: {items}",
                items = list(&self.silent_scope)
            ));
        }
        if !self.no_checked_cell.is_empty() {
            problems.push(msg!(
                "doctor.t03.no_checked_cell",
                "確認した観点が 1 つも無い（実装の誤り）: {ids}",
                ids = list(&self.no_checked_cell)
            ));
        }
        if !self.no_checked_cell_timed_out.is_empty() {
            problems.push(msg!(
                "doctor.t03.no_checked_cell_timed_out",
                "外部のプロセスのタイムアウトで、確認した観点が 1 つも無い（実装の誤りではない。マシンの負荷が下がってから doctor をもう一度実行する）: {ids}",
                ids = list(&self.no_checked_cell_timed_out)
            ));
        }
        if !self.task_on_implemented.is_empty() {
            problems.push(msg!(
                "doctor.t03.task_on_implemented",
                "implemented の項目なのに、次にすることがユーザに作業を求めている（確認するのは doctor。注を持てる項目の一覧にも無い）: {ids}",
                ids = list(&self.task_on_implemented)
            ));
        }
        problems.extend(self.condition_problems());
        problems
    }

    /// The sentences for the kinds that are about the conditions of the cells.
    fn condition_problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        if !self.conditions_undeclared.is_empty() {
            problems.push(msg!(
                "doctor.t03.conditions_undeclared",
                "項目の宣言から出たのではない条件を持つ（実装の誤り）: {ids}",
                ids = list(&self.conditions_undeclared)
            ));
        }
        if !self.conditions_missing.is_empty() {
            problems.push(msg!(
                "doctor.t03.conditions_missing",
                "対象にあるのに条件を持たない（実装の誤り）: {ids}",
                ids = list(&self.conditions_missing)
            ));
        }
        if !self.duplicated_conditions.is_empty() {
            problems.push(msg!(
                "doctor.t03.duplicated_conditions",
                "項目の中で条件の id が重複している（実装の誤り）: {ids}",
                ids = list(&self.duplicated_conditions)
            ));
        }
        if !self.conditions_disagree.is_empty() {
            problems.push(msg!(
                "doctor.t03.conditions_disagree",
                "観点の結果が、その観点の条件から決まる結果と違う（実装の誤り）: {cells}",
                cells = list(&self.conditions_disagree)
            ));
        }
        problems
    }

    /// The conditions of T03: one for each kind, `pass` when its list is empty, otherwise `fail` with the list as the reason. The
    /// installed and invocation cells repeat the configured cell.
    fn conditions(&self) -> Conds {
        let mut conds = Conds::new(DECLS);
        for (decl, found) in [
            (&UNIQUE_IDS, &self.duplicated),
            (&FAIL_HAS_REMEDIATION, &self.silent_fail),
            (&MISSING_HAS_NEXT_STEP, &self.silent_missing),
            (&UNCHECKED_HAS_REASON, &self.silent_unchecked),
            (&OUT_OF_SCOPE_HAS_REASON, &self.silent_scope),
            (&HAS_CHECKED_CELL, &self.no_checked_cell),
            (&HAS_CHECKED_CELL_UNLESS_TIMED_OUT, &self.no_checked_cell_timed_out),
            (&NO_TASK_ON_IMPLEMENTED, &self.task_on_implemented),
            (&CONDITIONS_DECLARED, &self.conditions_undeclared),
            (&CONDITIONS_PRESENT, &self.conditions_missing),
            (&CONDITION_IDS_UNIQUE, &self.duplicated_conditions),
            (&CELLS_AGREE, &self.conditions_disagree),
        ] {
            let (outcome, reason) = if found.is_empty() {
                (Outcome::Pass, String::new())
            } else {
                (Outcome::Fail, list(found))
            };
            conds.put(decl, "", outcome, reason);
        }
        conds.same_as(&INSTALLED_SAME_AS_CONFIGURED, "configured");
        conds.same_as(&INVOCATION_SAME_AS_CONFIGURED, "configured");
        conds
    }
}

/// The ids that more than one row has (sorted).
fn repeated_ids(rows: &[Row]) -> Vec<String> {
    let mut seen: Vec<(String, usize)> = Vec::new();
    for row in rows {
        match seen.iter_mut().find(|(id, _)| *id == row.id) {
            Some(slot) => slot.1 += 1,
            None => seen.push((row.id.clone(), 1)),
        }
    }
    let mut duplicated: Vec<String> = seen.into_iter().filter(|(_, n)| *n > 1).map(|(id, _)| id).collect();
    duplicated.sort();
    duplicated
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::doctor::conditions::decl::Decl;
    use crate::agents::doctor::row::{PASS, Verdict, disabled, skipped};
    use crate::agents::doctor::t::{t01, t02};
    use crate::pyjson::value::Json as J;

    fn row(id: &str, cells: [Verdict; 3], remediation: &str, reasons: &[&str]) -> Row {
        let mut evidence = J::obj();
        if !reasons.is_empty() {
            let mut why = J::obj();
            for cell in reasons {
                why.set(cell, "理由");
            }
            evidence.set(NOT_CHECKED, why);
        }
        Row::new(id, here!("probe"))
            .cells(cells[0], cells[1], cells[2])
            .evidence(evidence)
            .remediation(remediation)
    }

    fn strings(row: &Row, key: &str) -> Vec<String> {
        match row.evidence.get(key) {
            Some(J::Array(items)) => items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect(),
            _ => Vec::new(),
        }
    }

    // Passing example: a fail with a remediation, a missing with a next step, a cell that is not checked with a reason, a
    // skipped item and a disabled item with a reason do not fail T03.
    #[test]
    fn t03_passes_rows_that_say_what_to_do() {
        let rows = [
            row("ZZ-probe", [PASS, PASS, PASS], "", &[]),
            row("ZZ-fail", [FAIL, PASS, PASS], "直す", &[]),
            row("ZZ-missing", [MISSING, PASS, PASS], "埋める", &[]),
            row("ZZ-unchecked", [PASS, PASS, UNCHECKED], "", &["invocation"]),
            skipped("ZZ-skipped", "対象外の理由", None, here!("probe")),
            disabled("ZZ-disabled", "無効にした理由", None, here!("probe")),
        ];
        assert_eq!(check_t03(&rows).values(), [PASS, PASS, PASS]);
    }

    // Failing example: a fail without a remediation.
    #[test]
    fn t03_catches_fail_without_remediation() {
        let rows = [
            row("ZZ-probe", [PASS, PASS, PASS], "", &[]),
            row("ZZ-probe", [FAIL, PASS, PASS], "", &[]),
        ];
        let t03 = check_t03(&rows);
        assert_eq!(t03.invocation, FAIL);
        assert_eq!(strings(&t03, "failWithoutRemediation"), ["ZZ-probe/configured"]);
    }

    // Failing example: a missing without a next step (and no fail, so only this rule is hit).
    #[test]
    fn t03_catches_missing_without_a_next_step() {
        let rows = [row("ZZ-probe", [MISSING, PASS, PASS], "", &[])];
        let t03 = check_t03(&rows);
        assert_eq!(t03.invocation, FAIL);
        assert_eq!(strings(&t03, "missingWithoutNextStep"), ["ZZ-probe/configured"]);
        assert!(strings(&t03, "failWithoutRemediation").is_empty());
    }

    // Failing example: a cell that is not checked without a reason (it is picked up even if the reason is only in another
    // cell).
    #[test]
    fn t03_catches_unchecked_without_reason() {
        let rows = [row("ZZ-probe", [UNCHECKED, PASS, UNCHECKED], "", &["installed"])];
        let t03 = check_t03(&rows);
        assert_eq!(t03.invocation, FAIL);
        assert_eq!(
            strings(&t03, "uncheckedWithoutReason"),
            ["ZZ-probe/configured", "ZZ-probe/invocation"]
        );
    }

    // Failing example: an item out of the scope without a reason. Passing example: with a reason (in the first test).
    #[test]
    fn t03_catches_out_of_scope_without_reason() {
        let mut quiet = skipped("ZZ-probe", "x", None, here!("probe"));
        quiet.evidence = J::obj();
        let t03 = check_t03(&[quiet]);
        assert_eq!(t03.invocation, FAIL);
        assert_eq!(strings(&t03, "outOfScopeWithoutReason"), ["ZZ-probe/skipped"]);
    }

    // Failing example: an item with no cell that is checked. Passing example: one checked cell is enough (the second row).
    #[test]
    fn t03_catches_a_row_with_no_checked_cell() {
        let all_unchecked = row(
            "ZZ-probe",
            [UNCHECKED; 3],
            "",
            &["configured", "installed", "invocation"],
        );
        let t03 = check_t03(&[all_unchecked]);
        assert_eq!(t03.invocation, FAIL);
        assert_eq!(strings(&t03, "noCheckedCell"), ["ZZ-probe"]);
        let one = row(
            "ZZ-probe",
            [PASS, UNCHECKED, UNCHECKED],
            "",
            &["installed", "invocation"],
        );
        assert_eq!(check_t03(&[one]).values(), [PASS, PASS, PASS]);
    }

    // An item with no checked cell is told with its cause: a timeout (`timedOut`) is not called an implementation error, and a
    // row with no checked cell for any other reason still is. Both keep T03 failing (the rule is unchanged). Failing
    // example: the same row with and without `timedOut`.
    #[test]
    fn t03_tells_a_timeout_from_an_implementation_error_for_a_row_with_no_checked_cell() {
        let all = ["configured", "installed", "invocation"];
        let plain = row("ZZ-probe", [UNCHECKED; 3], "", &all);
        let mut timed = row("ZZ-timed", [UNCHECKED; 3], "", &all);
        timed.evidence.set("timedOut", true);
        let wrong = check_t03(&[plain]);
        assert_eq!(wrong.invocation, FAIL);
        assert_eq!(strings(&wrong, "noCheckedCell"), ["ZZ-probe"]);
        assert!(strings(&wrong, "noCheckedCellTimedOut").is_empty());
        assert!(wrong.remediation.contains("実装の誤り") && !wrong.remediation.contains("タイムアウト"));
        let cut = check_t03(&[timed]);
        assert_eq!(cut.invocation, FAIL);
        assert!(strings(&cut, "noCheckedCell").is_empty());
        assert_eq!(strings(&cut, "noCheckedCellTimedOut"), ["ZZ-timed"]);
        assert!(cut.remediation.contains("タイムアウト"));
        assert!(cut.remediation.contains("実装の誤りではない"));
    }

    // Failing example: duplicate item ids.
    #[test]
    fn t03_catches_duplicate_ids() {
        let rows = [
            row("ZZ-probe", [PASS, PASS, PASS], "", &[]),
            row("ZZ-probe", [PASS, PASS, PASS], "", &[]),
        ];
        let t03 = check_t03(&rows);
        assert_eq!(t03.invocation, FAIL);
        assert_eq!(strings(&t03, "duplicatedIds"), ["ZZ-probe"]);
    }

    // Failing example: an `implemented` item that has a remediation but is not one of the items that may keep a note (it
    // hands the user something to do; doctor does the checking). Passing examples next to it: the same row with an empty
    // remediation, the same remediation on an item that may keep a note, and the same remediation on a `defect` (where
    // it is the fix).
    #[test]
    fn t03_catches_a_task_on_an_implemented_item() {
        let task = "ユーザが確認する";
        let caught = check_t03(&[row("ZZ-probe", [PASS, PASS, PASS], task, &[])]);
        assert_eq!(caught.invocation, FAIL);
        assert_eq!(strings(&caught, "taskOnImplemented"), ["ZZ-probe"]);
        assert_eq!(
            check_t03(&[row("ZZ-probe", [PASS, PASS, PASS], "", &[])]).values(),
            [PASS, PASS, PASS]
        );
        // The row has no conditions, so T03 may name an item of `TREE` for that (`conditionsMissing`); what matters
        // here is that no note-keeping item is named as one that hands the user a task.
        for id in NOTE_ITEMS {
            let kept = check_t03(&[row(id, [PASS, PASS, PASS], task, &[])]);
            assert!(strings(&kept, "taskOnImplemented").is_empty(), "{id}");
        }
        assert_eq!(
            check_t03(&[row("ZZ-probe", [FAIL, PASS, PASS], task, &[])]).values(),
            [PASS, PASS, PASS]
        );
    }

    fn decl(decls: &'static [&'static Decl], id: &str) -> &'static Decl {
        decls.iter().find(|d| d.id == id).copied().expect("declaration")
    }

    /// A T01 row whose conditions are put by `build`, from the declarations of T01.
    fn t01_row(build: impl Fn(&mut Conds)) -> Row {
        let mut conds = Conds::new(t01::DECLS);
        build(&mut conds);
        Row::new("T01", here!("probe")).judged(conds)
    }

    fn all_pass(conds: &mut Conds) {
        conds.check(decl(t01::DECLS, "exists"), "log", true);
        conds.check(decl(t01::DECLS, "is_dir"), "log", true);
        conds.check(decl(t01::DECLS, "invocation.same_as_configured"), "", true);
    }

    // The conditions of a cell are looked at four ways, each with a failing example and a passing one next to it. (1) A
    // condition comes from a declaration of its item: a T01 row that holds a condition of T02's declaration fails, and so does a
    // row of an id outside `TREE` with conditions; a T01 row with its own passes. (2) An item of `TREE` has conditions: a row with
    // none fails (a row stopped by an exception and an id outside `TREE` do not). (3) An id is not repeated in an item. (4) A cell has the value its conditions give: a row
    // whose cell was set by hand to another value fails.
    #[test]
    fn t03_looks_at_the_conditions_of_the_cells() {
        assert_eq!(check_t03(&[t01_row(all_pass)]).values(), [PASS, PASS, PASS]);
        let mut foreign = Conds::new(t02::DECLS);
        foreign.check(decl(t02::DECLS, "settings.exists"), "", true);
        foreign.check(decl(t02::DECLS, "settings.loader_warning"), "", true);
        foreign.check(decl(t02::DECLS, "settings.unknown_keys"), "", true);
        let foreign_row = Row::new("T01", here!("probe")).judged(foreign.clone());
        let wrong = check_t03(&[foreign_row]);
        assert_eq!(wrong.invocation, FAIL);
        assert_eq!(strings(&wrong, "conditionsUndeclared"), ["T01"]);
        let own_row = Row::new("T02", here!("probe")).judged(foreign);
        assert_eq!(check_t03(&[own_row]).values(), [PASS, PASS, PASS]);
        let mut none_declared = Conds::new(t01::DECLS);
        all_pass(&mut none_declared);
        let on_undeclared = check_t03(&[Row::new("ZZ-probe", here!("probe")).judged(none_declared)]);
        assert_eq!(on_undeclared.invocation, FAIL);
        assert_eq!(strings(&on_undeclared, "conditionsUndeclared"), ["ZZ-probe"]);

        let none = Row::new("T01", here!("probe")).cells(PASS, PASS, PASS);
        let missing = check_t03(&[none]);
        assert_eq!(missing.invocation, FAIL);
        assert_eq!(strings(&missing, "conditionsMissing"), ["T01"]);
        // Every item of `TREE` is held to this, not only the ones that had declarations first: none is let through for lacking a declaration.
        for (id, _, _) in TREE {
            let bare = check_t03(&[Row::new(id, here!("probe")).cells(PASS, PASS, PASS)]);
            assert_eq!(bare.invocation, FAIL, "{id}");
            assert_eq!(strings(&bare, "conditionsMissing"), [id.to_string()], "{id}");
        }
        assert_eq!(
            strings(&check_t03(&[row("ZZ-probe", [PASS; 3], "", &[])]), "conditionsMissing"),
            Vec::<String>::new()
        );
        let crashed = crate::agents::doctor::collect::crashed_rows(&["T01"], "probe");
        assert_eq!(check_t03(&crashed).values(), [PASS, PASS, PASS]);

        let twice = t01_row(|conds| {
            all_pass(conds);
            conds.check(decl(t01::DECLS, "exists"), "log", true);
        });
        let repeated = check_t03(&[twice]);
        assert_eq!(repeated.invocation, FAIL);
        assert_eq!(strings(&repeated, "duplicatedConditionIds"), ["T01"]);

        let mut changed = t01_row(all_pass);
        changed.configured = FAIL;
        let disagree = check_t03(&[changed]);
        assert_eq!(disagree.invocation, FAIL);
        assert_eq!(strings(&disagree, "conditionsDisagree"), ["T01/configured"]);
    }

    // A row stopped by an exception has a remediation, so it does not fail T03.
    #[test]
    fn t03_accepts_crash_rows() {
        let rows = crate::agents::doctor::collect::crashed_rows(&["C09", "C10"], "probe");
        assert_eq!(check_t03(&rows).values(), [PASS, PASS, PASS]);
    }

    // T03 lists one condition for each kind of problem it looks at (12) and the two that repeat them in the other cells. Passing
    // example: rows with no problem make every one "pass", in the order declared. Failing example: a fail without a remediation
    // makes that condition (and no other) fail with the cell as the reason, and the other two cells fail with it (the 3 cells of
    // T03 have one value); and a duplicated id fails the first condition alone.
    #[test]
    fn t03_lists_a_condition_for_each_kind_of_problem() {
        let clean = check_t03(&[row("ZZ-probe", [PASS, PASS, PASS], "", &[])]);
        let ids: Vec<&str> = clean.conditions.iter().map(|c| c.id.as_str()).collect();
        let declared: Vec<&str> = DECLS.iter().map(|d| d.id).collect();
        assert_eq!(ids, declared);
        assert_eq!(ids.len(), 14);
        assert!(clean.conditions.iter().all(|c| c.outcome == Outcome::Pass));

        let silent = check_t03(&[row("ZZ-probe", [FAIL, PASS, PASS], "", &[])]);
        let failed: Vec<(&str, &str)> = silent
            .conditions
            .iter()
            .filter(|c| c.outcome != Outcome::Pass)
            .map(|c| (c.id.as_str(), c.reason.as_str()))
            .collect();
        assert_eq!(
            failed,
            [
                ("fail.has_remediation", "ZZ-probe/configured"),
                ("installed.same_as_configured", ""),
                ("invocation.same_as_configured", "")
            ]
        );
        assert_eq!(silent.values(), [FAIL, FAIL, FAIL]);

        let twice = check_t03(&[
            row("ZZ-probe", [PASS, PASS, PASS], "", &[]),
            row("ZZ-probe", [PASS, PASS, PASS], "", &[]),
        ]);
        assert_eq!(twice.conditions[0].id, "ids.unique");
        assert_eq!(twice.conditions[0].outcome, Outcome::Fail);
        assert_eq!(twice.conditions[0].reason, "ZZ-probe");
        assert_eq!(
            twice.conditions.iter().filter(|c| c.outcome == Outcome::Fail).count(),
            3
        );
    }
}
