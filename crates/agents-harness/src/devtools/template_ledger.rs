//! template-ledger (→ docs/adr/0003-bundle-template-seeds-in-harness.md#決定). Builds the ledger that
//! bundles the template's seeds (src/agents_harness/harness-template.toml) and verifies that it does not disagree with
//! the bundle. How the ledger and the bundle are read, and how a mismatch is judged, belong to
//! `delivery::template_ledger`; this module only reads from the working tree and git and writes. The decision table is
//! crates/agents-harness/tests/template_ledger.rs.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use super::seed_links;
use crate::config::{self, value::Value};
use crate::data::{self, PACKAGE_DIR as PACKAGE};
use crate::delivery::template_ledger::ledger::{self, Ledger, Rows};
use crate::delivery::template_ledger::problems::{self, Bundled};
use crate::delivery::{self, template_ledger};
use crate::i18n::{Lang, sections};
use crate::msg;

/// The description for `template-ledger -h`.
pub fn description() -> String {
    msg!(
        "template_ledger.help",
        "テンプレートの seed のマニフェストを同梱の内容に合わせて書き、食い違いを確認する。

    src/agents_harness/bin/bootstrap template-ledger            マニフェストの [history.<言語>] を、同梱の今の内容に合わせる
    src/agents_harness/bin/bootstrap template-ledger --check    食い違いと、seed のリンク切れと、目次の不足を出す（書かない）

対象:
- マニフェストは src/agents_harness/harness-template.toml。単位（[[unit]]）と、言語ごとの過去の内容の blob の名前（[history.<言語>]）を持つ。
- seed は src/agents_harness/template/ の下に、派生リポジトリでのパスに .seed を付けた名前で置く。訳は src/agents_harness/locales/<言語>/template/ に置く。
- 同梱に数えるのは git が追跡するファイルだけなので、書いたファイルは git add してから実行する。

引数の無い実行は、今の内容の blob の名前を [history.<言語>] の先頭に追加し、同梱に無いパスの行を外す。ほかの表とコメントは変えない。[history.<言語>] はマニフェストの最後の表に置く。

--check と、引数の無い実行の書いた後のチェック:
- 単位・同梱・[history.<言語>] が合う。単位が 1 つも無いマニフェストはエラーにする。
- seed のディレクトリにあるファイルの名前に .seed が付いている。
- 原文と、seed の訳がある言語ごとに、init の直後の clone を作り、seed のリンク先と見出しがある。
- 目次の seed が、配布する文書の # の見出しをすべて指している（## より下は指さなくてよい）。

出力は、リンクと見出しの数、追加した行と外した行、問題の一覧、まとめの 1 行。

終了コード:
    0  合っている
    1  食い違いがある。マニフェストを読めない、書けない
    2  引数の誤り、ハーネスのリポジトリでない

詳細は {ref:docs/development.md#seed-を直す}。"
    )
}

const USAGE: &str = "使い方: template-ledger [--check]";

enum Mode {
    Update,
    Check,
}

fn parse(args: &[String]) -> Option<Mode> {
    match args {
        [] => Some(Mode::Update),
        [flag] if flag == "--check" => Some(Mode::Check),
        _ => None,
    }
}

pub fn main(args: &[String]) -> i32 {
    let (mode, root) = match super::harness_entry(args, parse, USAGE) {
        Ok(entry) => entry,
        Err(code) => return code,
    };
    let path = root.join(PACKAGE).join(ledger::LEDGER);
    let shown = format!("{PACKAGE}/{}", ledger::LEDGER);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) => {
            eprintln!("{shown} が読めない: {err}");
            return 1;
        }
    };
    let table = match ledger::parse_ledger(&text) {
        Ok(table) => table,
        Err(why) => {
            eprintln!("{shown} が読めない: {why}");
            return 1;
        }
    };
    let done = match mode {
        Mode::Check => check(root, &table),
        Mode::Update => update(root, &path, &text, &table),
    };
    done.unwrap_or_else(|why| {
        eprintln!("template-ledger: {why}");
        1
    })
}

/// Files inside the package that git tracks (paths inside the package; in git's order).
fn tracked(root: &Path) -> Result<Vec<String>, String> {
    let listed = super::all_tracked(root, &[PACKAGE]).ok_or("git ls-files が失敗した")?;
    let prefix = format!("{PACKAGE}/");
    Ok(listed
        .iter()
        .filter_map(|rel| rel.strip_prefix(&prefix).map(str::to_string))
        .collect())
}

/// Whether the path is under a bundle location (the original's `template/` and a translation's
/// `locales/<language>/template/`).
fn in_template_place(stored: &str) -> bool {
    let place = format!("{}/", template_ledger::DIR);
    stored.starts_with(&place) || sections::strip_locale(stored).is_some_and(|(_, rest)| rest.starts_with(&place))
}

/// For each language, the (derived-repository path, blob name of the current contents) of the bundle (files in the
/// bundle locations that git tracks), and the files whose names carry no marker (paths inside the package). The
/// original's language is always placed first, and the rest are sorted by path.
fn bundled(root: &Path) -> Result<(Bundled, Vec<String>), String> {
    let mut files: Bundled = vec![(template_ledger::ORIGINAL, Vec::new())];
    let mut stray = Vec::new();
    for stored in tracked(root)?.iter().filter(|stored| in_template_place(stored)) {
        let Some((lang, derived)) = template_ledger::stored_lang_path(stored) else {
            stray.push(stored.clone());
            continue;
        };
        let path = root.join(PACKAGE).join(stored);
        let data = fs::read(&path).map_err(|err| format!("{PACKAGE}/{stored} が読めない: {err}"))?;
        let row = (derived.to_string(), template_ledger::blob_of(&data));
        match files.iter_mut().find(|(each, _)| *each == lang) {
            Some((_, list)) => list.push(row),
            None => files.push((lang, vec![row])),
        }
    }
    for (_, list) in &mut files {
        list.sort();
    }
    stray.sort();
    Ok((files, stray))
}

/// The bundle counts (the number for the original and the number for translations).
fn counts(files: &Bundled) -> (usize, usize) {
    let original = problems::bundled_in(files, template_ledger::ORIGINAL).len();
    let all: usize = files.iter().map(|(_, list)| list.len()).sum();
    (original, all - original)
}

/// In the derived-repository clone built for each language (`seed_links`), lists the mismatches in the seeds' links
/// and the places where the seed's index does not cover the headings of the delivered documents
/// (→ docs/decisions/template.md#seed-の目次は届ける文書の見出しを網羅する).
/// The languages checked are the original's language and any language with at least one seed translation. The clone is
/// built from the working tree (so that a commit that fixes only the headings of delivered documents runs correctly
/// without a rebuild). The index file and the heading depth are the defaults of the derived repository's `[docs]` (both
/// distributed config templates leave them at the default).
fn tree_problems(root: &Path, files: &Bundled) -> Result<Vec<String>, String> {
    let package = root.join(PACKAGE);
    let tracked = tracked(root)?;
    let delivery_path = package.join(delivery::list::LEDGER);
    let deliver = if delivery_path.is_file() {
        let text = fs::read_to_string(&delivery_path)
            .map_err(|err| format!("{PACKAGE}/{} が読めない: {err}", delivery::list::LEDGER))?;
        delivery::list::parse_ledger(&text)
            .map_err(|why| format!("{PACKAGE}/{} が読めない: {why}", delivery::list::LEDGER))?
            .deliver
    } else {
        Vec::new()
    };
    let read = |stored: &str| fs::read_to_string(package.join(stored)).unwrap_or_default();
    let docs_roots: Vec<String> = deliver
        .iter()
        .filter(|(from, _)| from == seed_links::DOCS_FROM)
        .map(|(_, to)| to.clone())
        .collect();
    let docs_defaults: Vec<(String, Value)> = config::defaults::defaults("docs")
        .into_iter()
        .map(|(key, value)| (key.to_string(), value))
        .collect();
    let index = config::typed::text(&docs_defaults, "INDEX");
    let mut found = Vec::new();
    for (lang, _) in files
        .iter()
        .filter(|(lang, list)| *lang == template_ledger::ORIGINAL || !list.is_empty())
    {
        let lang = *lang;
        let translated = |stored: &str| -> String {
            let path = sections::translated_path(lang, stored);
            if lang != template_ledger::ORIGINAL && package.join(&path).is_file() {
                read(&path)
            } else {
                read(stored)
            }
        };
        let mut tree = BTreeMap::new();
        for (from, to) in &deliver {
            for stored in tracked
                .iter()
                .filter(|stored| delivery::list::is_delivered_from(from, stored))
            {
                let derived = format!("{to}{}", &stored[from.len()..]);
                let body = if derived.ends_with(".md") {
                    translated(stored)
                } else {
                    String::new()
                };
                tree.insert(derived, body);
            }
        }
        let has = problems::bundled_in(files, lang);
        let mut seeds = Vec::new();
        for (rel, _) in problems::bundled_in(files, template_ledger::ORIGINAL) {
            let stored = template_ledger::stored_path(rel);
            let body = if lang != template_ledger::ORIGINAL && has.iter().any(|(other, _)| other == rel) {
                read(&sections::translated_path(lang, &stored))
            } else {
                read(&stored)
            };
            tree.insert(rel.clone(), body);
            seeds.push(rel.clone());
        }
        let (problems, count) = seed_links::problems(lang.code(), &tree, &seeds);
        println!("seed のリンク（{}）: {count} 個をチェックした", lang.code());
        found.extend(problems);
        if let Some((problems, count)) = seed_links::index_problems(lang.code(), &tree, &index, &docs_roots) {
            println!("seed の目次（{}）: 見出し {count} 個をチェックした", lang.code());
            found.extend(problems);
        }
    }
    Ok(found)
}

/// Lists the mismatches and returns the exit code. `files` is the bundle (per language).
fn report(found: &[String], table: &Ledger, files: &Bundled) -> i32 {
    for problem in found {
        println!("✗ {problem}");
    }
    let (original, translations) = counts(files);
    if found.is_empty() {
        let translated = if translations == 0 {
            String::new()
        } else {
            format!("・訳 {translations} 個")
        };
        println!(
            "template-ledger: マニフェストと同梱は合っている（単位 {} 個・同梱 {original} 個{translated}）",
            table.units.len()
        );
        0
    } else {
        println!("template-ledger: 食い違い {} 件", found.len());
        1
    }
}

fn stray_problems(stray: &[String]) -> Vec<String> {
    stray
        .iter()
        .map(|rel| {
            format!(
                "{rel}: 名前に {suffix} が付いていない（同梱のディレクトリには {suffix} が付いた名前だけを置く）",
                suffix = template_ledger::SUFFIX
            )
        })
        .collect()
}

fn check(root: &Path, table: &Ledger) -> Result<i32, String> {
    let (files, stray) = bundled(root)?;
    let mut found = stray_problems(&stray);
    found.extend(problems::problems(table, &files));
    found.extend(tree_problems(root, &files)?);
    Ok(report(&found, table, &files))
}

fn short(blob: &str) -> &str {
    blob.get(..12).unwrap_or(blob)
}

/// The path to print (for a translation, the language is added).
fn label(lang: Lang, rel: &str) -> String {
    if lang == template_ledger::ORIGINAL {
        rel.to_string()
    } else {
        format!("{rel}（{} の訳）", lang.code())
    }
}

fn update(root: &Path, path: &Path, text: &str, table: &Ledger) -> Result<i32, String> {
    let (files, stray) = bundled(root)?;
    let mut history: Vec<(Lang, Rows)> = Vec::new();
    for (lang, list) in &files {
        let old_rows = table.rows(*lang);
        let mut rows = Vec::new();
        for (rel, blob) in list {
            let old: &[String] = old_rows
                .iter()
                .find(|(other, _)| other == rel)
                .map_or(&[], |(_, blobs)| blobs.as_slice());
            if old.first() != Some(blob) {
                println!("先頭に追加した: {}（{}）", label(*lang, rel), short(blob));
            }
            let mut blobs = vec![blob.clone()];
            blobs.extend(old.iter().filter(|other| *other != blob).cloned());
            rows.push((rel.clone(), blobs));
        }
        history.push((*lang, rows));
    }
    for (lang, rows) in &table.history {
        let list = problems::bundled_in(&files, *lang);
        for (rel, _) in rows {
            if !list.iter().any(|(other, _)| other == rel) {
                println!("外した: {}（同梱に無い）", label(*lang, rel));
            }
        }
    }
    let rewritten = ledger::rewrite_history(text, &history)?;
    if rewritten != text {
        fs::write(path, &rewritten).map_err(|err| format!("{} に書けない: {err}", path.display()))?;
        // If the written time looks earlier than the build, the bundled ledger stays stale even after a rebuild
        // (→ docs/decisions/devtools.md#生成物を書き直したら時刻が-build-より前に戻らないよう進める).
        data::stamp_after_build(path);
    }
    let after = ledger::parse_ledger(&rewritten)?;
    let mut found = stray_problems(&stray);
    found.extend(problems::problems(&after, &files));
    found.extend(tree_problems(root, &files)?);
    Ok(report(&found, &after, &files))
}
