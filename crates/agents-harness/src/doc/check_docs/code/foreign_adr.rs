//! How the ADRs of other repositories are written (⑥): an `ADR NNNN` inside a comment must be a number this repository has,
//! or be written with the name of the repository.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use regex::Regex;

use super::char_at;
use crate::doc::adr_rules;
use crate::doc::check_docs::{Problem, problem};
use crate::{msg, pytext};

/// `(?<!の )ADR\s*(\d{4})`, the form of the mention of an ADR in another repository, without the lookbehind. The
/// lookbehind is checked by hand in `adr_mentions`.
static ADR_MENTION_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"ADR{}*(\d{{4}})", pytext::SPACE)).unwrap());
/// The numbers of the ADRs this repository has: the documents whose file name is an ADR's (`adr_rules::adr_number_of`, the
/// same rule as `adr-next` and the other ADR checks, so a name in capitals or in Japanese counts too).
pub(super) fn known_adr_numbers(docs: &[String]) -> BTreeSet<String> {
    docs.iter()
        .filter_map(|doc| adr_rules::adr_number_of(doc).map(str::to_string))
        .collect()
}

/// Mentions of `ADR NNNN`. Returns (character position, the matched string, number). Those immediately preceded by
/// `の ` (the form `<repository name> の ADR NNNN`) or `'s ` (the English form `<repository name>'s ADR NNNN`) are
/// excluded. The two forms do not depend on the language of the config, and both are always accepted.
fn adr_mentions(line: &str) -> Vec<(usize, String, String)> {
    ADR_MENTION_RE
        .captures_iter(line)
        .filter_map(|found| {
            let whole = found.get(0)?;
            let before = &line[..whole.start()];
            if before.ends_with("の ") || before.ends_with("'s ") {
                return None;
            }
            Some((
                char_at(line, whole.start()),
                whole.as_str().to_string(),
                found[1].to_string(),
            ))
        })
        .collect()
}

/// Fails if an `ADR NNNN` inside a comment is a number that this repository does not have (how external ADRs are
/// written in ⑥).
pub(super) fn check_adr_mentions(
    rel: &str,
    source: &str,
    numbers: &BTreeSet<String>,
    starts: &BTreeMap<usize, usize>,
) -> Vec<Problem> {
    let mut problems = Vec::new();
    for (index, line) in source.split('\n').enumerate() {
        let Some(start) = starts.get(&(index + 1)) else {
            continue;
        };
        for (at, raw, number) in adr_mentions(line) {
            if at < *start || numbers.contains(&number) {
                continue;
            }
            problems.push(problem(
                rel,
                index + 1,
                &raw,
                "foreign-adr",
                &msg!(
                    "docs.foreign_adr",
                    "ADR {number} はこのリポジトリに無い。別のリポジトリの ADR は `<リポジトリ名> の ADR {number}`（英語では `<リポジトリ名>'s ADR {number}`）と書く",
                    number = number
                ),
            ));
        }
    }
    problems
}

/// The decision table (a set of functions).
#[cfg(test)]
mod tests {
    use super::*;

    /// A hand-written replacement of `ADR_MENTION_RE = r"(?<!の )ADR\s*(\d{4})"`. The expected values are the `finditer`
    /// of Python's re (positions are in characters).
    ///
    /// (character position, matched string, number)
    type Mention<'a> = (usize, &'a str, &'a str);

    #[test]
    fn adr_mentions_match_python() {
        let cases: &[(&str, &[Mention])] = &[
            ("ADR 0001", &[(0, "ADR 0001", "0001")]),
            ("の ADR 0001", &[]),
            ("のADR 0001", &[(1, "ADR 0001", "0001")]),
            ("の  ADR 0001", &[(3, "ADR 0001", "0001")]),
            ("x の ADR 0001 と ADR 0002", &[(15, "ADR 0002", "0002")]),
            ("ADR0003", &[(0, "ADR0003", "0003")]),
            ("ADR 12345", &[(0, "ADR 1234", "1234")]),
            ("ADR 123", &[]),
            ("ADR\u{3000}0004", &[(0, "ADR\u{3000}0004", "0004")]),
            ("ADR\u{1c}0005", &[(0, "ADR\u{1c}0005", "0005")]),
            ("の ADR 0006 / ADR 0007", &[(13, "ADR 0007", "0007")]),
            ("example の ADR 0022 / 0041", &[]),
            ("ADR １２３４", &[(0, "ADR １２３４", "１２３４")]),
        ];
        for (line, want) in cases {
            let want: Vec<(usize, String, String)> = want
                .iter()
                .map(|(at, raw, number)| (*at, raw.to_string(), number.to_string()))
                .collect();
            assert_eq!(adr_mentions(line), want, "{line:?}");
        }
    }

    // The English form `<repository name>'s ADR NNNN`. As in the Japanese form, ADR is not
    // attached to the second and later numbers in a list of numbers.
    #[test]
    fn adr_mentions_accept_the_english_qualifier() {
        let cases: &[(&str, &[Mention])] = &[
            ("agents-harness's ADR 0003", &[]),
            ("example's ADR 0022 / 0041", &[]),
            ("x's ADR 0001 and ADR 0002", &[(17, "ADR 0002", "0002")]),
            // Failing examples: a form without an apostrophe, a form without an s, a form without a space, and an
            // apostrophe that is not ASCII.
            ("agents-harness ADR 0003", &[(15, "ADR 0003", "0003")]),
            ("examples ADR 0003", &[(9, "ADR 0003", "0003")]),
            ("x' ADR 0003", &[(3, "ADR 0003", "0003")]),
            ("x'sADR 0003", &[(3, "ADR 0003", "0003")]),
            ("x\u{2019}s ADR 0003", &[(4, "ADR 0003", "0003")]),
        ];
        for (line, want) in cases {
            let want: Vec<(usize, String, String)> = want
                .iter()
                .map(|(at, raw, number)| (*at, raw.to_string(), number.to_string()))
                .collect();
            assert_eq!(adr_mentions(line), want, "{line:?}");
        }
    }
}
