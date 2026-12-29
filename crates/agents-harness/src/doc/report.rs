//! The shape of what the document checks report (`harness markup` and `harness terms`. The reference check
//! `harness docs` has findings of another shape and keeps its own).
//!
//! The finding, the collected result with its summary line and exit code, and the output of `--json` and the text form
//! are the same for the checks that share this module. The decisions (which line is a finding) are not here, and the
//! callers pass only what differs: the findings, and the text of the guide printed after them.

use super::common;
use crate::delivery;
use crate::msg;
use crate::pyjson::{self, value::Json};

/// One finding of the check (one element of `--json`).
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub from: String,
    pub rule: &'static str,
    pub line: usize,
    pub message: String,
}

impl Problem {
    pub fn json(&self) -> Json {
        Json::object(vec![
            ("from", Json::str(&self.from)),
            ("rule", Json::str(self.rule)),
            ("line", Json::Int(self.line as i64)),
            ("message", Json::str(&self.message)),
        ])
    }
}

/// The rule of a named document that cannot be read.
pub const RULE_UNREADABLE: &str = "unreadable";

/// The finding for a document that was named on the command line and cannot be read.
pub fn unreadable(rel: &str) -> Problem {
    Problem {
        from: rel.to_string(),
        rule: RULE_UNREADABLE,
        line: 0,
        message: msg!("docs.unreadable", "ファイルを読み取れない"),
    }
}

/// The result of a check. Used by doctor (T06) without launching a subprocess.
#[derive(Clone, Debug, Default)]
pub struct Collected {
    /// The number of documents made check targets (including those that could not be read. `N docs` of the summary
    /// line).
    pub docs: usize,
    /// The number of entries of the exemption tables of the check (the exempted files and directories for the markup
    /// check; the exempted words and directories for the terms check).
    pub skipped: usize,
    /// A line to print before the findings (a state that is not a finding, for example no .md file in the commit).
    pub notes: Vec<String>,
    pub problems: Vec<Problem>,
}

impl Collected {
    /// The summary line (line 1 of standard output. The line that doctor puts into `headline`).
    pub fn headline(&self) -> String {
        format!(
            "{} docs, {} problems{}{}{}",
            self.docs,
            self.problems.len(),
            excluded_note(self.skipped),
            delivery::tree::delivered_note(),
            common::unreadable_note()
        )
    }

    /// The exit code (1 if there is a finding).
    pub fn exit_code(&self) -> i32 {
        i32::from(!self.problems.is_empty())
    }
}

/// The note of the summary line for the excluded entries (empty for none). The reference check also puts it into its
/// summary line.
pub fn excluded_note(count: usize) -> String {
    if count > 0 {
        msg!("docs.excluded", "・除外 {count} 件", count = count)
    } else {
        String::new()
    }
}

/// The documents named on the command line (the arguments that do not start with `-`).
pub fn named(args: &[String]) -> Vec<String> {
    args.iter().filter(|arg| !arg.starts_with('-')).cloned().collect()
}

/// Whether the flag is among the arguments.
pub fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|arg| arg == flag)
}

/// Prints the result: `--json` is the array of the findings; the text form is the summary line, the notes, the findings,
/// and (only when there is a finding) the text that `guide` returns after a blank line. Returns the exit code.
pub fn print(collected: &Collected, as_json: bool, guide: impl FnOnce() -> String) -> i32 {
    if as_json {
        let rows = Json::Array(collected.problems.iter().map(Problem::json).collect());
        println!("{}", pyjson::dump::dumps_with(&rows, Some(2), false));
    } else {
        println!("{}", collected.headline());
        for note in &collected.notes {
            println!("  {note}");
        }
        for row in &collected.problems {
            println!("  {}:{}  [{}] {}", row.from, row.line, row.rule, row.message);
        }
        // The guide says how to fix what was found in a document, so it is left out when nothing was read.
        if collected.problems.iter().any(|row| row.rule != RULE_UNREADABLE) {
            println!("\n{}", guide());
        }
    }
    collected.exit_code()
}

/// The decision table (a set of functions). The set that launches the checkers in a temporary repository is held by
/// tests/doc_markup.rs and tests/doc_terms.rs.
#[cfg(test)]
mod tests {
    use super::*;

    fn problem(line: usize) -> Problem {
        Problem {
            from: "a.md".to_string(),
            rule: "r",
            line,
            message: "m".to_string(),
        }
    }

    #[test]
    fn the_exit_code_is_1_only_with_a_finding() {
        let mut collected = Collected::default();
        assert_eq!(collected.exit_code(), 0);
        collected.problems.push(problem(1));
        assert_eq!(collected.exit_code(), 1);
    }

    #[test]
    fn the_excluded_note_is_empty_for_zero() {
        assert_eq!(excluded_note(0), "");
        assert_eq!(excluded_note(3), "・除外 3 件");
    }

    #[test]
    fn the_headline_counts_docs_and_problems_then_the_excluded_note() {
        let collected = Collected {
            docs: 2,
            skipped: 3,
            problems: vec![problem(1)],
            ..Collected::default()
        };
        assert!(
            collected.headline().starts_with("2 docs, 1 problems・除外 3 件"),
            "{}",
            collected.headline()
        );
    }

    #[test]
    fn the_json_of_a_finding_keeps_the_keys_and_their_order() {
        let text = pyjson::dump::dumps_with(&problem(4).json(), None, false);
        assert_eq!(text, r#"{"from": "a.md", "rule": "r", "line": 4, "message": "m"}"#);
    }

    #[test]
    fn named_drops_the_flags() {
        let args: Vec<String> = ["a.md", "--json", "b.md"].iter().map(ToString::to_string).collect();
        assert_eq!(named(&args), vec!["a.md".to_string(), "b.md".to_string()]);
        assert!(has_flag(&args, "--json"));
        assert!(!has_flag(&args, "--staged"));
    }
}
