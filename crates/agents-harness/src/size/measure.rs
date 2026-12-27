//! How each language is measured: what a measurer is given and what it hands back.
//!
//! A language is added by a row in `SIZES` in `crates/agents-harness/src/languages/size.rs` and a branch in `measure` here.
//! A measurer hands back its findings in the one form of `finding`, so that the judgment does not depend on the language.

use std::path::Path;

use super::finding::Finding;
use super::rust;
use super::typescript;
use crate::languages::size::{Limits, Size};

/// What a measurer is given.
pub struct Context<'a> {
    pub root: &'a Path,
    /// The tracked files of the repository, relative to its root.
    pub tracked: &'a [String],
    /// The extensions of the language's files.
    pub extensions: &'a [&'a str],
    /// The limits that apply to the language, so that a measurer can leave out what is under them.
    pub limits: Limits,
    /// The arguments added to the command of the language's tool (`[size.<language>] args`).
    pub args: Vec<String>,
}

/// What a measurer hands back.
#[derive(Debug, Default)]
pub struct Outcome {
    pub findings: Vec<Finding>,
    /// Lines to show before the result: what was not measured and why, or why the measuring failed.
    pub notes: Vec<String>,
    /// Whether the measuring itself failed (a build that fails, for example). The check stops then.
    pub failed: bool,
}

/// Measures the language `spec`. None for a language that has no measurer here.
pub fn measure(spec: &Size, context: &Context) -> Option<Outcome> {
    match spec.name {
        "rust" => Some(rust::measure(context)),
        "typescript" => Some(typescript::measure(context)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::languages::size::{Presence, SIZES};

    /// Every row of the table has a measurer, and a language that is not in the table has none.
    #[test]
    fn every_row_of_the_table_has_a_measurer() {
        let context = Context {
            root: Path::new("/nonexistent"),
            tracked: &[],
            extensions: &[],
            limits: Limits {
                file_lines: None,
                function_lines: None,
                arguments: None,
            },
            args: Vec::new(),
        };
        for spec in SIZES {
            assert!(measure(spec, &context).is_some(), "{} has no measurer", spec.name);
        }
        let unknown = Size {
            name: "nothing",
            presence: Presence::Markers(&[]),
            extensions: &[],
        };
        assert!(measure(&unknown, &context).is_none());
    }
}
