//! The declarations the unit tests of conditions share: a few items' worth of declarations of every kind.

use super::conds::Outcome;
use super::decl::{CellOf, Decl, Exc, Per, Reach};
use crate::agents::doctor::conditions::words::{Arg, Label};
use crate::i18n::Lang;

pub(super) fn probe_text(_: Lang, arg: &str) -> String {
    format!("条件 {arg}")
}

pub(super) fn reason_text(_: Lang, arg: &str) -> String {
    format!("{arg} が無い")
}

const ABSENT: Exc = Exc {
    name: "absent",
    outcome: Outcome::Missing,
    arg: Arg::Path,
    reason: reason_text,
};

pub(super) static CONFIG_A: Decl = Decl {
    id: "a",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: probe_text,
    exceptions: &[ABSENT],
    reach: Reach::Always,
};

pub(super) static CONFIG_B: Decl = Decl {
    id: "b",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: probe_text,
    exceptions: &[],
    reach: Reach::Always,
};

pub(super) static INSTALLED_DIR: Decl = Decl {
    id: "dir",
    cell: CellOf::One("installed"),
    per: Per::Fixed(&["x", "y"]),
    text: probe_text,
    exceptions: &[
        Exc {
            name: "slow",
            outcome: Outcome::NotChecked,
            arg: Arg::Process,
            reason: reason_text,
        },
        Exc {
            name: "gone",
            outcome: Outcome::NotChecked,
            arg: Arg::Location,
            reason: reason_text,
        },
    ],
    reach: Reach::Always,
};

pub(super) static INVOCATION_TOOL: Decl = Decl {
    id: "tool",
    cell: CellOf::One("invocation"),
    per: Per::Runtime(Label::Tool),
    text: probe_text,
    exceptions: &[],
    reach: Reach::Always,
};

pub(super) static EVERY_CELL: Decl = Decl {
    id: "seed",
    cell: CellOf::All3,
    per: Per::One,
    text: probe_text,
    exceptions: &[ABSENT],
    reach: Reach::Branch,
};

pub(super) static OTHER_ITEM: Decl = Decl {
    id: "other",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: probe_text,
    exceptions: &[],
    reach: Reach::Always,
};

pub(super) static PROBE: &[&Decl] = &[&CONFIG_A, &CONFIG_B, &INSTALLED_DIR, &INVOCATION_TOOL, &EVERY_CELL];
