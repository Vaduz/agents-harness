//! The words to look for and the match against prose. In the harness repository the words are all the words not to use;
//! in a derived repository, only the words of the field checked in derived repositories. The frontmatter, the code blocks
//! and the inline code are blanked out by the same functions as the markup check, so the line numbers are kept. A word
//! is matched as a complete substring of the line, so a word that is part of another word (`上げ` of `立ち上げ`) is not
//! put in the list of the words not to use.

use std::collections::BTreeSet;

use super::list::Term;
use crate::config::value::Value;
use crate::doc::check_markup::blank;
use crate::doc::common;
use crate::msg;
use crate::pytext;

/// A word to look for, with the word to use instead.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Watched {
    pub banned: String,
    pub used: String,
}

/// The words to look for. In the harness repository, all the words not to use; in a derived repository, only the words
/// of `派生でもチェック`.
pub(super) fn watched_words(terms: &[Term], harness: bool) -> Vec<Watched> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for term in terms {
        let words = if harness { &term.banned } else { &term.derived };
        for word in words {
            if seen.insert(word.clone()) {
                out.push(Watched {
                    banned: word.clone(),
                    used: term.used.clone(),
                });
            }
        }
    }
    out
}

/// The words declared with a reason (`[docs.terms_exempt]`). One with an empty reason is not regarded as declared.
/// The second value is the words whose reason is empty.
pub(super) fn exempt_words(values: &[(String, Value)]) -> (BTreeSet<String>, Vec<String>) {
    let mut declared = BTreeSet::new();
    let mut empty = Vec::new();
    for (word, why) in common::table(values, "TERMS_EXEMPT") {
        if pytext::strip(&common::value_text(&why)).is_empty() {
            empty.push(word);
        } else {
            declared.insert(word);
        }
    }
    (declared, empty)
}

/// One finding in a document (`from` is added by the caller).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Found {
    pub line: usize,
    pub banned: String,
    pub used: String,
    pub text: String,
}

/// Checks one document. `text` is the whole file.
pub(super) fn lint_terms(text: &str, words: &[Watched]) -> Vec<Found> {
    let split: Vec<String> = common::universal_newlines(text)
        .split('\n')
        .map(str::to_string)
        .collect();
    let lines = blank::blank_frontmatter(&split);
    let prose = blank::strip_code(&lines);
    let mut out = Vec::new();
    for (index, line) in prose.iter().enumerate() {
        for word in words {
            if line.contains(word.banned.as_str()) {
                out.push(Found {
                    line: index + 1,
                    banned: word.banned.clone(),
                    used: word.used.clone(),
                    text: pytext::strip(&split[index]).to_string(),
                });
            }
        }
    }
    out
}

pub(super) fn found_message(found: &Found) -> String {
    msg!(
        "terms.found",
        "「{banned}」ではなく「{used}」を使う: {text}",
        banned = found.banned,
        used = found.used,
        text = excerpt(&found.text)
    )
}

/// The line, cut to a length that fits on a line of the output.
fn excerpt(text: &str) -> String {
    const LIMIT: usize = 80;
    if common::char_len(text) <= LIMIT {
        return text.to_string();
    }
    let cut: String = text.chars().take(LIMIT).collect();
    format!("{cut}…")
}

/// The decision table (a set of functions). The set that launches the checker in a temporary repository (how targets
/// are selected, and the config) is held by tests/doc_terms.rs.
#[cfg(test)]
mod tests {
    use super::super::list::{LIST, parse_terms};
    use super::*;

    fn words(harness: bool) -> Vec<Watched> {
        let (terms, problems) = parse_terms(LIST);
        assert!(problems.is_empty(), "{problems:?}");
        watched_words(&terms, harness)
    }

    fn banned_in(text: &str, harness: bool) -> Vec<String> {
        lint_terms(text, &words(harness))
            .into_iter()
            .map(|found| found.banned)
            .collect()
    }

    /// A word in prose fails; the same word inside inline code or a code block passes.
    #[test]
    fn prose_fails_and_code_passes() {
        assert_eq!(banned_in("版上げをする。\n", true), ["版上げ"]);
        assert!(banned_in("`版上げ` をする。\n", true).is_empty());
        assert!(banned_in("```\n版上げ\n```\n", true).is_empty());
        assert!(banned_in("~~~\n版上げ\n~~~\n", true).is_empty());
        assert_eq!(
            banned_in("```\n版上げ\n```\n版上げ\n", true).len(),
            1,
            "fails outside a fence"
        );
    }

    /// The frontmatter is not read, and the line number is kept.
    #[test]
    fn frontmatter_is_blank_and_lines_are_kept() {
        let text = "---\ndescription: 版上げ\n---\n\n本文。\n版上げ。\n";
        let found = lint_terms(text, &words(true));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].line, 6);
    }

    /// A word that is part of another word is not in the list, so the other word passes (`上げ` and `立ち上げ`). A word
    /// that is a complete substring of the line fails even in the middle of a sentence.
    #[test]
    fn substring_of_another_word_passes() {
        assert!(banned_in("README を立ち上げます。\n", true).is_empty());
        assert!(banned_in("バージョンを上げる。\n", true).is_empty());
        assert_eq!(banned_in("リリースの版上げと再起動。\n", true), ["版上げ"]);
        assert_eq!(
            banned_in("A版上げ、B版上げ。\n", true).len(),
            1,
            "1 finding per word per line"
        );
    }

    /// The harness repository checks every word not to use; a derived repository checks only `派生でもチェック`.
    #[test]
    fn derived_checks_only_its_words() {
        assert_eq!(banned_in("出来事が起きた。\n", true), ["出来事"]);
        assert!(banned_in("出来事が起きた。\n", false).is_empty());
        assert_eq!(banned_in("起こし直す。\n", false), ["起こし直"]);
        assert_eq!(banned_in("起き直す。\n", true), ["起き直"]);
        assert!(banned_in("起き直す。\n", false).is_empty());
    }

    /// The word to use is added to the finding.
    #[test]
    fn finding_carries_the_word_to_use() {
        let found = lint_terms("版上げをする。\n", &words(true));
        assert_eq!(found[0].used, "バージョンを上げる");
        assert!(found_message(&found[0]).contains("バージョンを上げる"));
    }

    /// A word declared with a reason is excluded; one with an empty reason is not.
    #[test]
    fn exempt_needs_a_reason() {
        let table = |entries: &[(&str, &str)]| {
            vec![(
                "TERMS_EXEMPT".to_string(),
                Value::Table(
                    entries
                        .iter()
                        .map(|(word, why)| (word.to_string(), Value::str(why)))
                        .collect(),
                ),
            )]
        };
        let (declared, empty) = exempt_words(&table(&[("起こし直", "理由")]));
        assert!(declared.contains("起こし直") && empty.is_empty());
        let (declared, empty) = exempt_words(&table(&[("起こし直", "  ")]));
        assert!(declared.is_empty());
        assert_eq!(empty, ["起こし直"]);
    }
}
