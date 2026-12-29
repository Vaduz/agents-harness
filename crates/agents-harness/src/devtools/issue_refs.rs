//! `issue-refs`: finds Issue-number references (`#` followed by digits) in the tracked files of the harness repository.
//! The Issues will not be readable once the repository is published, so a decision must be pointed at through the
//! decision records under `docs/decisions/` instead (→ docs/development.md#決定の記録の保存先と-1-件の形式).
//!
//! It stops by default and `--no-gate` only lists, like the other review tools (→
//! src/agents_harness/docs/documentation.md#定期精査のうち-commit-を止めるのは識別子だけ). It is a developer
//! subcommand and not part of `docs` or `claims`, because those two are delivered to derived repositories, where a
//! reference to their own Issue is legitimate and would need an on/off setting. The exclusion table is in this file for
//! the same reason: it is not a setting.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use regex::Regex;

use super::line_review::{covers, parse_gate, report, scan};
use crate::msg;

/// The description for `issue-refs -h`.
pub fn description() -> String {
    msg!(
        "issue_refs.help",
        "追跡するファイルにある Issue 番号の参照（# と数字の並び）を一覧にする。

    issue-refs            参照が 1 件でもあれば失敗にする
    issue-refs --no-gate  一覧を出すだけで、失敗にしない

参照として扱うもの:
- 1〜4 桁の数字が続く #。直前が英数字・_・& なら扱わない。
- 数字の直後に英字や日本語の文字などが続くものは扱わない（`#12px` など）。

読まないもの:
- シンボリックリンクと、UTF-8 のテキストでないファイル。
- コードの表（EXCLUDED）にあるパス。表は理由つきで、設定では変えられない。

出力は、件数の行と、1 件ずつの パス:行 と番号。番号の代わりに、docs/decisions/ の下の決定の記録を指して書く。

終了コード:
    0  参照が無い。--no-gate では参照があっても 0
    1  参照がある、または git がファイルの一覧を返さない
    2  引数の誤り、ハーネスのリポジトリでない

詳細は {ref:docs/development.md#issue-番号を書かずに決定を指す}。"
    )
}

/// An Issue-number reference: `#` and 1 to 4 digits, not preceded by a word character or `&`, and not followed by one.
/// 4 digits at most, so that a 6-digit color such as a hexadecimal one is not taken for an Issue.
static REF_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:^|[^0-9A-Za-z_&])#([0-9]{1,4})\b").unwrap());

/// Files where an Issue number may stay, with the reason. A reason is required: a row without one would be a silent
/// exemption. Paths are repository-root relative; a trailing `/` makes the row a directory prefix.
const EXCLUDED: &[(&str, &str)] = &[
    (
        "crates/agents-harness/src/devtools/issue_refs.rs",
        "the decision table of this check holds examples written as `#` and digits / このチェックのテーブルテストが、# と数字の例を持つ",
    ),
    (
        "crates/agents-harness/tests/title_table/mod.rs",
        "the inputs of the session-title decision table are prompts that name an Issue as `#` and digits, so the form must stay / session-title のテーブルテストの入力が、# と数字で Issue を指す形の prompt で、形を保つ必要がある",
    ),
    (
        "crates/agents-harness/src/tasks/core/pr/tests.rs",
        "the inputs of the decision table of a pull request are titles and bodies that name an Issue as `#` and digits, so the form must stay / PR のテーブルテストの入力が、# と数字で Issue を指す title と本文で、形を保つ必要がある",
    ),
    (
        "crates/agents-harness/tests/tasks/pr_flow.rs",
        "the pull requests of the cases name an Issue in the title and the body as `#` and digits, as a real pull request does, so the form must stay / シナリオの PR が、本物と同じく title と本文で # と数字で Issue を指すので、形を保つ必要がある",
    ),
    (
        "crates/agents-harness/tests/issue_refs.rs",
        "the cases that launch this check hold examples written as `#` and digits / このチェックを起動するテーブルテストが、# と数字の例を持つ",
    ),
];

/// Why a file is excluded, if it is.
fn excluded(rel: &str) -> Option<&'static str> {
    EXCLUDED.iter().find(|(path, _)| covers(path, rel)).map(|(_, why)| *why)
}

/// The references in one text (line number from 1, the number without `#`).
fn find(text: &str) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    for (index, line) in text.split('\n').enumerate() {
        for hit in REF_RE.captures_iter(line) {
            found.push((index + 1, hit[1].to_string()));
        }
    }
    found
}

const USAGE: &str = "使い方: issue-refs [--no-gate]";

pub fn main(args: &[String]) -> i32 {
    let (gate, root) = match super::harness_entry(args, parse_gate, USAGE) {
        Ok(entry) => entry,
        Err(code) => return code,
    };
    let hits = match scan(root, |rel| excluded(rel).is_some(), |_, text| find(text)) {
        Ok(hits) => hits,
        Err(why) => {
            eprintln!("issue-refs: {why}");
            return 1;
        }
    };
    let numbers: BTreeSet<&str> = hits.iter().map(|(_, (_, number))| number.as_str()).collect();
    let files: BTreeSet<&str> = hits.iter().map(|(rel, _)| rel.as_str()).collect();
    let headline = msg!(
        "issue_refs.headline",
        "Issue 番号の参照 {count} 件（異なる番号 {numbers}・ファイル {files}）・{mode}",
        count = hits.len(),
        numbers = numbers.len(),
        files = files.len(),
        mode = if gate {
            msg!("issue_refs.gate", "1 件でもあれば失敗")
        } else {
            msg!("issue_refs.no_gate", "失敗にしない（--no-gate）")
        }
    );
    let rows: Vec<String> = hits
        .iter()
        .map(|(rel, (line, number))| format!("{rel}:{line}  #{number}"))
        .collect();
    report(&headline, &rows, gate, || {
        msg!(
            "issue_refs.fix",
            "Issue 番号の参照が {count} 件ある。番号を書かず、決定の記録（docs/decisions/）を指す形に直す（→ \
             {ref:docs/development.md#issue-番号を書かずに決定を指す}）",
            count = hits.len()
        )
    })
}

/// The decision table of the pattern (the cases that launch the subcommand are in tests/issue_refs.rs).
#[cfg(test)]
mod tests {
    use super::*;

    fn numbers(text: &str) -> Vec<String> {
        find(text).into_iter().map(|(_, number)| number).collect()
    }

    /// Failing examples: forms that name an Issue.
    #[test]
    fn finds_issue_references() {
        let cases: &[(&str, &str, &[&str])] = &[
            ("inside parentheses", "決めた（#123）。", &["123"]),
            ("at the start of a line", "#7 で直した", &["7"]),
            ("inside parentheses in English text", "decided in (#1234).", &["1234"]),
            (
                "a reference naming another repository",
                "sample-repo #130 の実測",
                &["130"],
            ),
            ("several in one line", "#12・#34 と #56", &["12", "34", "56"]),
            ("right before punctuation", "see #99.", &["99"]),
            (
                "full-width parentheses, not ASCII ones",
                "（agents-harness #191）",
                &["191"],
            ),
        ];
        for (label, body, want) in cases {
            assert_eq!(numbers(body), want.to_vec(), "{label}: {body:?}");
        }
    }

    /// Passing examples: forms that look similar but do not name an Issue.
    #[test]
    fn ignores_other_hash_forms() {
        let cases = [
            ("HTML numeric character reference", "&#39; と &#8212;"),
            ("link to a heading", "[x](./checks.md#4-つの値)"),
            ("# in the middle of a word", "foo#12 は拾わない"),
            ("a letter right after the digits", "#12px と #1a2b3c"),
            ("6-digit color value", "color: #123456;"),
            ("number with 5 or more digits", "#12345 は Issue の桁数を超える"),
            ("notation example without digits", "Issue 番号は `#NNN` と書いていた"),
            ("shebang", "#!/bin/sh"),
        ];
        for (label, body) in cases {
            assert_eq!(numbers(body), Vec::<String>::new(), "{label}: {body:?}");
        }
    }

    /// The line number counts from 1.
    #[test]
    fn reports_line_numbers() {
        assert_eq!(find("a\nb #5\nc #6"), vec![(2, "5".to_string()), (3, "6".to_string())]);
    }

    /// An exclusion matches a file exactly, and a directory prefix only when the row ends with `/`.
    #[test]
    fn exclusion_matches_exact_paths() {
        assert!(excluded("crates/agents-harness/src/devtools/issue_refs.rs").is_some());
        assert!(excluded("crates/agents-harness/tests/title_table/mod.rs").is_some());
        assert!(excluded("crates/agents-harness/tests/title_table/other.rs").is_none());
        assert!(excluded("crates/agents-harness/src/devtools/issue_refs.rs.bak").is_none());
        assert!(excluded("crates/agents-harness/src/devtools/other.rs").is_none());
        assert!(
            EXCLUDED.iter().all(|(_, why)| !why.trim().is_empty()),
            "there is an exclusion without a reason"
        );
    }
}
