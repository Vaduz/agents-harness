//! `comment-language`: finds Japanese text in what only developers read in the harness repository's tracked files: the
//! code comments (Rust, TypeScript, TOML and YAML) and, in Rust, the messages of the assertion macros, of `panic!` and
//! its kind and of `expect` (which strings those are is decided in `messages`). These are written in English only.
//!
//! Shell and `.gitignore` comments are not read. Nor is a string that reaches such a message through a binding (the name
//! of a table row, a message built outside the assertion) or the notice of a skipped test, which the position does not
//! tell apart from the input of a test. What may stay in Japanese is what a text cites: text in backticks or quotation
//! marks (`"…"`, `“…”`, `「…」`) and a reference to a heading (a file name, `#` and the heading text). The files that are
//! the Japanese side by design are excluded as a whole (`EXCLUDED`, and the original of a delivered file that has an
//! English translation). Like `issue-refs`, it stops by default, `--no-gate` only lists, and the exclusions are in this
//! file, not in the settings.

mod lex;
mod messages;

use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use super::line_review::{covers, parse_gate, report, scan};
use crate::msg;
use lex::{Language, Line};

/// The description for `comment-language -h`.
pub fn description() -> String {
    msg!(
        "comment_language.help",
        "追跡する Rust・TypeScript・TOML・YAML のコメントと、Rust の失敗の文にある日本語を一覧にする。コードのコメントと開発者だけが読む文は英語で書く。

    comment-language            日本語の行が 1 行でもあれば失敗にする
    comment-language --no-gate  一覧を出すだけで、失敗にしない

失敗の文として読む引数:
- assert!・debug_assert! の 2 番目以降。
- assert_eq!・assert_ne! と、その debug_ で始まる形の 3 番目以降。
- panic!・unreachable!・todo!・unimplemented! のすべて。
- expect・expect_err の引数。
- 比較する値と、文の引数の中の別の呼び出し・配列・ブロックに渡す文字列は読まない。位置を特定できないときも読まない。

読まないもの:
- shell（.sh）と .gitignore のコメント。
- 変数を通して文になる文字列と、テストを飛ばすときの知らせ。
- バッククォートか引用符（\\\"…\\\"・“…”・「…」）の中の文字列と、日本語の見出しへの参照（ファイル名に # と見出しを続けた形）。
- コードの表（EXCLUDED）にあるディレクトリと、src/agents_harness/locales/en/ に訳があるファイルの原文。

出力は、件数の行と、1 行ずつの パス:行 とその行の内容。

終了コード:
    0  日本語の行が無い。--no-gate では行があっても 0
    1  日本語の行がある、または git がファイルの一覧を返さない
    2  引数の誤り、ハーネスのリポジトリでない

詳細は {ref:docs/development.md#コードのコメントは英語だけで書く}。"
    )
}

/// Paths whose comments and messages stay in Japanese, with the reason. A trailing `/` makes the row a directory prefix.
const EXCLUDED: &[(&str, &str)] = &[
    (
        "src/agents_harness/template/",
        "the Japanese seeds, delivered to a repository whose language is Japanese",
    ),
    (
        "crates/agents-harness/tests/fixtures/",
        "copies of past versions, which must not change by a byte",
    ),
];

/// The directory of the delivered files, and under it the directory of their English translations.
const DELIVERED: &str = "src/agents_harness/";
const ENGLISH: &str = "src/agents_harness/locales/en/";

/// Whether the file is not checked: a row of `EXCLUDED`, or a delivered original that has an English translation.
fn excluded(root: &Path, rel: &str) -> bool {
    let listed = EXCLUDED.iter().any(|(path, _)| covers(path, rel));
    let translated = rel
        .strip_prefix(DELIVERED)
        .is_some_and(|rest| !rest.starts_with("locales/") && root.join(ENGLISH).join(rest).is_file());
    listed || translated
}

/// Japanese: kana, kanji and the Japanese comma and full stop.
static JAPANESE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"[\u{3001}\u{3002}\u{3005}\u{3006}\u{3040}-\u{30ff}\u{3400}-\u{4dbf}\u{4e00}-\u{9fff}\u{ff66}-\u{ff9f}]",
    )
    .unwrap()
});

/// What a text cites, in the order applied: backticks first, so that a quotation mark inside them does not open one.
static CITATIONS: LazyLock<[Regex; 5]> = LazyLock::new(|| {
    [
        r"`[^`]*`",
        r#"[A-Za-z0-9_./-]*\.(?:md|rs|toml|ts|sh|json|yml|yaml)#[^\s)）、。`"]+"#,
        r#""[^"]*""#,
        r"“[^”]*”",
        r"「[^「」]*」",
    ]
    .map(|pattern| Regex::new(pattern).unwrap())
});

/// The text with what it cites removed, keeping the newlines so that line numbers do not move. A citation may span the
/// lines of one paragraph.
fn without_citations(text: &str) -> String {
    CITATIONS.iter().fold(text.to_string(), |text, pattern| {
        pattern
            .replace_all(&text, |hit: &regex::Captures| "\n".repeat(hit[0].matches('\n').count()))
            .into_owned()
    })
}

/// The line numbers of one source, in order and each once, that hold Japanese outside a citation: in a comment, or in a
/// message of Rust.
fn find(language: Language, source: &str) -> Vec<usize> {
    let mut found = in_comments(language, source);
    if language == Language::Rust {
        found.extend(in_messages(source));
        found.sort_unstable();
        found.dedup();
    }
    found
}

fn in_messages(source: &str) -> Vec<usize> {
    let mut found = Vec::new();
    if !JAPANESE.is_match(source) {
        return found;
    }
    // Citations are removed only from the literals that hold Japanese at all.
    for literal in messages::literals(source)
        .into_iter()
        .filter(|literal| JAPANESE.is_match(&literal.text))
    {
        for (offset, part) in without_citations(&literal.text).split('\n').enumerate() {
            if JAPANESE.is_match(part) {
                found.push(literal.line + offset);
            }
        }
    }
    found
}

fn in_comments(language: Language, source: &str) -> Vec<usize> {
    let lines = lex::comments(language, source);
    let mut found = Vec::new();
    // A paragraph: full-line comments on consecutive lines, without an empty one. A trailing comment is its own.
    let joins =
        |a: &Line, b: &Line| a.full && b.full && b.line == a.line + 1 && !a.text.is_empty() && !b.text.is_empty();
    for paragraph in lines.chunk_by(joins) {
        let text = paragraph
            .iter()
            .map(|line| line.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let rest = without_citations(&text);
        for (part, line) in rest.split('\n').zip(paragraph) {
            if JAPANESE.is_match(part) {
                found.push(line.line);
            }
        }
    }
    found
}

/// The lines of one tracked file that hold Japanese: the number of each and the line as written, cut to 100 characters.
fn hits_in(rel: &str, source: &str) -> Vec<(usize, String)> {
    let Some(language) = Language::of(rel) else {
        return Vec::new();
    };
    let lines: Vec<&str> = source.split('\n').collect();
    find(language, source)
        .into_iter()
        .map(|number| {
            let written = lines.get(number - 1).map_or("", |line| line.trim());
            (number, written.chars().take(100).collect())
        })
        .collect()
}

const USAGE: &str = "使い方: comment-language [--no-gate]";

pub fn main(args: &[String]) -> i32 {
    let (gate, root) = match super::harness_entry(args, parse_gate, USAGE) {
        Ok(entry) => entry,
        Err(code) => return code,
    };
    let left_out = |rel: &str| Language::of(rel).is_none() || excluded(root, rel);
    let hits = match scan(root, left_out, hits_in) {
        Ok(hits) => hits,
        Err(why) => {
            eprintln!("comment-language: {why}");
            return 1;
        }
    };
    let mut files: Vec<&str> = hits.iter().map(|(rel, _)| rel.as_str()).collect();
    files.dedup();
    let headline = msg!(
        "comment_language.headline",
        "コメントと失敗の文で、日本語の文がある行 {count} 件（ファイル {files}）・{mode}",
        count = hits.len(),
        files = files.len(),
        mode = if gate {
            msg!("comment_language.gate", "1 行でもあれば失敗")
        } else {
            msg!("comment_language.no_gate", "失敗にしない（--no-gate）")
        }
    );
    let rows: Vec<String> = hits
        .iter()
        .map(|(rel, (line, written))| format!("{rel}:{line}  {written}"))
        .collect();
    report(&headline, &rows, gate, || {
        msg!(
            "comment_language.fix",
            "コメントか失敗の文（assert・panic!・expect の引数）に日本語の文が {count} 行ある。コードのコメントと開発者だけが読む文は英語で書く。日本語の文字列を引用するときは、バッククォートか引用符で囲む",
            count = hits.len()
        )
    })
}

/// The decision table of what is reported (which strings are messages is in messages/tests.rs, and the cases that launch the subcommand are in tests/comment_language.rs).
#[cfg(test)]
mod tests {
    use super::*;

    fn rust(source: &str) -> Vec<usize> {
        find(Language::Rust, source)
    }

    /// Failing examples: Japanese sentences in comments, also beside something that may stay.
    #[test]
    fn finds_japanese_prose() {
        let cases: &[(&str, &[usize])] = &[
            ("// 判定はファイルを読まない。", &[1]),
            ("/// Reads.\n///\n/// 読む。", &[3]),
            ("let a = 1; // 後ろ", &[1]),
            ("// English — 日本語", &[1]),
            ("// see docs/a.md#見出し を読む", &[1]),
            ("// `code` と `code`", &[1]),
            ("// \"quoted\" の説明", &[1]),
            ("// 「引用」の外", &[1]),
            ("// A sentence with a Japanese full stop。", &[1]),
            ("// ASCII words and 漢字", &[1]),
        ];
        for (source, want) in cases {
            assert_eq!(rust(source), want.to_vec(), "{source}");
        }
    }

    /// Passing examples: what a comment cites, and Japanese outside comments.
    #[test]
    fn allows_citations() {
        let cases = [
            "// The words are `必須` and `高`.",
            "// The column says \"状態\", and 「理由」 is quoted.",
            "// (→ docs/a.md#見出しの名前 and src/b.toml#節)",
            "// A span that wraps: `harness <名前>\n// -h`.",
            "/// English only.",
            "let a = \"日本語\"; // English",
        ];
        for source in cases {
            assert_eq!(rust(source), Vec::<usize>::new(), "{source}");
        }
    }

    /// Failing examples: a Japanese sentence in a message, on the line that holds it, and one line for a comment and a
    /// message together.
    #[test]
    fn finds_japanese_messages() {
        let cases: &[(&str, &[usize])] = &[
            ("panic!(\"読めない\");", &[1]),
            ("x.expect(\"表を作れる\"); // 後ろ", &[1]),
            ("assert!(\n    a,\n    \"the row is \\\n     読めない\"\n);", &[4]),
            ("assert!(a, \"first\n\nthird 読む\");", &[3]),
            ("panic!(r#\"読む\"#);", &[1]),
            ("// 前\npanic!(\"読む\");", &[1, 2]),
        ];
        for (source, want) in cases {
            assert_eq!(rust(source), want.to_vec(), "{source}");
        }
    }

    /// Passing examples: what a message cites, and Japanese that a test compares.
    #[test]
    fn allows_cited_messages_and_compared_values() {
        let cases = [
            "panic!(\"no `必須` row\");",
            "panic!(\"no \\\"必須\\\" row and no 「高」\");",
            "panic!(r#\"no \"必須\" row\"#);",
            "assert_eq!(\"必須\", a, \"the column\");",
            "assert!(a.contains(\"必須\"), \"{a}\");",
            "x.expect(\"a table\"); let y = \"表\";",
        ];
        for source in cases {
            assert_eq!(rust(source), Vec::<usize>::new(), "{source}");
        }
    }

    /// `-h` names the macros and methods by hand, so each one that is read must be there (a `debug_` form is named by
    /// its base name).
    #[test]
    fn the_help_names_every_macro_and_method() {
        let help = description();
        let macros = messages::MACROS
            .iter()
            .map(|(name, _)| format!("{}!", name.trim_start_matches("debug_")));
        for name in macros.chain(messages::METHODS.iter().map(|name| (*name).to_string())) {
            assert!(help.contains(&name), "{name}: {help}");
        }
    }

    /// A backtick on one paragraph does not cover the next one.
    #[test]
    fn a_citation_does_not_cross_an_empty_comment_line() {
        assert_eq!(rust("// a `b\n//\n// 文` c"), vec![3]);
    }
}
