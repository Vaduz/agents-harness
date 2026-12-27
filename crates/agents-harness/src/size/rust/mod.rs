//! The Rust measurer: the size of a file by counting its lines, and the length and the arguments of a function by
//! `clippy`.
//!
//! - `count`: how a file is counted, and which files are test-only (not counted).
//! - `clippy`: starting `cargo clippy` with the limits, and reading the lints it reports.
//!
//! **A file is measured without any tool**, so the size of a file is judged on a machine without `cargo`; only the length
//! and the arguments of a function need `clippy`, and a machine without it gets one line saying so and a pass. The test
//! code is deliberately left out of every item (clippy is run without `--all-targets`, a file that only holds tests is not
//! counted), unlike the `rust-clippy` stage of the harness's own checks, which includes it. `[size.rust] args` can add
//! `--all-targets` to include the test code in the length and the arguments.

mod clippy;
mod count;

use std::collections::BTreeSet;

use super::finding::Finding;
use super::measure::{Context, Outcome};
use crate::languages::RUST_MARKERS;
use crate::rusttests::TestFiles;

/// The directories that hold a tracked `Cargo.toml`, without the ones inside another (a workspace's members are measured
/// by running in the workspace's own directory). The root is the empty string.
fn manifest_dirs(tracked: &[String]) -> Vec<String> {
    let all: BTreeSet<&str> = tracked
        .iter()
        .filter_map(|rel| match rel.rsplit_once('/') {
            Some((dir, name)) if RUST_MARKERS.contains(&name) => Some(dir),
            None if RUST_MARKERS.contains(&rel.as_str()) => Some(""),
            _ => None,
        })
        .collect();
    all.iter()
        .filter(|dir| {
            !all.iter()
                .any(|outer| outer.len() < dir.len() && (outer.is_empty() || dir.starts_with(&format!("{outer}/"))))
        })
        .map(ToString::to_string)
        .collect()
}

/// The counted Rust files (path, lines): the tracked files with the extension, without the files that hold only tests
/// (→ `crate::rusttests`). A file that is not UTF-8 text is skipped.
fn counted_files(context: &Context) -> Vec<(String, usize)> {
    let tests = TestFiles::new(context.root);
    context
        .tracked
        .iter()
        .filter(|rel| context.extensions.iter().any(|extension| rel.ends_with(extension)))
        .filter(|rel| !tests.holds_only_tests(rel))
        .filter_map(|rel| {
            Some((
                rel.clone(),
                count::counted(&std::fs::read_to_string(context.root.join(rel)).ok()?),
            ))
        })
        .collect()
}

pub(super) fn measure(context: &Context) -> Outcome {
    let files = counted_files(context);
    let mut outcome = Outcome {
        findings: files.iter().map(|(rel, lines)| Finding::file(rel, *lines)).collect(),
        ..Outcome::default()
    };
    if context.limits.function_lines.is_none() && context.limits.arguments.is_none() {
        return outcome;
    }
    let counted: BTreeSet<&str> = files.iter().map(|(rel, _)| rel.as_str()).collect();
    match clippy::measure(context, &manifest_dirs(context.tracked), &counted) {
        Ok(found) => outcome.findings.extend(found),
        Err(clippy::Trouble::Missing(note)) => outcome.notes.push(note),
        Err(clippy::Trouble::Failed(lines)) => {
            outcome.notes.extend(lines);
            outcome.failed = true;
        }
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(items: &[&str]) -> Vec<String> {
        items.iter().map(ToString::to_string).collect()
    }

    /// Passing example: a workspace's members are measured from the workspace's directory, so only the outermost
    /// manifests are run. Failing example: two separate packages are two runs.
    #[test]
    fn runs_from_the_outermost_manifests_only() {
        assert_eq!(
            manifest_dirs(&names(&["Cargo.toml", "crates/a/Cargo.toml", "src/x.rs"])),
            [""]
        );
        assert_eq!(
            manifest_dirs(&names(&[
                "one/Cargo.toml",
                "one/sub/Cargo.toml",
                "two/Cargo.toml",
                "onex/Cargo.toml"
            ])),
            ["one", "onex", "two"]
        );
        assert!(manifest_dirs(&names(&["package.json"])).is_empty());
    }

    /// A Rust file that holds only tests is not counted whatever its name, and the same file declared with a plain
    /// `mod name;` is, the same answer as the coverage and the references-to-documents checks give.
    #[test]
    fn files_that_hold_only_tests_are_not_counted_by_how_they_are_declared() {
        let dir = crate::tempdir::TempDir::new("agents-harness-size-").expect("temporary directory");
        let (test_only, code) = crate::test_support::write_declared_tests_tree(&dir.path);
        let tracked: Vec<String> = test_only.iter().chain(&code).map(ToString::to_string).collect();
        let context = Context {
            root: &dir.path,
            tracked: &tracked,
            extensions: &[".rs"],
            limits: crate::languages::size::Limits {
                file_lines: None,
                function_lines: None,
                arguments: None,
            },
            args: Vec::new(),
        };
        let mut counted: Vec<String> = counted_files(&context).into_iter().map(|(rel, _)| rel).collect();
        counted.sort_unstable();
        let mut want: Vec<String> = code.iter().map(ToString::to_string).collect();
        want.sort_unstable();
        assert_eq!(counted, want);
    }
}
