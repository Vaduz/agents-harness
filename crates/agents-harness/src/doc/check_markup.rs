//! A check that limits the notation in documents to 6 kinds (`harness markup`. →
//! src/agents_harness/docs/documentation.md#使ってよい記法は-6-つ).
//!
//! Three bodies of text are made for the decisions (a version with frontmatter flattened to blank lines, a version with
//! only fences flattened, and a version with both fences and inline code flattened). The reason is in `description`
//! (the description shown by `--help`).
//!
//! This file holds the entry point, the list of rules, the finding (`Issue`), and the application of all the rules to a
//! document. The rest is in the children, one per group of rules.
//!
//! - `blank` — the bodies of text the decisions are applied to (frontmatter, code and bold flattened out).
//! - `heading` — the rules of headings.
//! - `line` — the rules of a line: the form at the start of a line, tables, the notation inside a line and the symbols.

pub(in crate::doc) mod blank;
mod heading;
mod line;

use std::collections::BTreeSet;

use regex::Regex;

use super::common;
use super::report::{self, Collected, Problem};
use crate::config;
use crate::delivery;
use crate::msg;
use crate::pytext;

/// The description shown by `<subcommand> --help`.
pub fn description() -> String {
    msg!(
        "markup.help",
        "文書の記法を 6 つに絞る検査（→ {ref:src/agents_harness/docs/documentation.md#使ってよい記法は-6-つ}）。

    harness markup            追跡済みの .md を全部見る
    harness markup <doc>.md   指定したファイルだけ見る
    harness markup --json     機械可読な形

ハーネスの実行ファイルだけで動く（参照の実在の検査 `harness docs` と同じ理由
→ {ref:src/agents_harness/docs/languages.md#言語ガード}）。

使ってよいのは見出し（`#` / `##` / `###`）・list・numbered list・インラインコード・
コードブロック・リンクの 6 つ。読み手はエージェントなので、表・ディレクトリツリーの AA・
太字・アイコンはトークンを食うだけで効かない。

検査の対象は**追跡済みの .md 全部から `[docs.markup_exempt]` と `[docs.markup_exempt_dirs]` を
引いたもの**。既定を「対象」にしてあるのは、新しい .md を足したときに登録し忘れて黙って
検査から外れるのを防ぐため（参照の実在の検査の `[docs.exempt]` と同じ形）。
`tmp/` は追跡していないので `git ls-files` の時点で入らない。

ファイル単位の除外は、そのファイルの記法の検査を全部落とす。単位のように内容である記号だけを
通したいときは `[docs]` の `markup_allow_symbols` に足す。効くのは記号の規則だけで、
同じファイルの他の規則は残る。

判定を掛ける本文は 3 つ作り分ける。取り違えると誤検出する。

1. frontmatter を空行へ潰す（行番号は保つ）。skill の `SKILL.md` は `---` で囲んだ
   frontmatter を必須で持つので、区切りの `---` を水平線として落としてはいけない。
2. フェンスだけを潰したバージョン（インラインコードは残す）→ 行頭の形の検査に使う。
   インラインコードまで潰すと、折り返しの続き行の先頭にあるコードが空白に化けて
   「行頭の `+`」＝ list の記号に見える。
3. フェンスとインラインコードの両方を潰したバージョン → 見出し・表・行内の記法の検査に使う。
   潰さないと `admin/app/**` が太字に、`<web|admin>` が表に見える。"
    )
}

/// The notations that may be used (shown in the text when a check fails).
fn allowed_markup() -> String {
    msg!(
        "markup.allowed",
        "見出し(#/##/###) / list / numbered list / インラインコード / コードブロック / リンク"
    )
}

/// A regular expression whose `\s` and `\S` are the whitespace of Python (shared by the children).
fn re(pattern: &str) -> Regex {
    Regex::new(&pattern.replace(r"\s", pytext::SPACE).replace(r"\S", pytext::NOT_SPACE)).unwrap()
}

/// One finding (`from` is added by the caller).
#[derive(Clone, Debug, PartialEq)]
pub struct Issue {
    pub rule: &'static str,
    pub line: usize,
    pub message: String,
}

fn issue(rule: &'static str, line: usize, message: impl Into<String>) -> Issue {
    Issue {
        rule,
        line,
        message: message.into(),
    }
}

/// Checks one document. `text` is the whole file. `allowed` is the characters excluded from the symbol rule.
fn lint_markup(text: &str, allowed: &BTreeSet<char>) -> Vec<Issue> {
    let split: Vec<String> = common::universal_newlines(text)
        .split('\n')
        .map(str::to_string)
        .collect();
    let lines = blank::blank_frontmatter(&split);
    let fenceless = blank::blank_fences(&lines);
    let stripped = blank::strip_code(&lines);
    let mut issues = heading::heading_issues(&stripped);
    for (index, line) in fenceless.iter().enumerate() {
        issues.extend(line::line_start_issues(line, index + 1));
    }
    for (index, line) in stripped.iter().enumerate() {
        issues.extend(line::table_issues(line, index + 1));
        issues.extend(line::inline_issues(line, index + 1, allowed));
    }
    issues.sort_by_key(|row| row.line);
    issues
}

/// Selects the .md files to check (matching of exemptions is `common::not_exempt`).
pub fn markup_targets(tracked: Vec<String>, exempt: &[String], exempt_dirs: &[String]) -> Vec<String> {
    let keep = common::not_exempt(exempt, exempt_dirs);
    let mut targets: Vec<String> = tracked.into_iter().filter(|path| keep(path)).collect();
    targets.sort();
    targets
}

/// The tracked .md files that are not in the exemption tables, before the delivered files are removed: the one place that
/// chooses the targets of the check. `collect_targets` (so `harness markup`) and T06 of doctor both read it, so that the number
/// T06 shows is the number the check looks at. A name that is not UTF-8 is left out and counted
/// (`common::unreadable_note`), as in the check. `values` is `common::settings()`. None if the listing did not end in time (the
/// check then sees no target, as for any other failure of the listing; T06 tells it apart).
pub fn listed_targets(values: &[(String, crate::config::value::Value)]) -> Option<Vec<String>> {
    let exempt = common::table_keys(values, "MARKUP_EXEMPT");
    let exempt_dirs = common::table_keys(values, "MARKUP_EXEMPT_DIRS");
    common::tracked_markdown_or_timed_out().map(|tracked| markup_targets(tracked, &exempt, &exempt_dirs))
}

/// Splits `markup_allow_symbols` of `[docs]` into single characters (`["℃°"]` and `["℃", "°"]` are treated the same).
fn allowed_symbols(values: &[(String, crate::config::value::Value)]) -> BTreeSet<char> {
    config::typed::texts(values, "MARKUP_ALLOW_SYMBOLS")
        .iter()
        .flat_map(|entry| entry.chars())
        .collect()
}

/// Runs the check. If `targets` is empty, all tracked .md files (minus the exemption table and the delivered files).
/// The root is `config::repo_root::root()` (the config and `git ls-files` are also read from the same root).
pub fn collect_targets(targets: &[String]) -> Collected {
    common::reset();
    let values = common::settings();
    let exempt = common::table_keys(&values, "MARKUP_EXEMPT");
    let exempt_dirs = common::table_keys(&values, "MARKUP_EXEMPT_DIRS");
    let allowed = allowed_symbols(&values);
    let targets = if targets.is_empty() {
        delivery::tree::not_delivered(listed_targets(&values).unwrap_or_default())
    } else {
        targets.to_vec()
    };
    let root = common::root();
    let mut problems = Vec::new();
    for rel in &targets {
        let Some(text) = common::read_text(&root.join(rel)) else {
            continue;
        };
        for row in lint_markup(&text, &allowed) {
            problems.push(Problem {
                from: rel.clone(),
                rule: row.rule,
                line: row.line,
                message: row.message,
            });
        }
    }
    Collected {
        docs: targets.len(),
        skipped: exempt.len() + exempt_dirs.len(),
        problems,
        ..Collected::default()
    }
}

/// A check with no arguments (the same range as `harness markup`). Does not look at `[docs] enabled` (the caller looks
/// at it). Used by T06 of doctor.
pub fn collect() -> Collected {
    collect_targets(&[])
}

pub fn main(args: &[String]) -> i32 {
    if let Some(code) = crate::args::refuse_unknown_flag("markup", args) {
        return code;
    }
    let targets = report::named(args);
    let as_json = report::has_flag(args, "--json");
    let values = common::settings();
    if !config::typed::truthy(&values, "ENABLED") {
        println!(
            "{}",
            msg!("markup.disabled", "[docs] enabled = false なので記法の検査を回さない")
        );
        return 0;
    }
    let collected = collect_targets(&targets);
    report::print(&collected, as_json, || {
        msg!(
            "markup.guide",
            "使ってよい記法は {allowed} だけ。\n\
             \x20 ・表とディレクトリツリーは list に落とす（ネストで階層を表す）\n\
             \x20 ・強調は見出し・list・インラインコードで持たせる\n\
             \x20 ・対象から外すなら [docs.markup_exempt] に理由つきで足す\n\
             \x20 ・単位のように内容である記号は [docs] の markup_allow_symbols に足す\n\
             \x20   （外れるのは記号の規則だけで、そのファイルの他の規則は残る）",
            allowed = allowed_markup()
        )
    })
}

/// The decision table (a set of functions). The set that launches the checker in a temporary repository (how targets
/// are selected, and the config) is held by tests/doc_markup.rs.
#[cfg(test)]
mod tests {
    use super::*;

    /// The list of rules (the decision table checks coverage).
    const RULES: &[&str] = &[
        "heading-start",
        "heading-depth",
        "heading-skip",
        "heading-top-level",
        "bold",
        "italic",
        "strikethrough",
        "table",
        "blockquote",
        "list-marker",
        "thematic-break",
        "image",
        "html",
        "symbol",
    ];

    /// A base with two headings. Used to try the other rules without involving `heading-top-level`.
    fn two_sections(body: &str) -> String {
        format!("# 節 1\n\n{body}\n\n# 節 2\n\n本文。\n")
    }

    fn rules(text: &str) -> Vec<&'static str> {
        lint_markup(text, &BTreeSet::new())
            .into_iter()
            .map(|row| row.rule)
            .collect()
    }

    /// For each of the 14 rules, places one example that only that rule matches and one example that it does not match.
    #[test]
    fn each_rule_has_a_failing_and_a_passing_example() {
        let cases: Vec<(&str, String, String)> = vec![
            ("heading-start", "## 節\n\n本文。\n".into(), "# 節\n\n本文。\n".into()),
            (
                "heading-depth",
                "# 節\n\n#### 深すぎる見出し\n\n本文。\n".into(),
                "# 節 1\n\n## 小\n\n### 細\n\n# 節 2\n\n本文。\n".into(),
            ),
            (
                "heading-skip",
                "# 節 1\n\n### 細\n\n# 節 2\n\n本文。\n".into(),
                "# 節 1\n\n## 小\n\n### 細\n\n# 節 2\n\n本文。\n".into(),
            ),
            (
                "heading-top-level",
                "# タイトル\n\n## 節\n\n本文。\n".into(),
                "# 節 1\n\n## 小\n\n# 節 2\n\n本文。\n".into(),
            ),
            (
                "bold",
                two_sections("強調は **ここ** の形にしない。"),
                two_sections("強調は `コード` と見出しで持たせる。"),
            ),
            (
                "italic",
                two_sections("*斜体* は使わない。"),
                two_sections("glob は `admin/app/**` と書く。"),
            ),
            (
                "strikethrough",
                two_sections("~~取り消した決定~~ は残さない。"),
                two_sections("この決定は 2026-09-19 に取り消した。"),
            ),
            (
                "table",
                two_sections("| 名前 | 役割 |"),
                two_sections("- 名前 — 役割。"),
            ),
            (
                "blockquote",
                two_sections("> 引用ブロック。"),
                two_sections("- 引用したい文は list にする。"),
            ),
            ("list-marker", two_sections("* 項目。"), two_sections("- 項目。")),
            (
                "thematic-break",
                two_sections("---"),
                "# 節 1\n\n本文。\n\n# 節 2\n\n本文。\n".into(),
            ),
            ("image", two_sections("![図](./a.png)"), two_sections("[図](./a.png)")),
            (
                "html",
                two_sections("改行は <br> で入れない。"),
                two_sections("改行は list で表す。"),
            ),
            (
                "symbol",
                two_sections("✓ 済み。"),
                two_sections("設定 → 検査 → commit の順。"),
            ),
        ];
        for (rule, bad, good) in &cases {
            assert_eq!(
                rules(bad),
                vec![*rule],
                "the failing example does not report only {rule}: {bad:?}"
            );
            assert!(
                rules(good).is_empty(),
                "a passing example failed ({rule}): {:?}",
                rules(good)
            );
        }
        let covered: BTreeSet<&str> = cases.iter().map(|(rule, _, _)| *rule).collect();
        let all: BTreeSet<&str> = RULES.iter().copied().collect();
        assert_eq!(
            covered, all,
            "the rule lists of the decision table and the checker differ"
        );
    }

    /// Forms that must not be falsely detected.
    #[test]
    fn no_false_positives() {
        let cases = [
            (
                "the --- that delimits frontmatter is not a horizontal rule",
                "---\nname: sample\ndescription: 説明。\n---\n\n# 節\n\n本文。\n",
            ),
            (
                "inline code at the start of a wrapped continuation line is not a list marker",
                "# 節\n\n設定は\n`og_image_path=NULL` + 追記 の形で書く。\n",
            ),
            (
                "<web|admin> inside inline code is neither a table nor HTML",
                "# 節\n\n対象は `<web|admin>` のどちらか。\n",
            ),
            (
                "the inside of a code block is not checked",
                "# 節\n\n```js\n/** JSDoc の ** と | と <br> と ✓ */\n| a | b |\n```\n\n本文。\n",
            ),
            (
                "links, inline code and numbered lists are allowed",
                "# 節\n\n1. [ADR 0001](./a.md#決定) を読む。\n2. `scripts/x.py` を回す。\n",
            ),
        ];
        for (label, text) in cases {
            assert!(rules(text).is_empty(), "false positive: {label}: {:?}", rules(text));
        }
    }

    /// For a bold that spans lines, flags the `**` that cannot be caught as a pair on each of the 2 lines on its own.
    #[test]
    fn cross_line_bold() {
        assert_eq!(rules("# 節\n\n**強調の始まり\n終わり** の形。\n"), vec!["bold", "bold"]);
    }

    /// The forms of line breaks (`\r\n` and `\r`) are read the same as `\n`.
    #[test]
    fn newline_forms() {
        assert_eq!(rules("# 節\r\n\r\n| a |\r\n"), vec!["table"]);
        assert_eq!(rules("# 節\r\r| a |\r"), vec!["table"]);
    }
}
