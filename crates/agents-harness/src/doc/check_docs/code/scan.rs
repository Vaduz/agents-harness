//! Scanning the files for references to documents: which files are looked at, the order of the findings, and the tally.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use regex::Regex;

use super::comments::{comment_starts, extract_comment_paths};
use super::foreign_adr::{check_adr_mentions, known_adr_numbers};
use super::refs::{DocRef, RefVerdict, check_doc_ref, entry_points, extract_code_doc_refs};
use super::rust::without_unit_tests;
use super::unknown_docs::check_unknown_docs;
use crate::config;
use crate::config::value::Value;
use crate::delivery;
use crate::delivery::template_ledger;
use crate::doc::check_docs::paths::{judge_paths, path_extension_re};
use crate::doc::check_docs::{Caches, Problem};
use crate::doc::common;
use crate::rusttests::TestFiles;

/// The names of the sources that are not scanned and are not Rust (tests and decision tables write fictitious document
/// names). Whether a Rust source holds only tests is not read from its name: `crate::rusttests` reads it from the file
/// that declares it. Rust unit tests and other test-only items are in the same file, so `without_unit_tests` removes them
/// from the body.
static TEST_NAME_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(^|/)(test_[^/]*|[^/]*_test)\.[^/]+$|\.(test|spec)\.[^/]+$|-cases\.py$").unwrap());

/// Whether a source is left out as a test: a Rust one by `tests` (what declares it), the others by their names.
fn is_test_source(rel: &str, tests: &TestFiles) -> bool {
    if rel.ends_with(".rs") {
        tests.holds_only_tests(rel)
    } else {
        TEST_NAME_RE.is_match(rel)
    }
}

/// The failures found so far and the number of references left out.
#[derive(Default)]
struct Tally {
    problems: Vec<Problem>,
    skipped: usize,
}

impl Tally {
    /// Adds the verdict to the failures and the count of references left out.
    fn record(&mut self, verdict: RefVerdict) {
        match verdict {
            RefVerdict::Fine => {}
            RefVerdict::Skipped => self.skipped += 1,
            RefVerdict::Failed(row) => self.problems.push(row),
        }
    }
}

/// Whether a path is `tmp` or under it (scratch files are not looked at).
fn under_tmp(rel: &str) -> bool {
    rel == "tmp" || rel.starts_with("tmp/")
}

/// Which finding of a file comes first in the output: the tokens that look like `.md` that do not exist, or the ADR
/// numbers that are not this repository's. The findings are shown in the order they are found, so the order is fixed per
/// kind of file.
#[derive(Clone, Copy)]
enum Order {
    UnknownDocsFirst,
    AdrMentionsFirst,
}

/// One pass over the files of one kind (code, or config files): how the findings are ordered and which references need a
/// heading (what the kind fixes), and the caches and the tally it adds to as it goes.
struct Pass<'a> {
    order: Order,
    anchor_required: Option<&'a [String]>,
    caches: &'a mut Caches,
    tally: Tally,
}

/// What looking at one file left besides the failures.
struct Scanned {
    /// The column where a comment starts, per line.
    starts: BTreeMap<usize, usize>,
    /// The references to documents that the file has.
    refs: Vec<DocRef>,
}

/// What the scan of the references in code and in config files shares: the tracked files, the documents, and the ADR
/// numbers. It is made once, so that git is asked for the tracked files only once.
pub struct RefScan<'a> {
    values: &'a [(String, Value)],
    docs: &'a [String],
    gone: &'a [&'a str],
    tracked: Vec<String>,
    adr_numbers: BTreeSet<String>,
    require_adr_qualifier: bool,
}

impl<'a> RefScan<'a> {
    pub fn new(values: &'a [(String, Value)], docs: &'a [String], gone: &'a [&'a str]) -> Self {
        RefScan {
            values,
            docs,
            gone,
            tracked: common::tracked(&[]),
            adr_numbers: known_adr_numbers(docs),
            require_adr_qualifier: config::typed::truthy(values, "REQUIRE_ADR_QUALIFIER"),
        }
    }

    /// The tracked files that were not delivered, are not under tmp, and are not left out by `[docs.exempt]` and
    /// `[docs.exempt_dirs]`.
    fn candidates(&self) -> Vec<String> {
        let keep = common::not_exempted(self.values);
        delivery::tree::not_delivered(self.tracked.clone())
            .into_iter()
            .filter(|rel| !under_tmp(rel) && keep(rel))
            .collect()
    }

    /// The sources scanned by ③ (tracked ones only. Delivered files, tests and tmp are not looked at).
    fn code_files(&self) -> Vec<String> {
        let extensions: Vec<String> = config::typed::texts(self.values, "CODE_EXTENSIONS")
            .iter()
            .map(|extension| format!(".{extension}"))
            .collect();
        let tests = TestFiles::new(common::root());
        self.candidates()
            .into_iter()
            .filter(|rel| extensions.iter().any(|extension| rel.ends_with(extension.as_str())))
            .filter(|rel| !is_test_source(rel, &tests))
            .filter(|rel| common::root().join(rel).is_file())
            .collect()
    }

    /// The config files scanned by the references inside config files (decision tables and the record of applying the
    /// template are not looked at).
    fn toml_files(&self) -> Vec<String> {
        self.candidates()
            .into_iter()
            .filter(|rel| {
                rel.ends_with(".toml") && !rel.ends_with("-cases.toml") && rel != template_ledger::record::RECORD
            })
            .collect()
    }

    /// The sources that the check of names looks at: the code and the config files scanned by the references.
    pub(in crate::doc::check_docs) fn named_sources(&self) -> Vec<String> {
        let mut sources = self.code_files();
        sources.extend(self.toml_files());
        sources
    }

    /// The tracked files as a set.
    pub(in crate::doc::check_docs) fn tracked_set(&self) -> BTreeSet<String> {
        self.tracked.iter().cloned().collect()
    }

    /// Looks at the references of one file: the tokens that look like `.md` that do not exist, the ADR numbers that
    /// are not this repository's (when `[docs] require_adr_qualifier` is on), and the document and heading of each
    /// reference. Adds the failures to the tally of `pass`.
    fn scan_file(&self, pass: &mut Pass, rel: &str, body: &str) -> Scanned {
        let Pass {
            order,
            anchor_required,
            caches,
            tally,
        } = pass;
        let starts = comment_starts(rel, body);
        let adr_mentions = if self.require_adr_qualifier {
            check_adr_mentions(rel, body, &self.adr_numbers, &starts)
        } else {
            Vec::new()
        };
        let (unknown_docs, unknown_skipped) = check_unknown_docs(rel, body, self.values, self.gone, &self.tracked);
        tally.skipped += unknown_skipped;
        match *order {
            Order::UnknownDocsFirst => {
                tally.problems.extend(unknown_docs);
                tally.problems.extend(adr_mentions);
            }
            Order::AdrMentionsFirst => {
                tally.problems.extend(adr_mentions);
                tally.problems.extend(unknown_docs);
            }
        }
        let refs = extract_code_doc_refs(body, self.docs, &starts);
        for reference in &refs {
            tally.record(check_doc_ref(rel, reference, *anchor_required, self.gone, caches));
        }
        Scanned { starts, refs }
    }
}

/// The tally of code (the number looked at, of which the number of comments, the number of paths inside comments).
#[derive(Default)]
pub struct CodeCounts {
    pub seen: usize,
    pub in_comment: usize,
    pub comment_paths: usize,
}

/// What `check_code_refs` came to: the failures, the tally, and the number out of scope.
pub(crate) struct CodeCheck {
    pub problems: Vec<Problem>,
    pub counts: CodeCounts,
    pub skipped: usize,
}

/// Whether references from code to documents exist.
pub fn check_code_refs(scan: &RefScan, caches: &mut Caches) -> CodeCheck {
    let values = scan.values;
    let entries = entry_points(values);
    let anchor_required = config::typed::truthy(values, "REQUIRE_ANCHOR").then_some(entries.as_slice());
    let extension_re = path_extension_re(&config::typed::texts(values, "PATH_EXTENSIONS"));
    let mut pass = Pass {
        order: Order::UnknownDocsFirst,
        anchor_required,
        caches,
        tally: Tally::default(),
    };
    let mut comment_paths: Vec<(String, usize, String)> = Vec::new();
    let mut counts = CodeCounts::default();
    for rel in scan.code_files() {
        let Some(whole) = common::read_text(&common::root().join(&rel)) else {
            continue;
        };
        let body = &*without_unit_tests(&rel, &whole);
        let scanned = scan.scan_file(&mut pass, &rel, body);
        for (line, token) in extract_comment_paths(body, &extension_re, &scanned.starts) {
            comment_paths.push((rel.clone(), line, token));
        }
        counts.seen += scanned.refs.len();
        counts.in_comment += scanned.refs.iter().filter(|reference| reference.in_comment).count();
    }
    let tracked_set: BTreeSet<String> = scan.tracked.iter().cloned().collect();
    let (path_problems, path_skipped) = judge_paths(&comment_paths, values, scan.gone, &tracked_set);
    pass.tally.problems.extend(path_problems);
    pass.tally.skipped += path_skipped;
    counts.comment_paths = comment_paths.len();
    CodeCheck {
        problems: pass.tally.problems,
        counts,
        skipped: pass.tally.skipped,
    }
}

/// References inside config files (`.toml`) (ADR numbers, tokens that look like `.md`, and `<document>#<heading>`).
/// Anchors are not required.
///
/// Decision tables (`*-cases.toml`, such as `.config/agent-harness-cases.toml`) are not looked at. The commands in the
/// tables write fictitious paths, which is the same reason as `TEST_NAME_RE` removing `*-cases.py` (→
/// docs/decisions/docs-checks.md#文書の検査は判定表の--casestoml-の中のパスを見ない). The record of applying the
/// template (`template_ledger::record::RECORD`) is not looked at either. Its keys are the paths of the seeds that were applied,
/// and the paths of seeds that a derived repository deleted are kept so that they are not placed again (they are not
/// references but a record of what was applied in the past →
/// docs/decisions/template.md#テンプレートは単位ごとに記録を見て当て断った単位は置き直さない).
pub fn check_toml_refs(scan: &RefScan, caches: &mut Caches) -> (Vec<Problem>, usize) {
    let mut pass = Pass {
        order: Order::AdrMentionsFirst,
        anchor_required: None,
        caches,
        tally: Tally::default(),
    };
    for rel in scan.toml_files() {
        let Some(body) = common::read_text(&common::root().join(&rel)) else {
            continue;
        };
        scan.scan_file(&mut pass, &rel, &body);
    }
    (pass.tally.problems, pass.tally.skipped)
}

/// The decision table (a set of functions). The set that launches the checker in a temporary clone is held by
/// tests/doc_docs.rs.
#[cfg(test)]
mod tests {
    use super::*;

    /// A Rust source is left out when it holds only tests, by how it is declared, the same answer as the size and the
    /// coverage checks give; the sources that are not Rust are left out by their names.
    #[test]
    fn rust_sources_are_left_out_by_how_they_are_declared_and_the_others_by_name() {
        let dir = crate::tempdir::TempDir::new("agents-harness-scan-").expect("temporary directory");
        let (test_only, code) = crate::test_support::write_declared_tests_tree(&dir.path);
        let tests = TestFiles::new(&dir.path);
        for rel in test_only {
            assert!(is_test_source(rel, &tests), "{rel}");
        }
        for rel in code {
            assert!(!is_test_source(rel, &tests), "{rel}");
        }
        for rel in [
            "tests/doc/a-cases.py",
            "src/a.test.ts",
            "src/test_a.py",
            "src/a_test.py",
        ] {
            assert!(is_test_source(rel, &tests), "{rel}");
        }
        for rel in ["src/a.py", "src/a.ts", "src/tests_like.py"] {
            assert!(!is_test_source(rel, &tests), "{rel}");
        }
    }
}
