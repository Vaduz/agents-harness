//! Output and writes.
//!
//! This file only names the children; each of them has one meaning space.
//!
//! - `list` — the list of the first stage (what will be touched) and the names of the results in it.
//! - `write` — the writes that follow the plan (the files, the copies kept beside them, the objects, the record).
//! - `report` — the second stage (what was done and what to do next) and the message when a write failed.

pub mod list;
pub mod report;
pub mod write;

#[cfg(test)]
mod test_support;
