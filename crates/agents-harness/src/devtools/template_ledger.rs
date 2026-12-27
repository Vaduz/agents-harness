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
        "テンプレートの seed を同梱する台帳を作り、同梱と食い違っていないかを確認する（→\n\
{ref:docs/adr/0003-bundle-template-seeds-in-harness.md#決定}）。\n\n    \
src/agents_harness/bin/bootstrap template-ledger            台帳の [history.<言語>] を同梱の今の中身に合わせる\n    \
src/agents_harness/bin/bootstrap template-ledger --check    台帳と同梱の食い違いと、seed のリンク切れと目次の欠けを並べる（書かない）\n\n\
台帳は src/agents_harness/harness-template.toml で、単位（[[unit]]）と、言語ごとにパスごとの過去のバージョンの blob の名前\n\
（[history.<言語>]。新しい順で、先頭が同梱する今の中身）を持つ。同梱の置き場は src/agents_harness/template/ で、各ファイルは\n\
派生リポジトリでのパスに .seed を付けた名前で置く。seed の訳は src/agents_harness/locales/<言語>/template/ の下に同じ名前で\n\
置く。原文（ja）のバージョンの列は同梱の全部を、訳の言語のバージョンの列は訳の在るパスだけを持つ。同梱に数えるのは\n\
git が追跡しているファイル（build.rs が同梱するものと同じ）なので、書いたファイルは git add してから回す。blob の名前は git の\n\
SHA-1 の形で、中身から数える。\n\n\
- 引数なし: 言語ごとに、同梱する今の中身の blob の名前がバージョンの列の先頭と違えば先頭に足し、同梱に無いパスの行を外す。書き換える\n  \
のは [history.<言語>] の表だけで、ほかの表とコメントは残す（[history.<言語>] は台帳の最後の表に置く）。書いた後に食い違いが\n  \
残れば並べて 1。\n\
- --check: 単位と同梱と [history.<言語>] の食い違いと、seed のリンク切れと目次の欠けを並べて 1。無ければ 0。単位が 1 つも無い\n  \
台帳も落とす。seed のリンクと目次は、原文の言語と、seed の訳を持つ言語ごとに、空の clone に init を打った直後の clone（届けるファイルと\n  \
seed。その言語の訳が在れば訳）を作業ツリーから組んで見る。Markdown の seed はリンクを、それ以外の seed は注釈の中の、.md の\n  \
パスに # で見出しを付けた名指しを解き、行き先と見出しが在ることを見る。目次は、目次の seed（[docs] index の既定）が、届ける\n  \
文書の置き場の直下の .md の、[docs] index_heading_depth の既定の深さまでの見出しを全部指していることを見る（ハーネスの\n  \
リポジトリ自身の目次の網羅と同じ決まり）。check --harness の docs の lane が、文書だけの変更でも回す。\n\
終了コードは 0（合っている）・1（食い違いが在る）・2（使い方の誤り・ハーネスのリポジトリでない）。\n\
ハーネスのリポジトリでだけ回る（入口の開発用の下位コマンド）。"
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
    let depth = crate::doc::check_docs::links::index::heading_depth(&docs_defaults);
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
        println!("seed のリンク（{}）: {count} 本を見た", lang.code());
        found.extend(problems);
        if let Some((problems, count)) = seed_links::index_problems(lang.code(), &tree, &index, &docs_roots, depth) {
            println!("seed の目次（{}）: 見出し {count} 個を見た", lang.code());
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
            "template-ledger: 台帳と同梱は合っている（単位 {} 個・同梱 {original} 個{translated}）",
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
                "{rel}: 名前に {} の印が無い（同梱の置き場には印つきの名前だけを置く）",
                template_ledger::SUFFIX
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
                println!("先頭に足した: {}（{}）", label(*lang, rel), short(blob));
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
