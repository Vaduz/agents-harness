//! The row types of doctor: the value of a cell, the scope and the state of an item, where a check is located, and the row
//! one item returns.

use crate::pyjson::value::Json as J;

use super::conditions::conds::{Condition, Conds};

/// The values of the 3 cells that one item has. `Unchecked` is a cell that doctor does not check (the reason is in the
/// evidence `notCheckedHere`); it is `null` in `--json` and is left out of the state of the item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Verdict {
    Pass,
    Fail,
    Missing,
    Unchecked,
}

impl Verdict {
    pub fn as_str(self) -> &'static str {
        match self {
            Verdict::Pass => "pass",
            Verdict::Fail => "fail",
            Verdict::Missing => "missing",
            Verdict::Unchecked => "—",
        }
    }
}

pub use Verdict::{Fail as FAIL, Missing as MISSING, Pass as PASS, Unchecked as UNCHECKED};

/// Whether an item is in the scope of this clone. `Disabled` is an item that a setting turned off (it is shown); `Skipped`
/// is an item that the language guard or the kind of the repository took out of the scope (it is shown only with `-v`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Scope {
    Active,
    Disabled,
    Skipped,
}

/// The state of an item (→ docs/decisions/doctor.md#doctor-の判定は項目の状態-6-つと欄の値-4-つで返す).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum State {
    Implemented,
    Defect,
    Partial,
    Missing,
    Disabled,
    Skipped,
}

/// All the states, in the order of the summary.
pub const STATES: [State; 6] = [
    State::Implemented,
    State::Defect,
    State::Partial,
    State::Missing,
    State::Disabled,
    State::Skipped,
];

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            State::Implemented => "implemented",
            State::Defect => "defect",
            State::Partial => "partial",
            State::Missing => "missing",
            State::Disabled => "disabled",
            State::Skipped => "skipped",
        }
    }

    /// Whether this state makes the exit code 1 (`defect` and `partial`).
    pub fn fails_the_run(self) -> bool {
        matches!(self, State::Defect | State::Partial)
    }
}

/// The evidence key that holds the reason for a cell that doctor does not check by design.
pub const NOT_CHECKED: &str = "notCheckedHere";
/// The 3 cells that one item has.
pub const CELLS: [&str; 3] = ["configured", "installed", "invocation"];

/// The location of the check that returned an item ("What is checked" in the output for people and `refs.check` of
/// `--json`). It gives the path and line of the Rust source in this repository (output that comes from the
/// implementation).
#[derive(Clone, Copy, Debug)]
pub struct Origin {
    pub function: &'static str,
    pub file: &'static str,
    pub line: u32,
}

/// Write `here!("check_t01")` at the head of a check function to record its location.
#[macro_export]
macro_rules! here {
    ($function:expr) => {
        $crate::agents::doctor::row::Origin {
            function: $function,
            file: file!(),
            line: line!(),
        }
    };
}

/// The result of one item.
#[derive(Clone, Debug)]
pub struct Row {
    pub id: String,
    pub configured: Verdict,
    pub installed: Verdict,
    pub invocation: Verdict,
    pub evidence: J,
    pub remediation: String,
    pub origin: Option<Origin>,
    pub scope: Scope,
    /// The conditions the cells check (empty for a row that did not build them with `Row::judged`, and for an item out of
    /// the scope).
    pub conditions: Vec<Condition>,
}

impl Row {
    /// A row with no cell checked yet. A row that never sets its cells has no checked cell, which T03 reports.
    pub fn new(id: &str, origin: Origin) -> Row {
        Row {
            id: id.to_string(),
            configured: UNCHECKED,
            installed: UNCHECKED,
            invocation: UNCHECKED,
            evidence: J::obj(),
            remediation: String::new(),
            origin: Some(origin),
            scope: Scope::Active,
            conditions: Vec::new(),
        }
    }

    /// Sets the 3 cells from the conditions and keeps the conditions (the value of a cell cannot disagree with its
    /// conditions: `Conds::verdict`).
    pub fn judged(mut self, conds: Conds) -> Row {
        self.configured = conds.verdict("configured");
        self.installed = conds.verdict("installed");
        self.invocation = conds.verdict("invocation");
        self.conditions = conds.into_vec();
        self
    }

    pub fn cells(mut self, configured: Verdict, installed: Verdict, invocation: Verdict) -> Row {
        self.configured = configured;
        self.installed = installed;
        self.invocation = invocation;
        self
    }

    pub fn evidence(mut self, evidence: J) -> Row {
        self.evidence = evidence;
        self
    }

    pub fn remediation(mut self, text: impl Into<String>) -> Row {
        self.remediation = text.into();
        self
    }

    pub fn cell(&self, name: &str) -> Verdict {
        match name {
            "configured" => self.configured,
            "installed" => self.installed,
            _ => self.invocation,
        }
    }

    pub(super) fn values(&self) -> [Verdict; 3] {
        [self.configured, self.installed, self.invocation]
    }
}

/// An item that the language guard or the kind of the repository took out of the scope (`skipped`). The reason is left in
/// evidence.
pub fn skipped(id: &str, reason: &str, extra: Option<J>, origin: Origin) -> Row {
    out_of_scope(id, reason, extra, origin, Scope::Skipped)
}

/// An item that a setting turned off (`disabled`). The reason is left in evidence.
pub fn disabled(id: &str, reason: &str, extra: Option<J>, origin: Origin) -> Row {
    out_of_scope(id, reason, extra, origin, Scope::Disabled)
}

fn out_of_scope(id: &str, reason: &str, extra: Option<J>, origin: Origin, scope: Scope) -> Row {
    let mut evidence = J::obj();
    evidence.set("reason", reason);
    if let Some(J::Object(pairs)) = extra {
        for (key, value) in pairs {
            evidence.set(&key, value);
        }
    }
    let mut row = Row::new(id, origin).evidence(evidence);
    row.scope = scope;
    row
}

/// An item that is not set up yet, which no cell can be checked for (`missing`): all 3 cells are `missing`, with what to
/// do in the remediation.
pub fn not_set_up(id: &str, evidence: J, remediation: impl Into<String>, origin: Origin) -> Row {
    Row::new(id, origin)
        .cells(MISSING, MISSING, MISSING)
        .evidence(evidence)
        .remediation(remediation)
}

/// The state of an item: `disabled` or `skipped` for an item out of the scope; otherwise it follows the cells that are
/// checked (a cell that is `Unchecked` is left out): `defect` if any is `fail`, `implemented` if all are `pass`, `missing`
/// if all are `missing`, and `partial` if `pass` and `missing` are mixed. A row with no checked cell is a mistake of
/// doctor (T03 reports it), so it is a `defect`, which makes the exit code 1 instead of hiding it.
pub fn item_state(row: &Row) -> State {
    match row.scope {
        Scope::Disabled => return State::Disabled,
        Scope::Skipped => return State::Skipped,
        Scope::Active => {}
    }
    let checked: Vec<Verdict> = row.values().into_iter().filter(|value| *value != UNCHECKED).collect();
    if checked.is_empty() || checked.contains(&FAIL) {
        State::Defect
    } else if checked.iter().all(|value| *value == PASS) {
        State::Implemented
    } else if checked.iter().all(|value| *value == MISSING) {
        State::Missing
    } else {
        State::Partial
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::doctor::fixtures::row_in;

    // The state of an item follows the cells that are checked: a `fail` makes it defect; all `pass` is implemented; all
    // `missing` is missing; `pass` and `missing` mixed is partial. A cell that is not checked is left out, and a row out of the
    // scope keeps its scope. Each rule has an example that breaks it next to one that does not.
    #[test]
    fn the_state_follows_the_cells_that_are_checked() {
        let state =
            |cells: [Verdict; 3]| item_state(&Row::new("C05", here!("probe")).cells(cells[0], cells[1], cells[2]));
        assert_eq!(state([PASS, PASS, PASS]), State::Implemented);
        assert_eq!(state([PASS, PASS, UNCHECKED]), State::Implemented);
        assert_eq!(state([PASS, FAIL, UNCHECKED]), State::Defect);
        assert_eq!(state([MISSING, FAIL, PASS]), State::Defect);
        assert_eq!(state([MISSING, MISSING, MISSING]), State::Missing);
        assert_eq!(state([MISSING, UNCHECKED, UNCHECKED]), State::Missing);
        assert_eq!(state([PASS, MISSING, UNCHECKED]), State::Partial);
        assert_eq!(state([PASS, MISSING, PASS]), State::Partial);
        // A row with no checked cell is a mistake of doctor: it is a defect, not hidden as implemented.
        assert_eq!(state([UNCHECKED, UNCHECKED, UNCHECKED]), State::Defect);
        let origin = here!("probe");
        assert_eq!(item_state(&skipped("C16", "理由", None, origin)), State::Skipped);
        assert_eq!(item_state(&disabled("C16", "理由", None, origin)), State::Disabled);
    }

    // The exit code is 1 for a defect or a partial item and 0 for the others; a missing, a disabled and a skipped item do not
    // make it 1. A failing example: a partial item that leaves the exit code at 0.
    #[test]
    fn only_defect_and_partial_make_the_run_fail() {
        for state in STATES {
            let rows = [row_in("C05", State::Implemented), row_in("C06", state)];
            let fails = rows.iter().any(|row| item_state(row).fails_the_run());
            assert_eq!(fails, matches!(state, State::Defect | State::Partial), "{state:?}");
        }
    }
}
