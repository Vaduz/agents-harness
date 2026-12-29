//! Checks that the targets of links in documents exist (`harness docs`. →
//! src/agents_harness/docs/documentation.md#agentsmd-は目次だけを持つ).
//!
//! What it looks at (paths inside backticks, the file and heading of a link target, references from code to documents,
//! references to documents that do not exist, how external ADRs are written, coverage of the table of contents, link
//! labels, references inside config files, the conventions of ADRs, and script names in procedure documents) and the
//! reasons are in `DESCRIPTION` (the description shown by `--help`). The modules are divided by group of what is looked
//! at.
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

pub mod adr;
pub mod code;
pub mod links;
pub mod named;
pub mod paths;
pub mod scripts;
mod summary;

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::common;
use crate::config::{self, value::Value};
use crate::delivery;
use crate::languages;
use crate::msg;
use crate::pin;
use crate::pyjson::value::Json;

/// The description shown by `<subcommand> --help`.
pub fn description() -> String {
    msg!(
        "docs.help",
        "文書のリンク先の実在を検査する（→ {ref:src/agents_harness/docs/documentation.md#agentsmd-は目次だけを持つ}）。

    harness docs            追跡済みの .md を全部見る
    harness docs <doc>.md   指定したファイルだけ見る
    harness docs --json     機械可読な形

ハーネスの実行ファイルだけで動き、対象リポジトリの言語の道具を要らない。核は言語非依存という前提を崩さないため
（commit 前の検査の runner と同じ理由 → {ref:src/agents_harness/docs/languages.md#言語ガード}）。

見るものは 10 個。

0. **バッククォートの中のファイルパスが実在する**（リンクになっていない言及）。
   照合は**リポジトリルート相対の完全一致**が既定（`[docs] allow_suffix_match` で緩められる）。
   実在しなくてよいものは `[docs.path_placeholders]` にパスと理由を書く。
   **掛ける先は文書と、コードの*コメント*（⑥）の 2 つ**で、判定は同じものを通る
   （`judge_paths`）。コード本体は見ない（メソッド呼び出しやテンプレートリテラルを拾う）。
1. **リンク先のファイルが実在する。** 参照元ファイルのディレクトリからの相対で解決する。
2. **`#` 以下の見出しが実在する。** GitHub 互換の slug で照合し、外れたときは近い候補を出す
   （日本語の slug は手で組み立てにくいので候補は必須）。
3. **`.md` を指すリンクには `#` がある**（`[docs] require_anchor`）。
   ファイル全体を指すと「どこに書いてあるか」が甘くなる。
   対象外: 外部 URL・`mailto:`・`.md` 以外（ソースや設定には見出しが無い）。
4. **コードから文書への参照**（③）。`<文書>#<見出し>` の形で書いてもらい、文書と見出しの
   実在を照合する。解決は**リポジトリルート相対**（②の相対解決とは別）。
   走査するソースの拡張子は `[docs] code_extensions`。
   **実在の照合はソース本文全体、アンカーの必須化はコメントだけ**に掛ける
   （→ {ref:src/agents_harness/docs/documentation.md#照合は既定で完全一致にする}）。
   入口のファイル（`[docs] index` と ルートの `README.md`）の名指しにはアンカーを求めない
   （`entry_points`）。リンクの側（②）は入口でも今までどおり見出しを求める。
5. **実在しない文書への参照**。`.md` に見えるトークンが実在せず `[docs.path_placeholders]`
   にも無ければ落とす。③が既知の文書名にしか当たらないことの裏を塞ぐ。
   照合の緩め方は①と揃える（`[docs] allow_suffix_match`）。
6. **外部の ADR の書き方**（`[docs] require_adr_qualifier`）。コメントの中の `ADR NNNN` が
   `docs/adr/` に無い番号なら、`<リポジトリ名> の ADR NNNN`（英語では `<リポジトリ名>'s ADR NNNN`）と書く。
7. **目次の網羅**（`[docs] require_index_coverage`）。`[docs] roots` 直下の .md の見出しが、
   目次（`[docs] index` が指すファイル）から全部指されていること。取りこぼすと目次の意味が無くなる。
   ADR は対象外（一覧は `docs/adr/` の README が持つ）。その README が全部を載せている
   ことは ADR の規約の側で見る（`check_adr_status`）。
8. **リンクのラベルが行き先を名指しているか。** ラベルが `<行き先の名前> / <見出し>` の形なら、
   名前が行き先を一意に名指すもの（H1・リポジトリルート相対のパス・ファイル名・skill 名・
   `ADR NNNN`）で、見出しがアンカーの指す見出しと同じであること。行き先が正しくてもラベルが
   別の文書を名乗っていることがあり、②③では気づけない（→
   {ref:src/agents_harness/docs/documentation.md#リンクはファイルと見出し込みで書く}）。
   `A / B` の形でないラベルは対象にしない。約束のある書き方にだけ掛ける。
9. **名指した名前を、名指したファイルが定義している**（Rust）。「<ファイル> の `<名前>`」と、英語の
   「`<名前>` in/of <ファイル>」の形の名指しについて、名指した `.rs` に名前の定義（`fn`・`struct`・`enum`・`const`・
   `static`・`type`・`trait`・`mod`・`union`・`macro_rules!`、欄や束縛の `名前:` と `名前 =`）があること。名前を別の
   ファイルへ移しても、①は名指したファイルの実在しか見ず、定期精査の識別子は名前がソースのどこかにあれば通すので、
   この照合が要る。掛ける先は文書・コードのコメント（`[docs] code_extensions` にある言語）・設定ファイルで、2 つの形は
   行をまたいでも拾う。`A::b` と `b()` は `b` を探す。`crate::a::b()` のように crate の根からの経路は、ファイルが呼ぶ
   名前なので、語として出てくることを見る。外れたときは、ほかの追跡済みの `.rs` が今その名前を定義している場所
   （3 つまで）を出す。対象外に数えるもの: 追跡していないファイル（実在は①が言う）・`.rs` 以外のファイル（定義の形が
   言語ごとに違い、表に行の無い言語は見ない）・`[size]` のような名前でない語・予約語（main.rs の mod の宣言の並びを
   指す言い回し）。対象外の件数は要約行の `names` に出す。

**ADR の番号が重ならない**（reason は `adr-duplicate-number`）。設定の ADR の置き場（`[docs] adr_dir`）の中で、ファイル名が同じ
4 桁の番号と `-` で始まる ADR が 2 本以上在れば、番号ごとに 1 件、全部のパスを挙げて落とす。数えるのは `git ls-files` が挙げる
ファイル（追跡済みと `git add -N` で足したもの）で、未追跡のファイルは数えない（まだどの commit にも入っていない）。
`[docs.exempt]` と `[docs.exempt_dirs]` で外した ADR と一覧の README は数えない。番号を `harness adr-next` で取っても、予約を通さずに
作った ADR や、別のマシンで作った ADR や、取り込みの後に生まれた重なりは防げないので、この検査が最後に止める。リポジトリ全体を見る
検査なので、文書を名指したときは回さない。直し方: 後から入った方を `harness adr-next <slug>` で取り直した番号に付け替える
（ファイル名・見出し・逆リンク・一覧も直す）。

**消された置き場を指す参照（①②③⑤と設定ファイルの中）は実在を要求しない。** 引き金は設定では
なく clone の事実で、置き場が残っているなら要求は変わらないので、中のファイルの改名はいままでどおり
落ちる。対象外にした件数は要約行に出す（黙って飛ばすと効いているかが読めない）。出どころは 4 つ。

- 言語の道具の置き場のうち、この clone に無いもの。一覧は agents-harness の crates/agents-harness/src/languages/node.rs の
  `PLACES` が正本（→ {ref:src/agents_harness/docs/languages.md#道具の置き場は消される前提で書く}）。
- ハーネスのリポジトリが持たない `seed`。一覧は `src/agents_harness/harness-template.toml` の単位の paths が正本
  （判定は agents-harness の crates/agents-harness/src/delivery/tree.rs の `deleted_seed`）。ハーネスの文書とコードは `seed` の中の
  パスを名指しするが、ハーネスのリポジトリはそのパスに `seed` を持たない（中身は同梱の置き場に `.seed` を付けた名前で
  持つ）。台帳はハーネスのリポジトリにだけ在るので、ほかの clone では効かない。
- この clone が取らない単位の `seed`。別の単位の `seed` は、その単位だけが置くファイルを指すことがあり、単位を断った clone には
  そのファイルが無い。効くのは派生リポジトリだけで、記録（`.config/agent-harness-template.toml`）で断った単位と、当てる条件に合わない
  単位（ルートに README が在る・言語が無い）の `seed` のうち、clone に無いものを外す（判定は agents-harness の
  crates/agents-harness/src/agents/template/withheld.rs の `places`）。clone が自分で置いたファイルと、取っている単位が置いて
  clone が消したファイルは外さず、今までどおり落とす。
- ハーネスが前の形で持っていて、今は無い置き場。一覧は agents-harness の crates/agents-harness/src/delivery/retired.rs の
  `RETIRED_PLACES` が正本で、効くのは派生リポジトリだけ（判定は同じく crates/agents-harness/src/delivery/tree.rs の
  `retired_places`）。前の形の頃に
  派生リポジトリで書いた ADR などが当時の形として名指す。ファイル名だけで書いた参照は、
  `[docs] allow_suffix_match` が true なら、その置き場に在ったファイル（`RETIRED_FILES`）の末尾に
  一致するものだけを外す。

検査の対象は**追跡済みの .md 全部から `[docs.exempt]` を引いたもの**。一覧を持ってそこへ足す
形にすると、足し忘れたファイルが落ちずに黙って検査から外れる（輸出元がそれで ADR を
1 本取りこぼした）。

`[docs.exempt]` と `[docs.exempt_dirs]` で外したファイルは、.md の検査だけでなく、コードと設定ファイルのコメントの中の
参照（実在しない `.md`・ADR の番号・名指した名前）の検査と、ADR の検査（ステータス・一覧との照合・参照元の逆リンク・番号の重なり）
からも外れる。一覧のファイルだけを外したときは、一覧との照合だけが外れる。

**派生リポジトリでは、届けたファイル（バージョンの固定ファイルの `delivered`）の中を見ない。**
文書もコードのコメントも設定のコメントも同じで、参照先としては今までどおり実在する。外した件数は
要約行に出す（判定は agents-harness の crates/agents-harness/src/delivery/tree.rs の `delivered_files`）。

**フェンスの中はどの検査も見ない。** 書式やコマンドの例示に使われるので、そこにある
リンクやパスは「このリポジトリの参照」ではない（輸出元では、この規約を説明する ADR 自身が
自分の例示で落ちた）。見出しの抽出でも見ない（bash の例の `# コメント` を見出しと誤認する）。

**インラインコードの扱いは①と②で逆になる。** ②（リンク）は書式の例示なので見ない。
①（パス）は**そこが本体**なので見る。"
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

/// The deleted locations (those of the locations of language tools that this clone does not have, seeds that the harness
/// repository does not have, and locations from the time of the copy form).
struct Gone {
    places: Vec<&'static str>,
    seed: Vec<String>,
    retired: &'static [String],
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
        }
    }

    fn is_empty(&self) -> bool {
        self.places.is_empty() && self.seed.is_empty() && self.retired.is_empty()
    }

    /// All the names in one list (what the checks are given).
    fn names(&self) -> Vec<&str> {
        self.places
            .iter()
            .copied()
            .chain(self.seed.iter().map(String::as_str))
            .chain(self.retired.iter().map(String::as_str))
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
    if let Some(code) = crate::args::refuse_unknown_flag("docs", args) {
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
    let excluded = common::table(&values, "EXEMPT").len() + common::table(&values, "EXEMPT_DIRS").len();
    let narrowed = !targets_given.is_empty();
    let targets = if narrowed {
        targets_given
    } else {
        common::target_docs(&values)
    };
    let gone = Gone::find();
    let found = run_checks(&values, &targets, narrowed, &gone.names());
    if as_json {
        summary::print_json(&found, &gone);
    } else {
        summary::print_text(&found, targets.len(), excluded, &gone);
    }
    i32::from(!found.problems.is_empty())
}

/// The decision table (a set of functions).
#[cfg(test)]
mod tests {
    use super::*;

    fn gone(places: &[&'static str], seed: &[&str], retired: &[&str]) -> Gone {
        let retired: Vec<String> = retired.iter().map(ToString::to_string).collect();
        Gone {
            places: places.to_vec(),
            seed: seed.iter().map(ToString::to_string).collect(),
            retired: retired.leak(),
        }
    }

    #[test]
    fn request_splits_the_documents_from_the_flags() {
        let args: Vec<String> = ["a.md", "--json", "b.md"].iter().map(ToString::to_string).collect();
        assert_eq!(request(&args), (vec!["a.md".to_string(), "b.md".to_string()], true));
        assert_eq!(request(&[]), (Vec::<String>::new(), false));
    }

    #[test]
    fn gone_is_empty_only_when_none_of_the_three_is_left() {
        assert!(gone(&[], &[], &[]).is_empty());
        assert!(!gone(&["p"], &[], &[]).is_empty());
        assert!(!gone(&[], &["s"], &[]).is_empty());
        assert!(!gone(&[], &[], &["r"]).is_empty());
    }

    #[test]
    fn gone_names_keep_the_order_of_places_seed_retired() {
        assert_eq!(gone(&["p1", "p2"], &["s"], &["r"]).names(), vec!["p1", "p2", "s", "r"]);
        assert!(gone(&[], &[], &[]).names().is_empty());
    }
}
