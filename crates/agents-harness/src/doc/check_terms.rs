//! A check that stops the old terms in documents (`harness terms`. →
//! src/agents_harness/docs/documentation.md#用語の正本は-termsmd-に置く).
//!
//! The list of words is read from the bundled `src/agents_harness/docs/terms.md#用語` (there is no second copy, such as a toml). The reader of
//! the file is `list::parse_terms`, and the form it reads is fixed by the file itself (the item of the list under the section
//! of the terms: the word to use, then `使わない` / `派生でも検査` in the nested list). What the check looks at is only prose:
//! the frontmatter, the code blocks, and the inline code are blanked out by the same functions as the markup check
//! (`blank_frontmatter` and `strip_code` of `check_markup::blank`), so the line numbers are kept. A word is matched as
//! a complete substring of the line, so a word that is part of another word (`上げ` of `立ち上げ`) is not put in the list
//! of the words not to use.
//!
//! This file holds the entry point, the path of the list and the names of the rules. The rest is in the children.
//!
//! - `list` — reading the list of the terms and the problems of its form.
//! - `prose` — the words to look for and the match against prose.
//! - `targets` — how the files to check are chosen.

mod list;
mod prose;
mod targets;

use std::collections::BTreeSet;

use super::common;
use super::report::{self, Collected, Problem};
use crate::config;
use crate::data;
use crate::msg;

/// The path of the list of the terms in the repository (the bundled copy is this path without `data::PACKAGE_PREFIX`).
const TERMS_PATH: &str = "src/agents_harness/docs/terms.md";

/// The rule name of a finding in a document.
const RULE_TERM: &str = "term";
/// The rule name of a finding in the list of the terms itself (a form that cannot be read).
const RULE_LIST: &str = "terms-list";

/// The description shown by `<subcommand> --help`.
pub fn description() -> String {
    msg!(
        "terms.help",
        "文書の旧語を止める検査（→ {ref:src/agents_harness/docs/documentation.md#用語の正本は-termsmd-に置く}）。

    harness terms                追跡済みの .md を全部見る
    harness terms <doc>.md...    指定したファイルだけ見る
    harness terms --staged       commit に入る .md だけ見る
    harness terms --json         機械可読な形

ハーネスの実行ファイルだけで動く（参照の実在の検査 `harness docs` と同じ理由
→ {ref:src/agents_harness/docs/languages.md#言語ガード}）。

語の一覧は、同梱した用語の正本（→ {ref:src/agents_harness/docs/terms.md#用語}）の「用語」の list から読む。
別の写しは持たない。各項目の「使わない」の語が散文に出たら、使う語を添えて落とす。

見るのは散文だけ。frontmatter・コードブロック・インラインコードの中は見ない（記法の検査 `harness markup`
と同じ区切り）。語は行の完全な部分文字列として照合する。別の語に含まれる語は使わない語に入れない
（`上げ` は `立ち上げ` に含まれるので入れない）。

見る語は、ハーネスのリポジトリでは「使わない」の全部。派生リポジトリでは「派生でも検査」の語だけ
（ハーネスの意味に限る語。派生で別の意味を持ちうる語は見ない）。

検査の対象は次の3通り。

1. 引数も `--staged` も無い: **追跡済みの .md 全部から `[docs.exempt]`・`[docs.exempt_dirs]`・
   `[docs.terms_exempt_dirs]` と届けたファイルを引いたもの**。人間向けの文書（`[docs.markup_exempt]` に
   ある文書）も見る。除外は記法のためのもので、用語は人間向けの文書で最も効く。
2. 引数: 名指しした .md だけ。除外の表は通さない（名指しは意図）。
3. `--staged`: commit に入る .md（追加・変更・改名）のうち、1 の対象に入るもの。commit 前の検査の
   steps には `harness terms --staged` を書く（steps のコマンドはそのまま shell で起動され、
   ファイル名を渡す置換が無い）。commit に入る .md が無ければ何も見ずに通る。派生に残る旧語で、
   その旧語に触れない commit（自動のバージョンアップの commit を含む）を止めないための形。

語を外すのは `[docs.terms_exempt]`（語 → 理由）。**理由を書かないと足せない**（理由が空の宣言は
宣言と見なさず、その語は検査する）。履歴として旧語を持つ文書（決定の記録など）は
`[docs.terms_exempt_dirs]`（末尾 `/` 付きの接頭辞 → 理由）で外す。

止める側にした。切り替えのキーは持たない（`[docs] enabled = false` は文書の検査全部に効く）。"
    )
}

/// The text of the list of the terms: the bundled `src/agents_harness/docs/terms.md#用語`. None if it is not bundled.
fn bundled_terms() -> Option<String> {
    TERMS_PATH
        .strip_prefix(data::PACKAGE_PREFIX)
        .and_then(data::get)
        .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
}

/// Runs the check. `terms` is the text of the list of the terms (None if it is not bundled).
fn collect_with(terms: Option<&str>, select: &targets::Select) -> Collected {
    common::reset();
    let values = common::settings();
    let root = common::root();
    let mut collected = Collected::default();
    let Some(terms) = terms else {
        collected.problems.push(Problem {
            from: TERMS_PATH.to_string(),
            rule: RULE_LIST,
            line: 1,
            message: msg!(
                "terms.list.missing",
                "用語の一覧が同梱されていない。この実行ファイルは語を 1 つも見られない"
            ),
        });
        return collected;
    };
    let (items, list_problems) = list::parse_terms(terms);
    for found in list_problems {
        collected.problems.push(Problem {
            from: TERMS_PATH.to_string(),
            rule: RULE_LIST,
            line: found.line,
            message: found.message,
        });
    }
    let harness = config::repo_root::declares_harness(root);
    let (declared, empty) = prose::exempt_words(&values);
    for word in empty {
        collected.notes.push(msg!(
            "terms.empty_reason",
            "[docs.terms_exempt] の「{word}」は理由が空なので宣言と見なさない（この語は検査する）",
            word = word
        ));
    }
    let words: Vec<prose::Watched> = prose::watched_words(&items, harness)
        .into_iter()
        .filter(|word| !declared.contains(&word.banned))
        .collect();
    let dirs = common::table_keys(&values, "TERMS_EXEMPT_DIRS");
    collected.skipped = declared.len() + dirs.len();
    let targets = match select {
        targets::Select::All => targets::terms_targets(&values),
        targets::Select::Named(named) => named.clone(),
        targets::Select::Staged => match targets::staged_markdown(root) {
            None => {
                collected.notes.push(msg!(
                    "terms.no_index",
                    "git の index を読めないので、commit に入る .md を見ていない"
                ));
                Vec::new()
            }
            Some(staged) => {
                let all: BTreeSet<String> = targets::terms_targets(&values).into_iter().collect();
                let picked: Vec<String> = staged.into_iter().filter(|path| all.contains(path)).collect();
                if picked.is_empty() {
                    collected.notes.push(msg!(
                        "terms.nothing_staged",
                        "commit に入る .md が無い（検査の対象になる .md が commit に入っていない）ので、何も見ない"
                    ));
                }
                picked
            }
        },
    };
    collected.docs = targets.len();
    for rel in &targets {
        let Some(text) = common::read_text(&root.join(rel)) else {
            continue;
        };
        for found in prose::lint_terms(&text, &words) {
            collected.problems.push(Problem {
                from: rel.clone(),
                rule: RULE_TERM,
                line: found.line,
                message: prose::found_message(&found),
            });
        }
    }
    collected
}

pub fn main(args: &[String]) -> i32 {
    if let Some(code) = crate::args::refuse_unknown_flag("terms", args) {
        return code;
    }
    let named = report::named(args);
    let as_json = report::has_flag(args, "--json");
    let staged = report::has_flag(args, "--staged");
    if staged && !named.is_empty() {
        eprintln!(
            "{}",
            msg!(
                "terms.staged_and_named",
                "--staged とファイルの名指しは同時に使えない（--staged は commit に入る .md、名指しは指定した .md を見る）"
            )
        );
        return 2;
    }
    let values = common::settings();
    if !config::typed::truthy(&values, "ENABLED") {
        println!(
            "{}",
            msg!("terms.disabled", "[docs] enabled = false なので用語の検査を回さない")
        );
        return 0;
    }
    let select = if staged {
        targets::Select::Staged
    } else if named.is_empty() {
        targets::Select::All
    } else {
        targets::Select::Named(named)
    };
    let collected = collect_with(bundled_terms().as_deref(), &select);
    report::print(&collected, as_json, || {
        msg!(
            "terms.guide",
            "使う語の一覧は {ref:src/agents_harness/docs/terms.md#用語}。\n\
             \x20 ・旧語を使う語に書き直す（引用や履歴として残す語はインラインコードに入れる）\n\
             \x20 ・語そのものを外すなら [docs.terms_exempt] に理由つきで足す\n\
             \x20 ・履歴として旧語を持つ文書は [docs.terms_exempt_dirs] に理由つきで足す"
        )
    })
}
