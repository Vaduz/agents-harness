//! Developer subcommands (the `dev` kind in the cli table; run only in the harness repository).
//! release_assets builds the Release assets. template_ledger builds and verifies the
//! ledger that bundles the template's seeds. seed_links is one of those checks: it verifies that the links in the seeds
//! reach the delivered files and the seed headings. translations writes and verifies the correspondence table between
//! the translations of the delivered documents and the sections of the originals. `cli::run` refuses a development subcommand
//! outside the harness repository and answers `-h` before it calls one, so no entry point here does either. The entry points
//! that only read their arguments and then work on the clone get both through `harness_entry`.
//! The parts that two entry points share are in their own files, so that no entry point reads another's body: `closed_clone` and
//! `doctor_json` (check-derived and harness-only), `release_rows` (release_check and release_assets), `help_output` (help_comments,
//! commands_doc and command_forms), `line_review` (issue_refs and comment_language), `first_difference` (commands_doc,
//! help_comments and doctor_doc).

use std::path::Path;

use crate::{config, languages};

pub mod check_derived;
mod closed_clone;
pub mod command_forms;
pub mod commands_doc;
pub mod comment_language;
pub mod doctor_cases;
pub mod doctor_doc;
mod doctor_json;
mod first_difference;
pub mod harness_only;
pub mod help_comments;
mod help_output;
pub mod issue_refs;
mod line_review;
pub mod private_names;
pub mod release_assets;
pub mod release_check;
mod release_rows;
pub mod seed_links;
pub mod template_ledger;
pub mod translations;

/// The first half shared by entry points: what `parse` read and the root of the clone. Arguments that `parse` cannot read
/// print `usage`, and `Err` carries the exit code 2 that the entry point returns as it is.
pub(super) fn harness_entry<T>(
    args: &[String],
    parse: impl FnOnce(&[String]) -> Option<T>,
    usage: &str,
) -> Result<(T, &'static Path), i32> {
    let Some(parsed) = parse(args) else {
        eprintln!("{usage}");
        return Err(2);
    };
    Ok((parsed, config::repo_root::root()))
}

/// Every tracked path that matches `pathspecs` (all of them when empty), including the names that are not UTF-8, in order.
/// None if git cannot list them.
fn all_tracked(root: &Path, pathspecs: &[&str]) -> Option<Vec<String>> {
    let (mut names, unreadable) = languages::split_tracked(root, pathspecs, 120)?;
    names.extend(unreadable);
    names.sort_unstable();
    Some(names)
}

/// The arguments of the entry points that take only `--write` (commands_doc, help_comments, doctor_doc). `Some(write)` for
/// the arguments it can read: none is `Some(false)` (check only), `--write` alone is `Some(true)`; anything else is `None`.
pub(super) fn parse_write(args: &[String]) -> Option<bool> {
    match args {
        [] => Some(false),
        [flag] if flag == "--write" => Some(true),
        _ => None,
    }
}

/// The decision table (a set of functions).
#[cfg(test)]
mod tests {
    use super::*;

    /// The arguments: none and `--write` are read; anything else is not.
    #[test]
    fn parses_only_the_known_arguments() {
        assert_eq!(parse_write(&[]), Some(false));
        assert_eq!(parse_write(&["--write".to_string()]), Some(true));
        assert_eq!(parse_write(&["--check".to_string()]), None);
        assert_eq!(parse_write(&["--write".to_string(), "x".to_string()]), None);
    }
}
