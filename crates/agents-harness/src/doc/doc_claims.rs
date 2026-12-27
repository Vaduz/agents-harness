//! A periodic review that lists the identifiers and the countable claims in documents (`harness claims`. →
//! src/agents_harness/docs/documentation.md#定期精査のうち-commit-を止めるのは識別子だけ).
//!
//! The identifier side stops the commit (`--no-gate` opts out), and the countable-claims side does not. `--json` always
//! exits 0.
//!
//! This file holds the entry point, the choice of the documents to look at, and the report (the form of `--json`). The
//! rest is in the children.
//!
//! - `extract` — what is picked up from the documents and the sources.
//! - `list` — the text of the list.

mod extract;
mod list;

use std::collections::BTreeSet;

use super::common;
use crate::config;
use crate::config::value::Value;
use crate::msg;
use crate::pyjson::{self, value::Json};
use crate::pytext;

/// The description shown by `<subcommand> --help`.
pub fn description() -> String {
    msg!(
        "claims.help",
        "文書の識別子と数えられる主張を洗い出す定期精査（→ {ref:src/agents_harness/docs/documentation.md#定期精査のうち-commit-を止めるのは識別子だけ}）。

    harness claims            識別子の側は commit を止める
    harness claims <doc>.md   その .md だけを見る
    harness claims --no-gate  一覧を出すだけ
    harness claims --json     機械可読（常に exit 0）

**出す 2 つは性質が違うので、commit を止めるのは 1 つ目だけ。**

- 識別子の側は commit を止める。理由つきの宣言（`[docs.identifier_placeholders]`）に無いものが 1 つでも
  出たら exit 1。雑音は有限で、全部に理由が付く（別プロダクトの名前・POSIX の定数・例示の
  関数名）。理由が書けないものが出たら、それは本物の残骸。
- 数えられる主張の側は commit を止めない。N の出所が主張ごとに違って機械照合できないので、件数では
  落とさない（→ {ref:src/agents_harness/docs/documentation.md#定期精査のうち-commit-を止めるのは識別子だけ}）。

止める形が**既定**で、降りるほうを明示する（`--no-gate`）。フラグを足し忘れて黙って通る形を作らない。
`--json` には機械の読み手（点検・判定表）が居るので常に exit 0 で、止めないことを stderr に出す。

出すものは 2 つ。

1. ソースに存在しない識別子。バッククォートの中のトークンのうち、ソース全体に 1 度も
   出てこないもの（改名・廃止の残骸）。照合に使うソースの拡張子は
   `[docs] identifier_source_extensions`。無視してよい項目が出る前提の道具で、
   別プロダクトの名前・POSIX の定数・例示の関数名は毎回出続ける。
2. 数えられる主張。「3 表」「5 フェーズ」のような、数を伴う主張を出現位置つきで並べる。
   **機械照合はしない**。N の出所が主張ごとに違うので、誤検出が利得を上回る。
   人が数え直すための入口として出す。単位の語は `[docs] count_units` で、空なら出さない。

ファイルパスの参照切れは参照の実在の検査（`harness docs`）の①が見るので、ここでは扱わない。
対象の文書は 4 本が共有する集合（追跡済みの .md − `[docs.exempt]` 系）から、さらにこの道具
だけの除外（`[docs.claims_exempt]` 系）を引いたもの。一覧を別に持たない（輸出元はここで 3 つ
だけを列挙していたため、領域別の文書の残骸を 1 度も見ていなかった）。"
    )
}

fn read(rel: &str) -> String {
    common::read_text(&common::root().join(rel)).unwrap_or_default()
}

/// The targets of the periodic review. The set shared by the four, minus the exclusions of this tool alone.
fn claims_targets(values: &[(String, Value)]) -> Vec<String> {
    let keep = common::not_exempt(
        &common::table_keys(values, "CLAIMS_EXEMPT"),
        &common::table_keys(values, "CLAIMS_EXEMPT_DIRS"),
    );
    common::target_docs(values)
        .into_iter()
        .filter(|path| keep(path))
        .collect()
}

/// Turns a sequence of the config into a JSON array (`list(config.get(...))`).
fn list_json(values: &[(String, Value)], name: &str) -> Json {
    match crate::config::typed::get(values, name) {
        Some(value @ (Value::List(_) | Value::Set(_))) => Json::from(&value.to_json()),
        _ => Json::Array(Vec::new()),
    }
}

/// When `targets` is passed, looks only at those .md files (a named .md file does not go through the exemption table).
/// Returns the form of `--json`.
pub fn collect(values: &[(String, Value)], targets: &[String]) -> Json {
    let docs = if targets.is_empty() {
        claims_targets(values)
    } else {
        targets.to_vec()
    };
    let known = extract::known_identifiers(&config::typed::texts(values, "IDENTIFIER_SOURCE_EXTENSIONS"));
    let declared = extract::declared_identifiers(values);
    let mut declared_all: BTreeSet<String> = BTreeSet::new();
    let mut missing = Vec::new();
    let mut seen: BTreeSet<(String, usize, String)> = BTreeSet::new();
    let mut tokens = 0i64;
    let mut declared_hits = 0i64;
    for doc in &docs {
        declared_all.extend(declared.iter().cloned());
        for (line, token) in extract::identifier_tokens(&read(doc)) {
            tokens += 1;
            let key = (doc.clone(), line, token.clone());
            if known.contains(&token) || seen.contains(&key) {
                continue;
            }
            seen.insert(key);
            if declared.contains(&token) {
                declared_hits += 1;
                continue;
            }
            missing.push(Json::object(vec![
                ("from", Json::str(doc)),
                ("line", Json::Int(line as i64)),
                ("token", Json::str(&token)),
            ]));
        }
    }
    let mut claims = Vec::new();
    if let Some(pattern) = extract::count_claim_re(&config::typed::texts(values, "COUNT_UNITS")) {
        for doc in &docs {
            for (index, line) in read(doc).split('\n').enumerate() {
                if pattern.is_match(line) {
                    let text: String = pytext::strip(line).chars().take(120).collect();
                    claims.push(Json::object(vec![
                        ("from", Json::str(doc)),
                        ("line", Json::Int(index as i64 + 1)),
                        ("text", Json::str(&text)),
                    ]));
                }
            }
        }
    }
    Json::object(vec![
        ("docs", Json::Int(docs.len() as i64)),
        ("sources", Json::Int(known.len() as i64)),
        ("tokens", Json::Int(tokens)),
        ("missing", Json::Array(missing)),
        ("declared", Json::strings(&declared_all.into_iter().collect::<Vec<_>>())),
        ("declaredHits", Json::Int(declared_hits)),
        ("claims", Json::Array(claims)),
        ("countUnits", list_json(values, "COUNT_UNITS")),
    ])
}

/// The answer of `--json` with no arguments (the same value as the standard output of `harness claims --json`). Doctor
/// (T07) uses it without launching a subprocess. Does not look at `[docs] enabled` (the
/// caller looks at it). The root is `config::repo_root::root()`.
pub fn report() -> Json {
    common::reset();
    collect(&common::settings(), &[])
}

/// The documents to look at: the arguments that do not start with `-`. Empty means the set of documents that the four document checks share.
fn targets(args: &[String]) -> Vec<String> {
    args.iter().filter(|arg| !arg.starts_with('-')).cloned().collect()
}

/// The stages are in this order: the settings (turned off: return), the report (`collect`), `--json` (output and
/// return, always 0), the list (the counts, the identifiers that are not in the sources, the countable claims), and the
/// decision to stop the commit (exit code 1).
pub fn main(args: &[String]) -> i32 {
    if let Some(code) = crate::args::refuse_unknown_flag("claims", args) {
        return code;
    }
    common::reset();
    let values = common::settings();
    if !config::typed::truthy(&values, "ENABLED") {
        println!("{}", list::disabled_text());
        return 0;
    }
    let report = collect(&values, &targets(args));
    let gate = !args.iter().any(|arg| arg == "--no-gate");
    if args.iter().any(|arg| arg == "--json") {
        println!("{}", pyjson::dump::dumps_with(&report, Some(2), false));
        eprintln!("{}", list::json_note());
        return 0;
    }
    let missing = list::rows(&report, "missing");
    println!("{}", list::headline(&report, gate));
    for line in list::missing_lines(missing)
        .into_iter()
        .chain(list::claims_lines(&report))
    {
        println!("{line}");
    }
    if list::blocks(gate, missing) {
        eprintln!("\n{}", list::fix_text(missing.len()));
        return 1;
    }
    0
}

/// The decision table (a set of functions). The set that launches the tool in a temporary clone is held by
/// tests/doc_claims.rs.
#[cfg(test)]
mod tests {
    use super::*;

    /// The documents to look at: the arguments that do not start with `-`.
    #[test]
    fn targets_skip_flags() {
        let args = |list: &[&str]| list.iter().map(ToString::to_string).collect::<Vec<String>>();
        let cases: &[(&str, &[&str], &[&str])] = &[
            ("empty without arguments", &[], &[]),
            ("empty with only flags", &["--json", "--no-gate"], &[]),
            ("picks up paths", &["README.md"], &["README.md"]),
            (
                "picks up only the paths, in order, even when flags and paths are mixed",
                &["--no-gate", "a.md", "--json", "b.md"],
                &["a.md", "b.md"],
            ),
        ];
        for (label, given, want) in cases {
            assert_eq!(targets(&args(given)), args(want), "{label}: {given:?}");
        }
    }
}
