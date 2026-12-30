//! The output of `harness docs`: the summary line, the failures, and the form of `--json`.

use super::code::scan::CodeCounts;
use super::{Findings, Gone, Problem};
use crate::delivery;
use crate::doc::common;
use crate::doc::report;
use crate::msg;
use crate::pyjson::{self, value::Json};

/// The part for the files that a setting keeps the harness from delivering (empty when there is none).
fn switched_text(gone: &Gone) -> String {
    if gone.switched.is_empty() {
        return String::new();
    }
    msg!(
        "docs.switched_places",
        " / 設定で配布しないファイル {count} 件",
        count = gone.switched.len()
    )
}

/// `--json`: the failures to standard output, and the summary of the left-out references to standard error.
pub(super) fn print_json(found: &Findings, gone: &Gone) {
    let rows = Json::Array(found.problems.iter().map(Problem::json).collect());
    println!("{}", pyjson::dump::dumps_with(&rows, Some(2), false));
    if !gone.is_empty() {
        eprintln!(
            "{}{}",
            msg!(
                "docs.gone_summary",
                "削除済みのディレクトリ {places} 件・削除済みの seed {seed} 件・以前の構成のディレクトリ {retired} 件・チェックしなかった参照 {skipped} 件",
                places = gone.places.len(),
                seed = gone.seed.len(),
                retired = gone.retired.len(),
                skipped = found.skipped
            ),
            switched_text(gone)
        );
    }
}

/// The part of the summary line for the references left out because their locations are gone (empty when none are gone).
fn removed_text(gone: &Gone, skipped: usize) -> String {
    if gone.is_empty() {
        return String::new();
    }
    let retired = if gone.retired.is_empty() {
        String::new()
    } else {
        msg!(
            "docs.retired_places",
            " / 以前の構成のディレクトリ {count} 件",
            count = gone.retired.len()
        )
    };
    msg!(
        "docs.skipped",
        "・チェックしなかった参照 {skipped} 件（削除済みのディレクトリ {places} 件 / 削除済みの seed {seed} 件{retired}）",
        skipped = skipped,
        places = gone.places.len(),
        seed = gone.seed.len(),
        retired = retired + &switched_text(gone)
    )
}

/// The part of the summary line for the split of the code references into comments and the rest.
fn breakdown_text(counts: &CodeCounts) -> String {
    msg!(
        "docs.code_breakdown",
        "（コメント {comments} / それ以外 {others}）",
        comments = counts.in_comment,
        others = counts.seen - counts.in_comment
    )
}

/// The part of the summary line for the number of paths (documents and comments).
fn paths_text(path_count: usize, counts: &CodeCounts) -> String {
    msg!(
        "docs.paths",
        "{total} paths（文書 {docs} / コメント {comments}）",
        total = path_count + counts.comment_paths,
        docs = path_count,
        comments = counts.comment_paths
    )
}

/// The part of the summary line for the names checked, and the names left out (a file that is not tracked or a name that
/// cannot be looked for).
fn names_text(looked: usize, skipped: usize) -> String {
    msg!(
        "docs.names",
        "{looked} names（チェックしなかった名前 {skipped} 件）",
        looked = looked,
        skipped = skipped
    )
}

/// The lines for one failure (the place and the reason, then the candidates of anchors when there are some).
fn problem_lines(row: &Problem) -> Vec<String> {
    let place = if row.line > 0 {
        format!("{}:{}", row.from, row.line)
    } else {
        row.from.clone()
    };
    let mut lines = vec![format!("  {place}  [{}] {}", row.reason, row.detail)];
    if let Some(suggestions) = row.suggestions.as_ref().filter(|items| !items.is_empty()) {
        let shown: Vec<String> = suggestions.iter().map(|item| format!("#{item}")).collect();
        lines.push(format!(
            "      {}",
            msg!("docs.suggestions", "候補: {anchors}", anchors = shown.join(" / "))
        ));
    }
    lines
}

/// The text form: the summary line, then the failures.
pub(super) fn print_text(found: &Findings, doc_count: usize, excluded: usize, gone: &Gone, notes: &[String]) {
    let exempted = report::excluded_note(excluded);
    let removed = removed_text(gone, found.skipped);
    let breakdown = breakdown_text(&found.counts);
    let paths = paths_text(found.path_count, &found.counts);
    let names = names_text(found.named_looked, found.named_skipped);
    println!(
        "{} docs, {paths}, {} code refs{breakdown}, {names}, {} problems{exempted}{removed}{}{}",
        doc_count,
        found.counts.seen,
        found.problems.len(),
        delivery::tree::delivered_note(),
        common::unreadable_note()
    );
    for note in notes {
        println!("  {note}");
    }
    for row in &found.problems {
        for line in problem_lines(row) {
            println!("{line}");
        }
    }
}

/// The decision table (a set of functions).
#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::check_docs::problem;

    fn gone(places: &[&'static str], seed: &[&str], retired: &[&str], switched: &[&str]) -> Gone {
        let retired: Vec<String> = retired.iter().map(ToString::to_string).collect();
        Gone {
            places: places.to_vec(),
            seed: seed.iter().map(ToString::to_string).collect(),
            retired: retired.leak(),
            switched: switched.iter().map(ToString::to_string).collect(),
        }
    }

    fn row(line: usize, suggestions: Option<Vec<String>>) -> Problem {
        Problem {
            suggestions,
            ..problem("a.md", line, "[x](./b.md)", "missing-file", "b.md")
        }
    }

    #[test]
    fn removed_text_is_empty_when_nothing_is_gone() {
        assert_eq!(removed_text(&gone(&[], &[], &[], &[]), 7), "");
        assert_eq!(
            removed_text(&gone(&["p"], &["s1", "s2"], &[], &[]), 7),
            "・チェックしなかった参照 7 件（削除済みのディレクトリ 1 件 / 削除済みの seed 2 件）"
        );
        assert_eq!(
            removed_text(&gone(&[], &[], &[], &["w"]), 1),
            "・チェックしなかった参照 1 件（削除済みのディレクトリ 0 件 / 削除済みの seed 0 件 / 設定で配布しないファイル 1 件）"
        );
        assert_eq!(
            removed_text(&gone(&[], &[], &["r"], &[]), 0),
            "・チェックしなかった参照 0 件（削除済みのディレクトリ 0 件 / 削除済みの seed 0 件 / 以前の構成のディレクトリ 1 件）"
        );
    }

    #[test]
    fn counts_are_split_into_comments_and_the_rest() {
        let counts = CodeCounts {
            seen: 10,
            in_comment: 4,
            comment_paths: 3,
        };
        assert_eq!(breakdown_text(&counts), "（コメント 4 / それ以外 6）");
        assert_eq!(paths_text(5, &counts), "8 paths（文書 5 / コメント 3）");
    }

    #[test]
    fn problem_lines_show_the_line_only_when_there_is_one() {
        assert_eq!(
            problem_lines(&row(3, None)),
            vec!["  a.md:3  [missing-file] b.md".to_string()]
        );
        assert_eq!(
            problem_lines(&row(0, None)),
            vec!["  a.md  [missing-file] b.md".to_string()]
        );
    }

    #[test]
    fn problem_lines_add_candidates_only_when_there_are_some() {
        let with = problem_lines(&row(1, Some(vec!["x".to_string(), "y".to_string()])));
        assert_eq!(with.len(), 2);
        assert_eq!(with[1], "      候補: #x / #y");
        assert_eq!(problem_lines(&row(1, Some(Vec::new()))).len(), 1);
    }
}
