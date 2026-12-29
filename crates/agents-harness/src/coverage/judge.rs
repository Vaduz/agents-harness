//! The decision: of the changed lines that can be counted, how many the tests ran (→
//! src/agents_harness/docs/code-checks.md#テストのカバレッジ).

use std::collections::{BTreeMap, BTreeSet};

use super::lcov::Lines;

#[derive(Debug, PartialEq, Eq)]
pub struct Verdict {
    /// The changed lines that are instrumented and count.
    pub changed: usize,
    pub covered: usize,
    /// The changed lines the tests did not run, in file and line order.
    pub uncovered: Vec<(String, u32)>,
    /// All the lines that count, and how many of them ran (shown for reference, never judged).
    pub total: usize,
    pub total_covered: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    Pass,
    /// Too few changed lines to judge the share.
    NotJudged,
    Stop,
}

/// A changed line that is not in the report (a comment, a signature, a blank, a line in a file the tool did not
/// instrument) does not count either way.
pub fn judge(changed: &BTreeMap<String, BTreeSet<u32>>, counted: &BTreeMap<String, Lines>) -> Verdict {
    let mut verdict = Verdict {
        changed: 0,
        covered: 0,
        uncovered: Vec::new(),
        total: counted.values().map(BTreeMap::len).sum(),
        total_covered: counted
            .values()
            .flat_map(BTreeMap::values)
            .filter(|count| **count > 0)
            .count(),
    };
    for (file, numbers) in changed {
        let Some(lines) = counted.get(file) else { continue };
        for number in numbers {
            let Some(count) = lines.get(number) else { continue };
            verdict.changed += 1;
            if *count > 0 {
                verdict.covered += 1;
            } else {
                verdict.uncovered.push((file.clone(), *number));
            }
        }
    }
    verdict
}

/// `min_changed` is a percent; 0 never stops. A commit with fewer than `min_lines` countable changed lines (or none) is
/// not judged.
pub fn decide(verdict: &Verdict, min_changed: i64, min_lines: usize) -> Decision {
    if verdict.changed == 0 || verdict.changed < min_lines {
        return Decision::NotJudged;
    }
    let share_below = (verdict.covered as i64) * 100 < min_changed * (verdict.changed as i64);
    if min_changed > 0 && share_below {
        Decision::Stop
    } else {
        Decision::Pass
    }
}

/// A share in percent with one decimal place. 100.0 when there is nothing to count.
pub fn percent(part: usize, whole: usize) -> String {
    if whole == 0 {
        return "100.0".to_string();
    }
    format!("{:.1}", part as f64 * 100.0 / whole as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counted() -> BTreeMap<String, Lines> {
        BTreeMap::from([
            (
                "a.rs".to_string(),
                Lines::from([(1, 2), (2, 0), (3, 0), (4, 1), (9, 1)]),
            ),
            ("b.rs".to_string(), Lines::from([(1, 1)])),
        ])
    }

    fn changed(items: &[(&str, &[u32])]) -> BTreeMap<String, BTreeSet<u32>> {
        items
            .iter()
            .map(|(file, lines)| (file.to_string(), lines.iter().copied().collect()))
            .collect()
    }

    #[test]
    fn counts_only_changed_lines_the_report_knows_and_lists_the_ones_not_run() {
        let verdict = judge(&changed(&[("a.rs", &[1, 2, 3, 4, 5]), ("c.rs", &[1])]), &counted());
        assert_eq!(
            verdict.changed, 4,
            "line 5 is not instrumented and c.rs is not in the report"
        );
        assert_eq!(verdict.covered, 2);
        assert_eq!(verdict.uncovered, [("a.rs".to_string(), 2), ("a.rs".to_string(), 3)]);
        assert_eq!((verdict.total, verdict.total_covered), (6, 4));
    }

    #[test]
    fn stops_below_the_share_and_passes_at_it() {
        let at = |covered: usize, changed: usize| Verdict {
            changed,
            covered,
            uncovered: Vec::new(),
            total: 0,
            total_covered: 0,
        };
        assert_eq!(decide(&at(16, 20), 80, 10), Decision::Pass, "exactly 80% passes");
        assert_eq!(decide(&at(15, 20), 80, 10), Decision::Stop, "75% stops");
        assert_eq!(
            decide(&at(0, 20), 0, 10),
            Decision::Pass,
            "min_changed = 0 only measures"
        );
        assert_eq!(decide(&at(0, 9), 80, 10), Decision::NotJudged, "fewer than min_lines");
        assert_eq!(decide(&at(0, 10), 80, 10), Decision::Stop, "min_lines itself is judged");
        assert_eq!(decide(&at(0, 0), 80, 0), Decision::NotJudged, "nothing to count");
        assert_eq!(
            decide(&at(0, 1), 80, 0),
            Decision::Stop,
            "min_lines = 0 judges even one line"
        );
    }

    #[test]
    fn percent_has_one_decimal_and_an_empty_whole_is_full() {
        assert_eq!(percent(2, 3), "66.7");
        assert_eq!(percent(0, 0), "100.0");
        assert_eq!(percent(1, 1), "100.0");
    }
}
