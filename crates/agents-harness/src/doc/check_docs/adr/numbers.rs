//! Numbers of ADRs: two or more ADRs that carry the same number (`adr-duplicate-number`).

use std::collections::BTreeMap;

use super::{adr_number, adr_paths};
use crate::config::value::Value;
use crate::doc::check_docs::{Problem, problem};
use crate::msg;

/// The numbers that two or more ADRs carry, one finding for each number. The finding is put on the first of the paths in
/// path order, and its text names every path. The ADRs left out by `[docs.exempt]` and `[docs.exempt_dirs]` and the
/// README of the list are not counted, and a file whose name does not start with a number (`NNNN-`) has no number.
pub fn check_adr_numbers(values: &[(String, Value)]) -> Vec<Problem> {
    duplicate_problems(&adr_paths(values))
}

/// The findings for the paths (separated from `check_adr_numbers` so that the decision does not depend on git).
fn duplicate_problems(paths: &[String]) -> Vec<Problem> {
    let mut by_number: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for rel in paths {
        let number = adr_number(rel);
        if !number.is_empty() {
            by_number.entry(number).or_default().push(rel);
        }
    }
    by_number
        .into_iter()
        .filter(|(_, rels)| rels.len() > 1)
        .map(|(number, mut rels)| {
            rels.sort_unstable();
            problem(
                rels[0],
                0,
                &number,
                "adr-duplicate-number",
                &msg!(
                    "docs.adr_duplicate_number",
                    "{number} を冠した ADR が {count} 本ある: {paths}。後から入った方を `harness adr-next <slug>` で取り直した番号に付け替える（ファイル名・見出し・逆リンク・一覧も直す）",
                    number = number,
                    count = rels.len(),
                    paths = rels.join(&msg!("docs.list_separator", "・"))
                ),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(paths: &[&str]) -> Vec<(String, String, String)> {
        let paths: Vec<String> = paths.iter().map(ToString::to_string).collect();
        duplicate_problems(&paths)
            .into_iter()
            .map(|found| (found.from, found.raw, found.detail))
            .collect()
    }

    #[test]
    fn the_same_number_on_two_files_fails_and_names_both() {
        // Failing example: two files with the number 0279 (the names after the number differ). The finding names both
        // paths. Passing example: all the numbers differ.
        let rows = found(&["docs/adr/0278-a.md", "docs/adr/0279-b.md", "docs/adr/0279-c.md"]);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0].0, "docs/adr/0279-b.md");
        assert_eq!(rows[0].1, "0279");
        assert!(rows[0].2.contains("docs/adr/0279-b.md"), "{}", rows[0].2);
        assert!(rows[0].2.contains("docs/adr/0279-c.md"), "{}", rows[0].2);
        assert!(rows[0].2.contains("harness adr-next"), "{}", rows[0].2);
        assert!(found(&["docs/adr/0278-a.md", "docs/adr/0279-b.md", "docs/adr/0280-c.md"]).is_empty());
    }

    #[test]
    fn each_duplicated_number_is_one_finding() {
        // Two numbers duplicated, and one number carried by three files: one finding for each number.
        let rows = found(&[
            "docs/adr/0001-a.md",
            "docs/adr/0001-b.md",
            "docs/adr/0002-a.md",
            "docs/adr/0002-b.md",
            "docs/adr/0002-c.md",
            "docs/adr/0003-a.md",
        ]);
        let numbers: Vec<&str> = rows.iter().map(|row| row.1.as_str()).collect();
        assert_eq!(numbers, ["0001", "0002"], "{rows:?}");
        assert!(rows[1].2.contains("0002-c.md"), "{}", rows[1].2);
    }

    #[test]
    fn a_file_without_a_number_is_not_counted() {
        // Failing example: none. Passing examples: README.md and a name that does not start with 4 digits and a hyphen are
        // not ADRs with a number, so two of them do not collide.
        assert!(found(&["docs/adr/README.md", "docs/adr/notes.md", "docs/adr/draft/notes.md"]).is_empty());
        assert!(
            found(&[
                "docs/adr/12-a.md",
                "docs/adr/12-b.md",
                "docs/adr/00001-a.md",
                "docs/adr/00001-b.md"
            ])
            .is_empty()
        );
        assert!(found(&[]).is_empty());
    }
}
