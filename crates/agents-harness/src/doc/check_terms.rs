//! A check that stops the old terms in documents (`harness terms`. →
//! src/agents_harness/docs/documentation.md#用語の定義は-termsmd-に置く).
//!
//! The list of words is read from the bundled `src/agents_harness/docs/terms.md#用語` (there is no second copy, such as a toml). The reader of
//! the file is `list::parse_terms`, and the form it reads is fixed by the file itself (the item of the list under the section
//! of the terms: the word to use, then `使わない` / `派生でもチェック` in the nested list). What the check looks at is only prose:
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
use crate::doc::exemptions;
use crate::msg;
use crate::named_paths;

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
        "文書に古い用語が無いかをチェックし、あれば使う語を示して終了コード 1 で終わる。

    harness terms              追跡している .md をすべてチェックする
    harness terms <doc>.md...  指定したファイルをチェックする
    harness terms --staged     commit に入る .md をチェックする
    harness terms --json       問題の一覧を JSON で出力する

チェックする語:
- ハーネスに含まれる用語の一覧（{ref:src/agents_harness/docs/terms.md#用語}）の「使わない」の語。
- ハーネスを入れたリポジトリでは、そのうち「派生でもチェック」の語だけ。
- 本文の行に、その語が含まれていれば問題にする。コードブロック、インラインコード、frontmatter の中は見ない。

対象:
- ファイルを指定しないときは、追跡している .md から、[docs.exempt]・[docs.exempt_dirs]・[docs.terms_exempt_dirs] に書いたファイルと、ハーネスが配ったファイルを除く。記法のチェックから外した文書もチェックする。
- 指定したファイルは除外しない。
- --staged は、commit に入る .md（追加・変更・改名）のうち、上の対象に入るもの。無ければ成功する。commit 前のチェックでは、[git.pre_commit] steps に `harness terms --staged` を書く。

語や文書を除外する:
- 語は [docs.terms_exempt] に「語 = 理由」で追加する。
- 経緯として古い語を含む文書は、[docs.terms_exempt_dirs] に「ディレクトリ/ = 理由」で追加する。
- 除外の表の項目は、理由が空なら適用しない。表と項目を 1 行で示す。
- [docs] enabled = false なら何もチェックしない。

指定したパスが、ディレクトリを指すシンボリックリンクかサブモジュールのときは、読まずに除き、指摘にしない。

終了コード:
    0  問題が無い
    1  問題がある、または指定したファイルを読み取れない
    2  知らないフラグ、または --staged とファイル名の同時指定

詳しくは {ref:src/agents_harness/docs/documentation.md#用語の定義は-termsmd-に置く} を参照。"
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
                "用語の一覧が実行ファイルに含まれていないので、語をチェックできない"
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
    let declared: BTreeSet<String> = exemptions::keys(&values, "TERMS_EXEMPT").into_iter().collect();
    let tables = ["TERMS_EXEMPT", "TERMS_EXEMPT_DIRS"];
    collected.notes = exemptions::notes(&values, &[exemptions::LEFT_OUT, tables].concat());
    let words: Vec<prose::Watched> = prose::watched_words(&items, harness)
        .into_iter()
        .filter(|word| !declared.contains(&word.banned))
        .collect();
    let dirs = exemptions::keys(&values, "TERMS_EXEMPT_DIRS");
    collected.skipped = declared.len() + dirs.len();
    let targets = match select {
        targets::Select::All => targets::terms_targets(&values),
        targets::Select::Named(named) => named_paths::with_text(root, named),
        targets::Select::Staged => match targets::staged_markdown(root) {
            None => {
                collected.notes.push(msg!(
                    "terms.no_index",
                    "git の index を読み取れないので、commit に入る .md をチェックしていない"
                ));
                Vec::new()
            }
            Some(staged) => {
                let all: BTreeSet<String> = targets::terms_targets(&values).into_iter().collect();
                let picked: Vec<String> = staged.into_iter().filter(|path| all.contains(path)).collect();
                if picked.is_empty() {
                    collected.notes.push(msg!(
                        "terms.nothing_staged",
                        "commit に入る .md にチェックの対象が無いので、何もチェックしない"
                    ));
                }
                picked
            }
        },
    };
    collected.docs = targets.len();
    for rel in &targets {
        let Some(text) = common::read_text(&root.join(rel)) else {
            // A tracked file that is gone from the working tree stays skipped; a named one is not a pass.
            if matches!(select, targets::Select::Named(_)) {
                collected.problems.push(report::unreadable(rel));
            }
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
    if let Some(code) = crate::args::refuse_args("terms", args) {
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
                "--staged とファイル名は同時に指定できない（--staged は commit に入る .md を、ファイル名はそのファイルをチェックする）"
            )
        );
        return 2;
    }
    let values = common::settings();
    if !config::typed::truthy(&values, "ENABLED") {
        println!(
            "{}",
            msg!(
                "terms.disabled",
                "[docs] enabled = false なので、用語のチェックを実行しない"
            )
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
            "使う語の一覧は {ref:src/agents_harness/docs/terms.md#用語}。\n  ・古い語は使う語に書き直す。引用や経緯として残す語は、インラインコードにする\n  ・その語をチェックしないようにするには、理由を添えて [docs.terms_exempt] に追加する\n  ・経緯として古い語を含む文書は、理由を添えて [docs.terms_exempt_dirs] に追加する"
        )
    })
}
