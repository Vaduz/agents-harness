//! The conditions that the cells of an item check, one line each (shown by `harness doctor -v` and as `conditions` of
//! `--json`).
//!
//! An item that has conditions builds them with `Conds` and gets the values of its cells from them (`Row::judged`), so that
//! the value of a cell cannot disagree with its conditions: a cell fails if any of its conditions fails; otherwise it is
//! `missing` if any is missing; otherwise it is not checked if any is not checked; otherwise (all pass) it passes. A cell with
//! no condition is not checked.
//!
//! Each file below holds one kind of thing, and a caller names the file it uses:
//! - decl.rs: the types of a declaration (`Decl`, `CellOf`, `Per`, `Reach`, `Form`, `Exc`) and the constructors of a cell
//!   that has nothing to check (`fixed_pass`, `same_as_configured`).
//! - conds.rs: what a row holds of them: the result of a condition (`Outcome`), a condition (`Condition`), and the set an item puts
//!   its conditions into and judges its cells by (`Conds`).
//! - reused_decls.rs: the exceptions and the declaration that items of several groups use, with their sentences.
//! - registry.rs: the items and their declarations (`registered`, `declared`). It is the only file that reads c/, gh/, h/, t/,
//!   and node.rs, and it changes when an item is added.
//! - words.rs: the words of a declaration that only the document shows (`Arg`, `Label`, `Phrase`).
//! - doc_lines.rs: the lines of docs/doctor.md#項目ごとの内容と詳細 made from the declarations (`doc_lines`, `doc_block`).

pub(super) mod conds;
pub(super) mod decl;
pub(crate) mod doc_lines;
#[cfg(test)]
mod probe;
pub(crate) mod registry;
pub(super) mod reused_decls;
pub(crate) mod words;
