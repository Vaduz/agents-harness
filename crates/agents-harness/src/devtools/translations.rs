//! translations (→ src/agents_harness/docs/documentation.md#訳は原文の節と対で持つ, docs/decisions/i18n.md#文書の訳は対応表で原文の節と対にし古さを検査で止める). Writes the correspondence
//! table between the translations of the delivered files and the sections of the originals
//! (`src/agents_harness/locales/<language>/sections.toml`) and verifies mismatches. The form of the correspondence
//! table and the rules for the section hash belong to `i18n::sections`; this module only reads from the working tree
//! and writes, and holds the 4 checks. The decision table is the unit tests of the children below and
//! crates/agents-harness/tests/translations.rs.
//!
//! The documents that people read have their own pairs and table outside the package (`human`).
//!
//! This module holds the entry (arguments and `-h`) and what every child uses (`Tree`, which carries what a run reads from
//! the working tree, and the helpers of the report). The children, by what changes together:
//! - `sources`: where the translations and the files that must have one are found (the translation location, the delivery
//!   list, the seeds).
//! - `pairing`: the pair of an original and its translation (the sections of both, and what must be the same outside the
//!   translated part).
//! - `links`: the correspondence of links (check 4).
//! - `check`: the 4 checks and the order of their mismatches (`--check`).
//! - `rebuild`: rebuilding and writing the correspondence table (no argument, or an original's path).
//! - `human`: the documents that people read (their pairs, their table and their checks).
//!
//! A translation is required for all `.md` files in the delivery list (harness-delivery.toml in the working tree), and
//! for those of `sections::DATA_FILES` that are delivered. A translation of a non-`.md` file
//! holds the whole file as one section, and for JSON, structurally checks that the contents excluding `_comment` are
//! the same as the original (scripts and devDependencies are not split by language). For the files of
//! `sections::CODE_FILES` (the CI workflow, the tmux layout, the tool declaration and the git hook), the lines outside comments must be the same.
//!
//! Translations of the template's seeds (`.seed` under `template/`) are held in the same table (→ docs/decisions/template.md#テンプレートの-seed-は言語ごとに持ち当てる言語は対象の-clone-の設定で決める). A
//! Markdown seed is split into sections by headings, like `.md`, and its links are resolved and compared by the paths
//! of the derived repository's clone (because the seeds' links point to where things are delivered and to seeds). A
//! non-Markdown seed is made one section for the whole file, and the lines outside comments are structurally checked to
//! be the same as the original (only the comments and values containing Japanese are translated).

mod check;
mod human;
mod links;
mod pairing;
mod rebuild;
mod sources;

use std::fs;

use crate::data::PACKAGE_PREFIX;
use crate::i18n::Lang;
use crate::i18n::sections::{self, Section};
use crate::msg;
use sources::Delivery;

/// The description for `translations -h`.
pub fn description() -> String {
    msg!(
        "translations.help",
        "届けるファイルの訳と、原文（日本語）の節の対応表を書き、食い違いを確認する（→\n\
{ref:src/agents_harness/docs/documentation.md#訳は原文の節と対で持つ}）。\n\n    \
src/agents_harness/bin/bootstrap translations                 対応表を今の原文と訳から書き直す\n    \
src/agents_harness/bin/bootstrap translations <原文のパス>    そのファイルの行を対応表に足す\n    \
                                                               （例 src/agents_harness/docs/hooks.md）\n    \
src/agents_harness/bin/bootstrap translations --check         4 つの検査を回す（書かない）\n\n\
訳は src/agents_harness/locales/<言語>/ の下に、原文と同じ相対パスで置く。対応表は同じ置き場の sections.toml で、\n\
訳したファイルの見出し 1 つに 1 表を、見出しの順に持つ（file・ja・<言語>・ja_hash・<言語>_hash）。原文と訳の見出しは\n\
位置で対にする。節は見出しの行から次の見出しの行の手前までで、hash はその本文の sha256 の先頭 12 桁。.md 以外の訳\n\
（package.fragment.json）はファイル全体を 1 つの節として、slug を空にした 1 行で持つ。テンプレートの seed（template/ の下の\n\
.seed）の訳も同じ表に持ち、Markdown の seed は見出しで、ほかの seed はファイル全体で対にする。\n\n\
- 引数なし: 対応表に載っているファイルの行を、今の原文と訳から書き直す（slug と hash）。見出しの並びと階層が原文と訳で\n  \
違うファイルがあれば、何も書かずに 1。原文の hash だけが変わり、訳の hash が変わっていない節を並べて出す（訳を直さずに\n  \
表だけを書き直していないかを確認する手がかり）。書いた後に検査が落ちれば並べて 1。\n\
- <原文のパス>: そのファイル（リポジトリルート相対）の行を対応表に足してから、引数なしと同じく書き直す。\n\
- --check: 次の 4 つを見て、食い違いを並べて 1。無ければ 0。\n  \
1. 対の実在と構造: 表のファイルの原文と訳がどちらも在り、見出しの並びと階層が同じ（JSON は _comment の外が同じ。\n     \
Markdown でない seed は注釈の外の行の数と、日本語を含まない行と、日本語を含む行の値の手前までが同じ）。\n     \
訳の置き場の訳は全部、原文が在り、表に載っている。届ける一覧の .md の全部と package.fragment.json と、原文が\n     \
日本語を含むテンプレートの seed は訳を持つ。\n  \
2. 対応表の一致: 表の行の数が見出しの数と同じで、各行の slug が同じ位置の見出しの slug と同じ。\n  \
3. 古さ: 表の hash が今の原文と訳の節の hash と同じ。原文が違えば、その節の訳が古い。\n  \
4. リンクの対応: 節ごとに、原文のリンク先（行き先に訳があれば訳のパスと訳の slug へ写したもの）の集まりと、訳の\n     \
リンク先の集まりが同じ。Markdown の seed のリンクは派生リポジトリの clone のパスで解き、パスは写さずアンカーだけを写す。\n\n\
人向けの文書（README と docs/install.md）は、届ける文書とは別の対と表を持つ（対応表は docs/en/sections.toml、対の一覧は\n\
devtools/translations/human.rs の PAIRS。→ {ref:docs/development.md#人向けの文書は日本語が原文で英語の訳を持つ}）。引数なしと\n\
--check はこの表も書き直し、確認する。--check は上の 4 つ（リンクの対応の行き先は、訳の在る文書なら訳とその見出し）に、\n\
反対の言語へのリンクが最初の節に在ることと、打つ・貼るコードブロック（bash・sh・toml・yaml・json。注釈を除く）が同じことを\n\
足す。text と mermaid は出力と図なので比べず、ほかの言語と言語の無いブロックは食い違いにする。\n\n\
読むのは作業ツリーのファイル（同梱は読まない）。check --harness の docs の lane が --check を回し、文書だけの commit でも\n\
止める。終了コードは 0（合っている）・1（食い違いが在る）・2（使い方の誤り・ハーネスのリポジトリでない）。\n\
ハーネスのリポジトリでだけ回る（入口の開発用の下位コマンド）。"
    )
}

const USAGE: &str = "使い方: translations [--check | <原文のパス（src/agents_harness/ で始まるリポジトリルート相対）>]";

/// Turns a path inside the package into a repository-root-relative path for output.
fn shown(rel: &str) -> String {
    format!("{PACKAGE_PREFIX}{rel}")
}

enum Mode {
    Update(Option<String>),
    Check,
}

fn parse(args: &[String]) -> Option<Mode> {
    match args {
        [] => Some(Mode::Update(None)),
        [flag] if flag == "--check" => Some(Mode::Check),
        [path] => path
            .strip_prefix(PACKAGE_PREFIX)
            .map(|rel| Mode::Update(Some(rel.to_string()))),
        _ => None,
    }
}

/// What one run for one language reads from the working tree, and hands to every stage. `read` reads a file by its path
/// inside the package. `translated` is the translations in the translation location, `required` is the originals that must
/// have a translation (both are paths inside the package), and `deliver` is the delivery list's (from, to) pairs.
struct Tree<'a> {
    lang: Lang,
    read: &'a dyn Fn(&str) -> Option<String>,
    translated: &'a [String],
    required: &'a [String],
    deliver: &'a [(String, String)],
}

/// Whether it contains Japanese characters (hiragana, katakana, kanji, and full-width symbols).
fn has_japanese(line: &str) -> bool {
    line.chars()
        .any(|ch| matches!(ch, '\u{3040}'..='\u{30ff}' | '\u{4e00}'..='\u{9fff}' | '\u{ff00}'..='\u{ffef}'))
}

/// Prints a heading line and, under it, the items indented by 2 spaces.
fn print_list(heading: &str, items: &[String]) {
    println!("{heading}");
    for item in items {
        println!("  {item}");
    }
}

/// The size of the table for the report, such as `（35 ファイル・195 節）`.
fn sizes(rows: &[Section]) -> String {
    format!("（{} ファイル・{} 節）", sections::by_file(rows).len(), rows.len())
}

pub fn main(args: &[String]) -> i32 {
    let (mode, root) = match super::harness_entry(args, parse, USAGE) {
        Ok(entry) => entry,
        Err(code) => return code,
    };
    let base = root.join(PACKAGE_PREFIX);
    let read = |rel: &str| fs::read_to_string(base.join(rel)).ok();
    let delivery = match Delivery::read(&base) {
        Ok(found) => found,
        Err(why) => {
            eprintln!("{why}");
            return 1;
        }
    };
    let required = sources::required_files(&base, &delivery);
    let mut code = 0;
    for lang in Lang::TRANSLATED {
        let translated = sources::translated_files(&base, lang);
        let tree = Tree {
            lang,
            read: &read,
            translated: &translated,
            required: &required,
            deliver: &delivery.pairs,
        };
        let done = match &mode {
            Mode::Check => check::report(&tree),
            Mode::Update(add) => rebuild::update(&base, &tree, add.as_deref()),
        };
        code = code.max(done);
    }
    code.max(human_documents(root, &mode))
}

/// Checks or writes the pairs of the documents that people read. 0 when the clone has none of them.
fn human_documents(root: &std::path::Path, mode: &Mode) -> i32 {
    let read = |rel: &str| fs::read_to_string(root.join(rel)).ok();
    let package_rows = read(&shown(&sections::table_path(Lang::En)))
        .and_then(|text| sections::parse(&text, Lang::En).ok())
        .unwrap_or_default();
    let translations = human::translations(root);
    let found = human::Human {
        read: &read,
        pairs: human::PAIRS,
        translations: &translations,
        package_rows: &package_rows,
    };
    if !found.applies() {
        return 0;
    }
    match mode {
        Mode::Check => found.report(),
        // Adding a delivered document to the table does not touch these.
        Mode::Update(Some(_)) => 0,
        Mode::Update(None) => found.update(&|text| {
            fs::create_dir_all(root.join(human::TRANSLATION_DIR)).map_err(|err| err.to_string())?;
            fs::write(root.join(human::TABLE), text).map_err(|err| err.to_string())
        }),
    }
}

/// Clones of originals and translations that the unit tests of the children share (test only).
#[cfg(test)]
mod fixtures {
    use std::collections::BTreeMap;

    use super::sources::Delivery;
    use super::{Tree, check, rebuild};
    use crate::delivery;
    use crate::i18n::Lang;
    use crate::i18n::sections::{self, Section};

    pub const JA: &str =
        "# 頭\n\n前置き。\n\n# 次\n\n[a](./other.md#節) [b](./hooks.md#x) [u](https://example.com/a)\n";
    pub const EN: &str = "# Head\n\nPreface.\n\n# Next\n\n[a](../../../docs/other.md#節) [b](./hooks.md#x-en) [u](https://example.com/a)\n";
    const HOOKS_JA: &str = "# x\n\n本文。\n";
    const HOOKS_EN: &str = "# x en\n\nBody.\n";

    /// The clones of originals and translations (path inside the package → contents).
    fn tree(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(path, body)| (path.to_string(), body.to_string()))
            .collect()
    }

    pub fn base() -> BTreeMap<String, String> {
        tree(&[
            ("docs/a.md", JA),
            ("locales/en/docs/a.md", EN),
            ("docs/hooks.md", HOOKS_JA),
            ("locales/en/docs/hooks.md", HOOKS_EN),
            ("docs/other.md", "# 節\n"),
        ])
    }

    fn translated_of(files: &BTreeMap<String, String>) -> Vec<String> {
        files
            .keys()
            .filter(|path| path.starts_with("locales/en/"))
            .cloned()
            .collect()
    }

    /// The (from, to) pairs of the delivery list in the clone (empty when there is none or it cannot be read).
    fn deliver_of(files: &BTreeMap<String, String>) -> Vec<(String, String)> {
        files
            .get(delivery::list::LEDGER)
            .and_then(|text| Delivery::parse(text).ok())
            .map_or_default(|delivery| delivery.pairs)
    }

    /// Builds the table from the clone, applies `edit` which rewrites the table, and then checks.
    pub fn run(
        files: &BTreeMap<String, String>,
        table_files: &[&str],
        edit: impl Fn(&mut Vec<Section>),
    ) -> Vec<String> {
        let mut rows = run_rows(files, table_files);
        edit(&mut rows);
        check_required(files, &rows, &[])
    }

    pub fn with(mut files: BTreeMap<String, String>, path: &str, body: &str) -> BTreeMap<String, String> {
        files.insert(path.to_string(), body.to_string());
        files
    }

    pub fn without(mut files: BTreeMap<String, String>, path: &str) -> BTreeMap<String, String> {
        files.remove(path);
        files
    }

    pub const BOTH: &[&str] = &["docs/a.md", "docs/hooks.md"];

    pub fn run_rows(files: &BTreeMap<String, String>, table_files: &[&str]) -> Vec<Section> {
        let read = |rel: &str| files.get(rel).cloned();
        let tree = Tree {
            lang: Lang::En,
            read: &read,
            translated: &[],
            required: &[],
            deliver: &[],
        };
        let mut rows = Vec::new();
        for file in table_files {
            rows = rebuild::rebuild(&tree, &rows, Some(file))
                .expect("the table can be built")
                .0;
        }
        rows
    }

    pub fn check_with(files: &BTreeMap<String, String>, rows: &[Section]) -> Vec<String> {
        check_required(files, rows, &[])
    }

    pub fn check_required(files: &BTreeMap<String, String>, rows: &[Section], required: &[&str]) -> Vec<String> {
        let read = |rel: &str| files.get(rel).cloned();
        let required: Vec<String> = required.iter().map(std::string::ToString::to_string).collect();
        let translated = translated_of(files);
        let deliver = deliver_of(files);
        let tree = Tree {
            lang: Lang::En,
            read: &read,
            translated: &translated,
            required: &required,
            deliver: &deliver,
        };
        check::problems(&tree, &sections::render(rows, Lang::En))
    }

    pub const FRAGMENT_JA: &str =
        "{\n  \"_comment\": [\"手で写す断片\"],\n  \"scripts\": {\"lint\": \"eslint .\"}\n}\n";
    pub const FRAGMENT_EN: &str =
        "{\n  \"_comment\": [\"A fragment to copy by hand\"],\n  \"scripts\": {\"lint\": \"eslint .\"}\n}\n";
    pub const ALL: &[&str] = &["docs/a.md", "docs/hooks.md", "package.fragment.json"];

    pub fn with_fragment() -> BTreeMap<String, String> {
        with(
            with(base(), "package.fragment.json", FRAGMENT_JA),
            "locales/en/package.fragment.json",
            FRAGMENT_EN,
        )
    }

    /// The clones of originals and translations of the template's seeds. A Markdown seed writes
    /// its links with derived-repository clone paths, and points to delivered documents (docs/hooks.md is delivered to
    /// .agents/harness/docs/) and other seeds.
    pub fn with_seeds() -> BTreeMap<String, String> {
        let delivery = "[[deliver]]\nfrom = \"docs/\"\nto = \".agents/harness/docs/\"\n";
        let mut files = with(base(), "harness-delivery.toml", delivery);
        for (path, body) in [
            (
                "template/AGENTS.md.seed",
                "# 目次\n\n[h](./.agents/harness/docs/hooks.md#x) [d](./docs/d.md#節)\n",
            ),
            (
                "locales/en/template/AGENTS.md.seed",
                "# Contents\n\n[h](./.agents/harness/docs/hooks.md#x-en) [d](./docs/d.md#section)\n",
            ),
            ("template/docs/d.md.seed", "# 節\n\n本文。\n"),
            ("locales/en/template/docs/d.md.seed", "# Section\n\nBody.\n"),
            (
                "template/.config/a.toml.seed",
                "# 注釈\n[docs.path_placeholders]\n\"x.md\" = \"理由\"\n\n[language]\nrepository = \"ja\"\n",
            ),
            (
                "locales/en/template/.config/a.toml.seed",
                "# A comment\n# wrapped into two lines\n[docs.path_placeholders]\n\"x.md\" = \"a reason\"\n\n[language]\nrepository = \"en\"\n",
            ),
        ] {
            files.insert(path.to_string(), body.to_string());
        }
        files
    }

    pub const SEEDS: &[&str] = &[
        "docs/a.md",
        "docs/hooks.md",
        "template/AGENTS.md.seed",
        "template/docs/d.md.seed",
        "template/.config/a.toml.seed",
    ];

    pub fn row(file: &str, ja: &str, translated: &str, ja_body: &str, translated_body: &str) -> Section {
        Section {
            file: file.to_string(),
            ja: ja.to_string(),
            translated: translated.to_string(),
            ja_hash: sections::hash(ja_body),
            translated_hash: sections::hash(translated_body),
        }
    }

    pub fn part(slug: &str, body: &str) -> sections::Part {
        sections::Part {
            level: 1,
            slug: slug.to_string(),
            body: body.to_string(),
        }
    }
}
