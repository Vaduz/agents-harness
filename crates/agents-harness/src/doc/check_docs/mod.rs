//! Checks that the targets of links in documents exist (`harness docs`. →
//! src/agents_harness/docs/documentation.md#agentsmd-は目次だけを持つ).
//!
//! What it looks at (paths inside backticks, the file and heading of a link target, references from code to documents,
//! references to documents that do not exist, how external ADRs are written, coverage of the table of contents, link
//! labels, references inside config files, the conventions of ADRs, and script names in procedure documents) is listed
//! by `description` (shown by `--help`); the reasons are in
//! docs/decisions/docs-checks.md#checkdocsmarkupterms-の--h-は使い方だけを書き理由と判定の細部はここに置く. The modules are divided by
//! group of what is looked at.
//!
//! This file holds the entry point, the finding (`Problem`), and the parts that two or more children use. The rest is in
//! the children, one per group of what is looked at (the slugs of headings are in `crate::doc::slug`).
//!
//! - `links` — links, labels, and coverage of the table of contents.
//! - `paths` — existence of paths inside backticks (documents and code comments go through the same decision).
//! - `named` — whether the Rust file named for a name defines it (documents, code comments, and config comments).
//! - `code` — references from code and config files to documents, and how external ADRs are written.
//! - `adr` — statuses and the list of ADRs, backlinks from referrers, and duplicate numbers.
//! - `scripts` — script names in procedure documents.
//! - `summary` — the summary line, the failures and `--json`.
//! - `reason` — the `reason` values that other modules read.

pub mod adr;
pub mod code;
pub mod links;
pub mod named;
pub mod paths;
pub mod reason;
pub mod scripts;
mod summary;

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::common;
use crate::config::{self, value::Value};
use crate::delivery;
use crate::doc::exemptions;
use crate::languages;
use crate::msg;
use crate::named_paths;
use crate::pin;
use crate::pyjson::value::Json;

/// The description shown by `<subcommand> --help`.
pub fn description() -> String {
    msg!(
        "docs.help",
        "文書のパス・リンク・見出しの参照先が存在するかをチェックし、問題があれば一覧を出して終了コード 1 で終わる。

    harness docs              追跡している .md をすべてチェックする
    harness docs <doc>.md...  指定したファイルをチェックする
    harness docs --json       問題の一覧を JSON で出力する

文書について確認すること:
- バッククォートで書いたファイルのパスが存在する。パスはリポジトリのルートから書く。末尾の一致でもよくするには [docs] allow_suffix_match = true にする。
- リンク先のファイルと `#` の見出しが存在する。見出しが違うときは、近い候補を出す。
- .md へのリンクには `#` で見出しを指定する（[docs] require_anchor、既定は true）。
- リンクの文字列が `名前 / 見出し` の形なら、リンク先のファイルと見出しを示している。名前には、H1、ルートからのパス、ファイル名、skill 名、`ADR NNNN` を使える。
- 「<ファイル> の `<名前>`」の形で指した名前が、そのファイルに定義されている（Rust のファイルだけ）。
- Node.js のリポジトリでは、`bun run <名前>` などの <名前> が package.json の scripts にある。

ファイルを指定しないときは、次も確認する:
- コードに書いた `<文書>#<見出し>` の参照先が存在する。コードと設定ファイルのコメントでは、バッククォートのパス、.md の名前、指した名前も存在する。コメントで文書を指すときは見出しも書く（目次 [docs] index と、ルートの README.md・CLAUDE.md を指すだけなら不要）。コードの対象は [docs] code_extensions。
- コメントの `ADR NNNN` がこのリポジトリに無ければ、`<リポジトリ名> の ADR NNNN` と書いてある（[docs] require_adr_qualifier、既定は true）。
- [docs] roots（既定は docs）の直下の .md の、[docs] index_heading_depth の深さ（既定は 2）までの見出しが、すべて目次（[docs] index、既定は AGENTS.md）からリンクされている（[docs] require_index_coverage、既定は true）。
- ADR（[docs] adr_dir、既定は docs/adr）について、ステータスと一覧が一致し、参照元からの逆リンクがあり、番号が重複していない。重複は `harness adr-next <slug>` で番号を取り直して直す。

チェックしないもの:
- コードブロックの中。インラインコードの中のリンク。
- 存在しなくてよいと [docs.path_placeholders] に理由つきで書いたパス。scripts の名前は [docs.script_placeholders]。
- [docs.exempt] と [docs.exempt_dirs] に書いたファイル。コメントの参照と ADR のチェックからも外れる。
- 上の表の項目は、理由が空なら適用しない。表と項目を 1 行で示す。
- このリポジトリに無いディレクトリ（言語のツール、使っていない seed、以前の構成）の中を指す参照と、設定で配布しないファイル（`[github] workflows = false` の CI の workflow）を指す参照。件数は最初の要約行に出る。
- ハーネスが配ったファイルの中（参照先としては存在するものとして扱う）。

[docs] enabled = false なら何もチェックしない。

指定したパスが、ディレクトリを指すシンボリックリンクかサブモジュールのときは、読まずに除き、指摘にしない。

終了コード:
    0  問題が無い
    1  問題がある
    2  知らないフラグ

詳しくは {ref:src/agents_harness/docs/documentation.md#文書のチェック} を参照。"
    )
}

/// One finding (one element of `--json`. `suggestions` is held only when there is no heading).
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub from: String,
    pub line: usize,
    pub raw: String,
    pub reason: &'static str,
    pub detail: String,
    pub suggestions: Option<Vec<String>>,
}

impl Problem {
    pub fn json(&self) -> Json {
        let mut entries = vec![
            ("from", Json::str(&self.from)),
            ("line", Json::Int(self.line as i64)),
            ("raw", Json::str(&self.raw)),
            ("reason", Json::str(self.reason)),
            ("detail", Json::str(&self.detail)),
        ];
        if let Some(suggestions) = &self.suggestions {
            entries.push(("suggestions", Json::strings(suggestions)));
        }
        Json::object(entries)
    }
}

pub fn problem(from: &str, line: usize, raw: &str, reason: &'static str, detail: &str) -> Problem {
    Problem {
        from: from.to_string(),
        line,
        raw: raw.to_string(),
        reason,
        detail: detail.to_string(),
        suggestions: None,
    }
}

/// A copy of the headings of the documents read (looked up by the path of the real file).
#[derive(Default)]
pub struct Caches {
    pub anchors: HashMap<String, Vec<String>>,
    /// The forms that a label can claim to be, used by the label check, and a map of anchor → heading text.
    pub labels: HashMap<String, (BTreeSet<String>, BTreeMap<String, String>)>,
}

/// The locations whose references are not checked: the locations of language tools that this clone does not have, seeds
/// that the harness repository does not have, locations from the time of the copy form, and files that a setting keeps the
/// harness from delivering.
struct Gone {
    places: Vec<&'static str>,
    seed: Vec<String>,
    retired: &'static [String],
    switched: Vec<String>,
}

/// The seeds of the units this clone does not take (declined, or the condition for applying is not met). Only in a clone
/// of a derived repository: the harness repository has no record, and `deleted_seed` already covers its seeds.
fn withheld_seed() -> Vec<String> {
    let root = common::root();
    if pin::files::read(root).is_none() || config::repo_root::declares_harness(root) {
        return Vec::new();
    }
    crate::agents::template::withheld::places(root)
}

impl Gone {
    fn find() -> Gone {
        Gone {
            places: languages::node::missing_places(common::root(), None),
            seed: delivery::tree::deleted_seed()
                .into_iter()
                .chain(withheld_seed())
                .collect(),
            retired: delivery::tree::retired_places(),
            switched: delivery::tree::switched_off_places(),
        }
    }

    fn is_empty(&self) -> bool {
        self.places.is_empty() && self.seed.is_empty() && self.retired.is_empty() && self.switched.is_empty()
    }

    /// All the names in one list (what the checks are given).
    fn names(&self) -> Vec<&str> {
        self.places
            .iter()
            .copied()
            .chain(self.seed.iter().map(String::as_str))
            .chain(self.retired.iter().map(String::as_str))
            .chain(self.switched.iter().map(String::as_str))
            .collect()
    }
}

/// What the checks found (the failures in the order they are shown, the number of references left out, the number of
/// paths in documents, the tally of code, and the number of names checked and left out).
struct Findings {
    problems: Vec<Problem>,
    skipped: usize,
    path_count: usize,
    counts: code::scan::CodeCounts,
    named_looked: usize,
    named_skipped: usize,
}

impl Findings {
    /// Adds the result of the check of the names that files name for Rust sources.
    fn add_named(&mut self, check: named::NamedCheck) {
        self.problems.extend(check.problems);
        self.named_looked += check.looked;
        self.named_skipped += check.skipped;
    }
}

/// The documents named on the command line, and whether `--json` is given.
fn request(args: &[String]) -> (Vec<String>, bool) {
    let given = args.iter().filter(|arg| !arg.starts_with('-')).cloned().collect();
    (given, args.iter().any(|arg| arg == "--json"))
}

/// The checks that look at the repository as a whole, so they are skipped when documents are named.
fn check_whole(
    values: &[(String, Value)],
    targets: &[String],
    caches: &mut Caches,
    gone: &[&str],
    found: &mut Findings,
) {
    let scan = code::scan::RefScan::new(values, targets, gone);
    let code_check = code::scan::check_code_refs(&scan, caches);
    found.problems.extend(code_check.problems);
    found.counts = code_check.counts;
    found.skipped += code_check.skipped;
    if config::typed::truthy(values, "REQUIRE_INDEX_COVERAGE") {
        found.problems.extend(links::index::check_index_coverage(values));
    }
    let (toml_problems, toml_skipped) = code::scan::check_toml_refs(&scan, caches);
    found.problems.extend(toml_problems);
    found.skipped += toml_skipped;
    found.add_named(named::check_named(&scan.named_sources(), &scan.tracked_set()));
    found.problems.extend(adr::status::check_adr_status(values));
    found.problems.extend(adr::backlinks::check_adr_backlinks(values));
    found.problems.extend(adr::numbers::check_adr_numbers(values));
}

/// Runs the checks in the order the failures are shown.
fn run_checks(values: &[(String, Value)], targets: &[String], narrowed: bool, gone: &[&str]) -> Findings {
    let mut caches = Caches::default();
    let mut found = Findings {
        problems: Vec::new(),
        skipped: 0,
        path_count: 0,
        counts: code::scan::CodeCounts::default(),
        named_looked: 0,
        named_skipped: 0,
    };
    for rel in targets {
        let (problems, link_skipped) = links::target::check_file(rel, values, &mut caches, gone);
        found.problems.extend(problems);
        found.skipped += link_skipped;
    }
    let path_check = paths::check_paths(targets, values, gone);
    found.problems.extend(path_check.problems);
    found.path_count = path_check.looked;
    found.skipped += path_check.skipped;
    let tracked: BTreeSet<String> = common::tracked(&[]).into_iter().collect();
    found.add_named(named::check_named(targets, &tracked));
    if !narrowed {
        check_whole(values, targets, &mut caches, gone, &mut found);
    }
    found.problems.extend(scripts::check_npm_scripts(targets, values));
    found
}

pub fn main(args: &[String]) -> i32 {
    if let Some(code) = crate::args::refuse_args("docs", args) {
        return code;
    }
    common::reset();
    let (targets_given, as_json) = request(args);
    let values = common::settings();
    if !config::typed::truthy(&values, "ENABLED") {
        println!(
            "{}",
            msg!(
                "docs.disabled",
                "[docs] enabled = false なので、文書のチェックを実行しない"
            )
        );
        return 0;
    }
    let excluded = exemptions::keys(&values, "EXEMPT").len() + exemptions::keys(&values, "EXEMPT_DIRS").len();
    let narrowed = !targets_given.is_empty();
    let targets = if narrowed {
        named_paths::with_text(common::root(), &targets_given)
    } else {
        common::target_docs(&values)
    };
    let gone = Gone::find();
    let found = run_checks(&values, &targets, narrowed, &gone.names());
    if as_json {
        summary::print_json(&found, &gone);
    } else {
        let tables = ["PATH_PLACEHOLDERS", "SCRIPT_PLACEHOLDERS"];
        let notes = exemptions::notes(&values, &[exemptions::LEFT_OUT, tables].concat());
        summary::print_text(&found, targets.len(), excluded, &gone, &notes);
    }
    i32::from(!found.problems.is_empty())
}

/// The decision table (a set of functions).
#[cfg(test)]
mod tests {
    use super::*;

    fn gone(places: &[&'static str], seed: &[&str], retired: &[&str], switched: &[&str]) -> Gone {
        let retired: Vec<String> = retired.iter().map(ToString::to_string).collect();
        Gone {
            places: places.to_vec(),
            seed: seed.iter().map(ToString::to_string).collect(),
            retired: retired.leak(),
            switched: switched.iter().map(ToString::to_string).collect(),
        }
    }

    #[test]
    fn request_splits_the_documents_from_the_flags() {
        let args: Vec<String> = ["a.md", "--json", "b.md"].iter().map(ToString::to_string).collect();
        assert_eq!(request(&args), (vec!["a.md".to_string(), "b.md".to_string()], true));
        assert_eq!(request(&[]), (Vec::<String>::new(), false));
    }

    #[test]
    fn gone_is_empty_only_when_none_of_the_four_is_left() {
        assert!(gone(&[], &[], &[], &[]).is_empty());
        assert!(!gone(&["p"], &[], &[], &[]).is_empty());
        assert!(!gone(&[], &["s"], &[], &[]).is_empty());
        assert!(!gone(&[], &[], &["r"], &[]).is_empty());
        assert!(!gone(&[], &[], &[], &["w"]).is_empty());
    }

    #[test]
    fn gone_names_keep_the_order_of_places_seed_retired_switched() {
        let all = gone(&["p1", "p2"], &["s"], &["r"], &["w"]);
        assert_eq!(all.names(), vec!["p1", "p2", "s", "r", "w"]);
        assert!(gone(&[], &[], &[], &[]).names().is_empty());
    }
}
