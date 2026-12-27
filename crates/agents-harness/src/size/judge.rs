//! The judgment: from what the measurers found, the limits and the exemption table, what is over, what is exempt, and
//! which rows of the table are no longer needed.

use std::collections::BTreeSet;

use super::finding::{Finding, Kind};
use crate::languages::size::Limits;

/// What one language measured, with the limits that apply to it.
pub struct Measured {
    pub limits: Limits,
    pub findings: Vec<Finding>,
}

/// A finding over its limit.
#[derive(Debug, PartialEq, Eq)]
pub struct Over {
    pub finding: Finding,
    pub limit: usize,
}

/// Why a row of the exemption table is not needed.
#[derive(Debug, PartialEq, Eq)]
pub enum Stale {
    /// The row has no reason.
    NoReason,
    /// The file is not tracked.
    Missing,
    /// The file is tracked but no measurer counts it (a file that only holds tests, or a language that is not measured).
    NotCounted,
    /// The file is not over the limit.
    Under { lines: usize, limit: usize },
    /// The limit of the file's size is off for the language of the file.
    NotJudged,
}

/// What one run found.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Verdict {
    /// Files over the limit that the table does not exempt.
    pub files: Vec<Over>,
    /// Files over the limit that the table exempts, with the reason of the row.
    pub exempt: Vec<(Over, String)>,
    /// Functions over the limit of their length.
    pub functions: Vec<Over>,
    /// Functions over the limit of the number of their arguments.
    pub arguments: Vec<Over>,
    /// Rows of the table that are not needed (path, why).
    pub stale: Vec<(String, Stale)>,
}

impl Verdict {
    /// Whether anything makes the check stop.
    pub fn stops(&self) -> bool {
        !(self.files.is_empty() && self.functions.is_empty() && self.arguments.is_empty() && self.stale.is_empty())
    }
}

fn limit_of(limits: &Limits, kind: Kind) -> Option<usize> {
    match kind {
        Kind::FileLines => limits.file_lines,
        Kind::FunctionLines => limits.function_lines,
        Kind::Arguments => limits.arguments,
    }
}

/// Largest first, so that the worst is read first; the same size in the order of path and line.
fn largest_first(found: &mut [Over]) {
    found.sort_by(|a, b| {
        b.finding
            .value
            .cmp(&a.finding.value)
            .then_with(|| a.finding.path.cmp(&b.finding.path))
            .then_with(|| a.finding.line.cmp(&b.finding.line))
    });
}

/// Why `row` is not needed, or None when it is. `tracked` holds the tracked paths.
fn stale_reason(path: &str, reason: &str, measured: &[Measured], tracked: &BTreeSet<&str>) -> Option<Stale> {
    if reason.trim().is_empty() {
        return Some(Stale::NoReason);
    }
    if !tracked.contains(path) {
        return Some(Stale::Missing);
    }
    let counted = measured.iter().find_map(|one| {
        one.findings
            .iter()
            .find(|found| found.kind == Kind::FileLines && found.path == path)
            .map(|found| (one, found.value))
    });
    let Some((one, lines)) = counted else {
        return Some(Stale::NotCounted);
    };
    match one.limits.file_lines {
        None => Some(Stale::NotJudged),
        Some(limit) if lines <= limit => Some(Stale::Under { lines, limit }),
        Some(_) => None,
    }
}

/// Judges what the measurers found. `exempt` is the rows of the table (path, reason) and `tracked` the tracked paths.
pub fn judge(measured: &[Measured], exempt: &[(String, String)], tracked: &[String]) -> Verdict {
    let mut verdict = Verdict::default();
    let mut seen = BTreeSet::new();
    for one in measured {
        for found in &one.findings {
            let Some(limit) = limit_of(&one.limits, found.kind) else {
                continue;
            };
            if found.value <= limit || !seen.insert((found.path.clone(), found.kind, found.line)) {
                continue;
            }
            let over = Over {
                finding: found.clone(),
                limit,
            };
            match found.kind {
                Kind::FileLines => match exempt.iter().find(|(path, _)| *path == found.path) {
                    Some((_, reason)) if !reason.trim().is_empty() => verdict.exempt.push((over, reason.clone())),
                    _ => verdict.files.push(over),
                },
                Kind::FunctionLines => verdict.functions.push(over),
                Kind::Arguments => verdict.arguments.push(over),
            }
        }
    }
    let tracked: BTreeSet<&str> = tracked.iter().map(String::as_str).collect();
    for (path, reason) in exempt {
        if let Some(why) = stale_reason(path, reason, measured, &tracked) {
            verdict.stale.push((path.clone(), why));
        }
    }
    largest_first(&mut verdict.files);
    largest_first(&mut verdict.functions);
    largest_first(&mut verdict.arguments);
    verdict.exempt.sort_by(|a, b| {
        b.0.finding
            .value
            .cmp(&a.0.finding.value)
            .then_with(|| a.0.finding.path.cmp(&b.0.finding.path))
    });
    verdict
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMITS: Limits = Limits {
        file_lines: Some(300),
        function_lines: Some(100),
        arguments: Some(7),
    };

    fn rust(findings: Vec<Finding>) -> Vec<Measured> {
        vec![Measured {
            limits: LIMITS,
            findings,
        }]
    }

    fn function(path: &str, kind: Kind, line: usize, value: usize) -> Finding {
        Finding {
            path: path.to_string(),
            kind,
            name: "f".to_string(),
            line,
            value,
        }
    }

    fn tracked(paths: &[&str]) -> Vec<String> {
        paths.iter().map(ToString::to_string).collect()
    }

    fn row(path: &str, reason: &str) -> (String, String) {
        (path.to_string(), reason.to_string())
    }

    fn paths(found: &[Over]) -> Vec<&str> {
        found.iter().map(|over| over.finding.path.as_str()).collect()
    }

    /// Failing example, for each of the three items: a value over the limit stops, with the limit it was judged by.
    /// Passing example: a value at the limit does not.
    #[test]
    fn stops_each_item_over_its_limit_only() {
        let measured = rust(vec![
            Finding::file("a.rs", 301),
            Finding::file("b.rs", 300),
            function("a.rs", Kind::FunctionLines, 5, 101),
            function("a.rs", Kind::FunctionLines, 50, 100),
            function("a.rs", Kind::Arguments, 5, 8),
            function("a.rs", Kind::Arguments, 50, 7),
        ]);
        let verdict = judge(&measured, &[], &tracked(&["a.rs", "b.rs"]));
        assert_eq!(paths(&verdict.files), ["a.rs"]);
        assert_eq!(verdict.files[0].limit, 300);
        assert_eq!(verdict.functions.len(), 1);
        assert_eq!(
            (verdict.functions[0].finding.line, verdict.functions[0].limit),
            (5, 100)
        );
        assert_eq!(verdict.arguments.len(), 1);
        assert_eq!((verdict.arguments[0].finding.value, verdict.arguments[0].limit), (8, 7));
        assert!(verdict.stops());
        let clean = judge(&rust(vec![Finding::file("b.rs", 300)]), &[], &tracked(&["b.rs"]));
        assert_eq!(clean, Verdict::default());
        assert!(!clean.stops());
    }

    /// Passing example: a file in the table passes, and its reason is kept for the listing. Failing example: the same file
    /// with no row stops, and so does a row with a blank reason.
    #[test]
    fn passes_a_file_in_the_table_and_stops_a_row_without_a_reason() {
        let measured = rust(vec![Finding::file("t.rs", 350)]);
        let files = tracked(&["t.rs"]);
        let stopped = judge(&measured, &[], &files);
        assert_eq!(paths(&stopped.files), ["t.rs"]);
        let passed = judge(&measured, &[row("t.rs", "one space")], &files);
        assert!(passed.files.is_empty() && passed.stale.is_empty());
        assert_eq!(passed.exempt.len(), 1);
        assert_eq!(passed.exempt[0].1, "one space");
        assert!(!passed.stops());
        let blank = judge(&measured, &[row("t.rs", "  ")], &files);
        assert_eq!(paths(&blank.files), ["t.rs"]);
        assert_eq!(blank.stale, [("t.rs".to_string(), Stale::NoReason)]);
    }

    /// Failing example: a row whose file is under the limit, missing, not counted (a file that only holds tests) or not
    /// judged stops. Passing example: a row whose file is still over the limit does not.
    #[test]
    fn stops_a_row_that_is_not_needed() {
        let table = [row("t.rs", "one space")];
        let why = |measured: Vec<Measured>, files: &[&str]| judge(&measured, &table, &tracked(files)).stale;
        assert_eq!(
            why(rust(vec![Finding::file("t.rs", 300)]), &["t.rs"]),
            [("t.rs".to_string(), Stale::Under { lines: 300, limit: 300 })]
        );
        assert_eq!(
            why(rust(vec![Finding::file("o.rs", 3)]), &["o.rs"]),
            [("t.rs".to_string(), Stale::Missing)]
        );
        assert_eq!(
            why(rust(vec![Finding::file("o.rs", 3)]), &["o.rs", "t.rs"]),
            [("t.rs".to_string(), Stale::NotCounted)]
        );
        let off = vec![Measured {
            limits: Limits {
                file_lines: None,
                ..LIMITS
            },
            findings: vec![Finding::file("t.rs", 900)],
        }];
        assert_eq!(why(off, &["t.rs"]), [("t.rs".to_string(), Stale::NotJudged)]);
        assert!(why(rust(vec![Finding::file("t.rs", 301)]), &["t.rs"]).is_empty());
    }

    /// Passing example: a language that does not judge an item (`None`) reports nothing for it. Failing example: the
    /// same value for a language that judges it stops; the limit of each language applies to its own findings.
    #[test]
    fn applies_the_limit_of_each_language_to_its_own_findings() {
        let strict = Limits {
            file_lines: Some(100),
            function_lines: None,
            arguments: Some(3),
        };
        let measured = vec![
            Measured {
                limits: strict,
                findings: vec![
                    Finding::file("a.x", 150),
                    function("a.x", Kind::FunctionLines, 1, 500),
                    function("a.x", Kind::Arguments, 1, 4),
                ],
            },
            Measured {
                limits: LIMITS,
                findings: vec![Finding::file("b.y", 150), function("b.y", Kind::Arguments, 1, 4)],
            },
        ];
        let verdict = judge(&measured, &[], &tracked(&["a.x", "b.y"]));
        assert_eq!(paths(&verdict.files), ["a.x"]);
        assert!(verdict.functions.is_empty());
        assert_eq!(paths(&verdict.arguments), ["a.x"]);
    }

    /// The output is largest first, with the same size in path order, and a finding that comes twice is counted once.
    #[test]
    fn orders_the_largest_first_and_counts_a_finding_once() {
        let measured = rust(vec![
            Finding::file("b.rs", 305),
            Finding::file("a.rs", 305),
            Finding::file("c.rs", 309),
            function("c.rs", Kind::FunctionLines, 4, 120),
            function("c.rs", Kind::FunctionLines, 4, 120),
        ]);
        let verdict = judge(&measured, &[], &tracked(&["a.rs", "b.rs", "c.rs"]));
        assert_eq!(paths(&verdict.files), ["c.rs", "a.rs", "b.rs"]);
        assert_eq!(verdict.functions.len(), 1);
    }
}
