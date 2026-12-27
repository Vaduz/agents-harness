//! What an item builds up while it makes its row: the conditions, the evidence, and the sentences of the remediation.

use super::cell::{note_not_checked, timed_out_cell};
use crate::agents::doctor::conditions::conds::Conds;
use crate::agents::doctor::conditions::decl::{CellOf, Decl};
use crate::agents::doctor::row::{Origin, Row};
use crate::i18n;
use crate::pyjson::value::Json as J;

/// The row that one item is building: the conditions it has put (`conds`), the evidence it has written (`evidence`), and the
/// sentences that tell what to fix (`notes`, in the order they were found). The three go around together, so that a function
/// that changes one cannot leave the others behind. A caller joins `notes` the way its item shows them (`words::notes`,
/// `words::sentences`) and gives the result to `Row::remediation`.
#[derive(Debug)]
pub struct Draft {
    pub conds: Conds,
    pub evidence: J,
    pub notes: Vec<String>,
}

impl Draft {
    /// A draft with no condition, no evidence and no sentence, for the declarations of an item.
    pub fn new(declared: &'static [&'static Decl]) -> Draft {
        Draft {
            conds: Conds::new(declared),
            evidence: J::obj(),
            notes: Vec::new(),
        }
    }

    /// A draft that starts from the conditions and the evidence an item has already made (a row function that receives the
    /// evidence from its caller, or one whose conditions do not start from `Conds::new(DECLS)`).
    pub fn of(conds: Conds, evidence: J) -> Draft {
        Draft {
            conds,
            evidence,
            notes: Vec::new(),
        }
    }

    /// Puts a condition by one of its exceptions (`name`; the ones that leave it not checked, and `no_bootstrap` of T10), and the reason
    /// of the exception in `notCheckedHere` of its cell (the sentence of the condition and the one of the evidence are the same function). `per` is the value of the declaration
    /// (empty for `Per::One`) and `arg` the argument of the reason. A declaration of `CellOf::All3` has no one cell, so only its
    /// conditions are put.
    pub fn put_not_checked(&mut self, decl: &'static Decl, per: &str, name: &str, arg: &str) {
        if let (CellOf::One(cell), Some(exc)) = (decl.cell, decl.exceptions.iter().find(|exc| exc.name == name)) {
            note_not_checked(&mut self.evidence, cell, (exc.reason)(i18n::language::current(), arg));
        }
        self.conds.put_exc(decl, per, name, arg);
    }

    /// Puts a condition as not checked because a process did not end in time: the cell of the declaration goes through
    /// `timed_out_cell()` and the condition takes the `timed_out` exception, both with `shown`. A declaration of `CellOf::All3` has no
    /// one cell, so only its condition is put.
    pub fn put_timed_out(&mut self, decl: &'static Decl, per: &str, shown: &str) {
        if let CellOf::One(cell) = decl.cell {
            timed_out_cell(&mut self.evidence, cell, shown);
        }
        self.conds.put_exc(decl, per, "timed_out", shown);
    }

    /// The row with the cells judged by the conditions and the evidence as it stands. The remediation is the caller's to give.
    pub fn row(self, id: &str, origin: Origin) -> Row {
        Row::new(id, origin).judged(self.conds).evidence(self.evidence)
    }
}
