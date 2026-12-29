//! Which lines count (→ src/agents_harness/docs/code-checks.md#カバレッジに数える行): the lines of test code are left out,
//! because a test line that the tests run would hide the lines of the program that they do not.

use std::collections::BTreeMap;
use std::path::Path;

use regex::Regex;

use super::lcov::Lines;
use crate::rusttests::TestFiles;

/// The line ranges (1-based, both ends included) of test code in one source file, and the lines of the attributes
/// whose item end was not found.
#[derive(Debug, Default, PartialEq, Eq)]
struct TestRanges {
    pub ranges: Vec<(u32, u32)>,
    pub unclosed: Vec<u32>,
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// The ranges of the items under `#[cfg(test)]` in Rust source. This is an approximation that relies on the shape
/// rustfmt makes: an item that does not end with `;` ends at the first following line that starts with `}` at the
/// indentation of the item's first line. When no such line is found the item is not left out, and its attribute line is
/// returned in `unclosed` so that the caller says so.
fn rust_test_ranges(source: &str) -> TestRanges {
    let lines: Vec<&str> = source.lines().collect();
    let mut found = TestRanges::default();
    let mut at = 0;
    while at < lines.len() {
        if lines[at].trim() != "#[cfg(test)]" {
            at += 1;
            continue;
        }
        let mut first = at + 1;
        while first < lines.len() && lines[first].trim_start().starts_with("#[") {
            first += 1;
        }
        let Some(head) = lines.get(first) else { break };
        let end_of_head = head.trim_end();
        if end_of_head.ends_with(';') || (end_of_head.contains('{') && end_of_head.ends_with('}')) {
            found.ranges.push((at as u32 + 1, first as u32 + 1));
            at = first + 1;
            continue;
        }
        let depth = indent(head);
        let close =
            (first + 1..lines.len()).find(|&k| indent(lines[k]) == depth && lines[k].trim_start().starts_with('}'));
        if let Some(close) = close {
            found.ranges.push((at as u32 + 1, close as u32 + 1));
            at = close + 1;
        } else {
            found.unclosed.push(at as u32 + 1);
            at = first + 1;
        }
    }
    found
}

/// The paths left out of the measurement by `[coverage] exclude`. The files that hold only tests are left out as well
/// (→ `crate::rusttests`), but `counted` asks for them, since which files they are depends on the repository.
pub struct Scope {
    patterns: Vec<Regex>,
}

impl Scope {
    /// An invalid regular expression is an error that names it (it is not silently ignored).
    pub fn new(patterns: &[String]) -> Result<Scope, String> {
        let mut compiled = Vec::new();
        for pattern in patterns {
            compiled.push(Regex::new(pattern).map_err(|err| format!("{pattern}: {err}"))?);
        }
        Ok(Scope { patterns: compiled })
    }

    pub fn excludes(&self, rel: &str) -> bool {
        self.patterns.iter().any(|pattern| pattern.is_match(rel))
    }
}

/// The lines of the report that count: the files that do not hold only tests and are outside the scope, with the lines
/// of test code removed. Also returns where a test code range could not be closed, as (file, line).
pub fn counted(
    report: &BTreeMap<String, Lines>,
    root: &Path,
    language: &str,
    scope: &Scope,
) -> (BTreeMap<String, Lines>, Vec<(String, u32)>) {
    let mut kept = BTreeMap::new();
    let mut unclosed = Vec::new();
    let tests = TestFiles::new(root);
    for (rel, lines) in report {
        if tests.holds_only_tests(rel) || scope.excludes(rel) {
            continue;
        }
        let mut lines = lines.clone();
        if language == "rust"
            && let Ok(source) = std::fs::read_to_string(root.join(rel))
        {
            let found = rust_test_ranges(&source);
            lines.retain(|number, _| !found.ranges.iter().any(|(from, to)| (from..=to).contains(&number)));
            unclosed.extend(found.unclosed.into_iter().map(|line| (rel.clone(), line)));
        }
        kept.insert(rel.clone(), lines);
    }
    (kept, unclosed)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCE: &str = "fn a() {}\n\n#[cfg(test)]\nmod tests {\n    use super::*;\n\n    #[test]\n    fn t() {\n        a();\n    }\n}\n\nfn b() {}\n";

    #[test]
    fn a_test_module_is_a_range_and_the_code_around_it_is_not() {
        let found = rust_test_ranges(SOURCE);
        assert_eq!(found.ranges, [(3, 11)]);
        assert!(found.unclosed.is_empty());
    }

    #[test]
    fn a_single_line_item_a_nested_item_and_stacked_attributes_are_ranges() {
        let source = "#[cfg(test)]\nuse x::y;\nimpl A {\n    #[cfg(test)]\n    #[allow(dead_code)]\n    fn f(\n        a: u8,\n    ) {\n        a;\n    }\n    fn g() {}\n}\n#[cfg(test)]\nmod empty {}\n";
        let found = rust_test_ranges(source);
        assert_eq!(found.ranges, [(1, 2), (4, 10), (13, 14)]);
    }

    #[test]
    fn an_item_whose_end_is_not_found_is_not_left_out_and_is_reported() {
        let found = rust_test_ranges("#[cfg(test)]\nmod tests {\n    fn t() {}\n  }\n");
        assert!(found.ranges.is_empty());
        assert_eq!(found.unclosed, [1]);
        assert_eq!(rust_test_ranges("fn a() {}\n"), TestRanges::default());
    }

    /// A Rust file that holds only tests is left out whatever its name, and the same file declared with a plain
    /// `mod name;` is measured, the same answer as the size and the references-to-documents checks give.
    #[test]
    fn files_that_hold_only_tests_are_left_out_by_how_they_are_declared() {
        let dir = crate::tempdir::TempDir::new("agents-harness-scope-").expect("temporary directory");
        let (test_only, code) = crate::test_support::write_declared_tests_tree(&dir.path);
        let report: BTreeMap<String, Lines> = test_only
            .iter()
            .chain(&code)
            .map(|rel| (rel.to_string(), Lines::from([(1, 1)])))
            .collect();
        let (kept, _) = counted(&report, &dir.path, "rust", &Scope::new(&[]).unwrap());
        assert_eq!(kept.keys().map(String::as_str).collect::<Vec<_>>(), {
            let mut want = code.clone();
            want.sort_unstable();
            want
        });
    }

    #[test]
    fn the_exclude_patterns_are_regular_expressions_and_a_bad_one_is_an_error() {
        let scope = Scope::new(&["^gen/".to_string(), r"\.pb\.rs$".to_string()]).unwrap();
        assert!(scope.excludes("gen/a.rs"));
        assert!(scope.excludes("src/x.pb.rs"));
        assert!(!scope.excludes("src/a.rs"));
        assert!(Scope::new(&["(".to_string()]).is_err());
    }

    #[test]
    fn counted_drops_excluded_files_and_test_lines() {
        let dir = crate::tempdir::TempDir::new("agents-harness-scope-").expect("temporary directory");
        std::fs::create_dir_all(dir.path.join("src")).unwrap();
        std::fs::write(dir.path.join("src/a.rs"), SOURCE).unwrap();
        std::fs::write(dir.path.join("src/lib.rs"), "#[cfg(test)]\nmod tests;\n").unwrap();
        let report = BTreeMap::from([
            ("src/a.rs".to_string(), Lines::from([(1, 1), (5, 1), (9, 1), (13, 0)])),
            ("src/tests.rs".to_string(), Lines::from([(1, 1)])),
            ("gen/x.rs".to_string(), Lines::from([(1, 0)])),
        ]);
        let scope = Scope::new(&["^gen/".to_string()]).unwrap();
        let (kept, unclosed) = counted(&report, &dir.path, "rust", &scope);
        assert_eq!(kept.keys().collect::<Vec<_>>(), ["src/a.rs"]);
        assert_eq!(kept["src/a.rs"], Lines::from([(1, 1), (13, 0)]));
        assert!(unclosed.is_empty());
        let (other, _) = counted(&report, &dir.path, "other", &scope);
        assert_eq!(other["src/a.rs"].len(), 4, "only Rust has test code ranges");
    }
}
