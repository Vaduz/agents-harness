//! The ranking of sections by BM25, and the one line of a section that is shown (→
//! docs/decisions/search.md#順位は-bm25-で付け統計は対象の全体から取る). Pure.

use std::collections::{BTreeSet, HashMap};

use super::tokens::Splitter;
use crate::pytext;

/// The two constants of BM25, as measured (not tuned to this repository).
const K1: f64 = 1.2;
const B: f64 = 0.75;
/// The number of characters a shown line is cut to.
const LINE_CHARS: usize = 120;

/// What the ranking needs of one section: how many terms it has, and how often each term of the query is in it.
pub struct Counted {
    length: usize,
    found: HashMap<String, usize>,
}

/// Counts the terms of one section against the terms of the query.
pub fn count(query: &BTreeSet<String>, lines: &[&str], splitter: &Splitter) -> Counted {
    let mut counted = Counted {
        length: 0,
        found: HashMap::new(),
    };
    for line in lines {
        for term in splitter.terms(line) {
            counted.length += 1;
            if query.contains(&term) {
                *counted.found.entry(term).or_insert(0) += 1;
            }
        }
    }
    counted
}

/// The sections that hold a term of the query, as (index, score), the best first. Sections with the same score keep their
/// order. The statistics (the number of sections that hold a term, the average length) are of all the sections given.
pub fn rank(query: &BTreeSet<String>, sections: &[Counted]) -> Vec<(usize, f64)> {
    let total = sections.len() as f64;
    let average = sections.iter().map(|section| section.length).sum::<usize>() as f64 / total.max(1.0);
    let mut scores = vec![0.0_f64; sections.len()];
    for term in query {
        let holders = sections
            .iter()
            .filter(|section| section.found.contains_key(term))
            .count() as f64;
        let idf = (1.0 + (total - holders + 0.5) / (holders + 0.5)).ln();
        for (score, section) in scores.iter_mut().zip(sections) {
            if let Some(&times) = section.found.get(term) {
                let times = times as f64;
                let norm = K1 * (1.0 - B + B * section.length as f64 / average);
                *score += idf * times * (K1 + 1.0) / (times + norm);
            }
        }
    }
    let mut ranked: Vec<(usize, f64)> = scores
        .into_iter()
        .enumerate()
        .filter(|(_, score)| *score > 0.0)
        .collect();
    ranked.sort_by(|left, right| right.1.total_cmp(&left.1).then(left.0.cmp(&right.0)));
    ranked
}

/// The line that is shown for a section: the line that holds the most terms of the query (the first of them), or the
/// first line that is not blank when no line holds one. Trimmed and cut. Empty when there is no line.
pub fn shown_line(query: &BTreeSet<String>, lines: &[&str], splitter: &Splitter) -> String {
    let mut best: Option<(usize, &str)> = None;
    for line in lines {
        let line = pytext::strip(line);
        if line.is_empty() {
            continue;
        }
        let held = splitter
            .terms(line)
            .into_iter()
            .filter(|term| query.contains(term))
            .collect::<BTreeSet<_>>()
            .len();
        if best.is_none_or(|(most, _)| held > most) {
            best = Some((held, line));
        }
    }
    best.map_or_else(String::new, |(_, line)| cut(line))
}

/// The first `LINE_CHARS` characters, with `…` when something is left out.
fn cut(line: &str) -> String {
    match line.char_indices().nth(LINE_CHARS) {
        Some((at, _)) => format!("{}…", &line[..at]),
        None => line.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{Counted, rank};
    use crate::doc::doc_search::tokens::Splitter;

    fn count(query: &BTreeSet<String>, lines: &[&str]) -> Counted {
        super::count(query, lines, &Splitter::Pairs)
    }

    fn shown_line(query: &BTreeSet<String>, lines: &[&str]) -> String {
        super::shown_line(query, lines, &Splitter::Pairs)
    }

    fn query(words: &[&str]) -> BTreeSet<String> {
        words.iter().map(ToString::to_string).collect()
    }

    /// The indexes of the ranked sections.
    fn order(words: &[&str], sections: &[&str]) -> Vec<usize> {
        let query = query(words);
        let counted: Vec<_> = sections.iter().map(|text| count(&query, &[text])).collect();
        rank(&query, &counted).into_iter().map(|(index, _)| index).collect()
    }

    #[test]
    fn a_rare_term_and_a_short_section_rank_higher() {
        // "disk" is in 2 of 3 sections and "tmux" in 1: the section with the rare term comes first.
        assert_eq!(
            order(&["disk", "tmux"], &["disk a b", "tmux a b", "disk c d"]),
            [1, 0, 2]
        );
        // The same count in a shorter section scores higher.
        assert_eq!(order(&["disk"], &["disk a b c d e f", "disk a"]), [1, 0]);
    }

    #[test]
    fn a_section_without_a_term_of_the_query_is_left_out() {
        assert!(order(&["disk"], &["a", "b"]).is_empty());
        assert!(order(&["disk"], &[]).is_empty());
        // Passing example: ties keep the order of the sections.
        assert_eq!(order(&["disk"], &["disk a", "disk b"]), [0, 1]);
    }

    #[test]
    fn the_shown_line_is_the_first_with_the_most_terms() {
        let query = query(&["disk", "tmux"]);
        assert_eq!(
            shown_line(&query, &["a", "disk", "  tmux disk  ", "disk tmux"]),
            "tmux disk"
        );
        assert_eq!(shown_line(&query, &["", "first", "second"]), "first");
        assert_eq!(shown_line(&query, &["", "  "]), "");
    }

    #[test]
    fn a_long_line_is_cut_by_characters() {
        let long = "節".repeat(121);
        assert_eq!(shown_line(&query(&[]), &[&long]), format!("{}…", "節".repeat(120)));
        // Passing example: 120 characters stay whole.
        let fits = "節".repeat(120);
        assert_eq!(shown_line(&query(&[]), &[&fits]), fits);
    }
}
