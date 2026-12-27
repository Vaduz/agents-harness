//! Rows and condition declarations that the unit tests of doctor share.

use crate::agents::doctor::conditions::words::Arg;
use crate::here;

use super::conditions::conds::Outcome;
use super::conditions::decl::{CellOf, Decl, Exc, Per, Reach};
use super::row::{FAIL, MISSING, PASS, Row, State, Verdict, disabled, skipped};

pub(super) fn probe(id: &str) -> Row {
    Row::new(id, here!("probe")).cells(PASS, PASS, PASS)
}

pub(super) fn one_probe() -> Vec<Row> {
    vec![probe("X01")]
}

pub(super) fn row_of(id: &str, verdict: Verdict) -> Row {
    Row::new(id, here!("probe")).cells(verdict, verdict, verdict)
}

/// A row in the state `state`, built the way an item builds it.
pub(super) fn row_in(id: &str, state: State) -> Row {
    let origin = here!("probe");
    match state {
        State::Implemented => row_of(id, PASS),
        State::Defect => row_of(id, FAIL),
        State::Partial => Row::new(id, origin).cells(PASS, MISSING, PASS),
        State::Missing => row_of(id, MISSING),
        State::Disabled => disabled(id, "設定で無効", None, origin),
        State::Skipped => skipped(id, "対象外", None, origin),
    }
}

// Declarations for the rows below (the sentences are fixed, not messages): a configured condition for each value of its set,
// an installed one, and an invocation one that is not checked with the reason "理由X".
pub(super) static PROBE_CONFIGURED: Decl = Decl {
    id: "a",
    cell: CellOf::One("configured"),
    per: Per::Fixed(&["満たす", "満たさない"]),
    text: |_, arg| format!("{arg}条件"),
    exceptions: &[],
    reach: Reach::Always,
};
pub(super) static PROBE_INSTALLED: Decl = Decl {
    id: "c",
    cell: CellOf::One("installed"),
    per: Per::One,
    text: |_, _| "実体の条件".to_string(),
    exceptions: &[],
    reach: Reach::Always,
};
pub(super) static PROBE_INVOCATION: Decl = Decl {
    id: "d",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |_, _| "確認しない条件".to_string(),
    exceptions: &[Exc {
        name: "unreachable",
        outcome: Outcome::NotChecked,
        arg: Arg::None,
        reason: |_, _| "理由X".to_string(),
    }],
    reach: Reach::Always,
};
pub(super) static PROBE_DECLS: &[&Decl] = &[&PROBE_CONFIGURED, &PROBE_INSTALLED, &PROBE_INVOCATION];
