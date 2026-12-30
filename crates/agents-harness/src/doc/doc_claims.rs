//! A periodic review that lists the identifiers and the countable claims in documents (`harness claims`. →
//! src/agents_harness/docs/documentation.md#定期精査で-commit-を止めるのは識別子だけ).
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
use crate::doc::exemptions;
use crate::msg;
use crate::named_paths;
use crate::pyjson::{self, value::Json};
use crate::pytext;

/// The description shown by `<subcommand> --help`.
pub fn description() -> String {
    msg!(
        "claims.help",
        "文書にある、ソースに無い識別子と数えられる主張を一覧にし、宣言の無い識別子があれば終了コード 1 で終わる。

    harness claims            追跡している .md をチェックする
    harness claims <doc>.md   指定した .md だけをチェックする
    harness claims --no-gate  一覧を出力するだけで、失敗にしない
    harness claims --json     一覧を JSON で出力する（指摘があっても終了コードは 0）

一覧にするもの:
- ソースに無い識別子。バッククォートで書いた語のうち、ソースに 1 回も出てこないもの（改名か廃止で残った名前）。ソースとするファイルの拡張子は `[docs] identifier_source_extensions`。別の製品の名前や OS の定数のように残してよい語は、`[docs.identifier_placeholders]` に理由を書いて宣言する。理由が空なら宣言と見なさない。除外の表の項目も、理由が空なら適用しない。表と項目を 1 行で示す。
- 数えられる主張。「3 表」「5 フェーズ」のように数を含む行と、その位置。数えるのは読む人で、コマンドは数を比較しない。単位の語は `[docs] count_units` で、空なら出力しない。

ファイルを指定しないときは、`[docs.exempt]` と `[docs.claims_exempt]` の系統で外したファイルと、ハーネスが配ったファイルをチェックしない。ファイルパスの参照先は `harness docs` がチェックする。
[docs] enabled = false なら何もチェックしない。

指定したパスが、ディレクトリを指すシンボリックリンクかサブモジュールのときは、読まずに除き、指摘にしない。

終了コード:
    0  宣言の無い識別子が無い、または --no-gate か --json
    1  宣言の無い識別子がある、または指定したファイルを読み取れない（--no-gate と --json でも）
    2  知らないフラグ

詳しくは {ref:src/agents_harness/docs/documentation.md#定期精査で-commit-を止めるのは識別子だけ} を参照。"
    )
}

fn read(rel: &str) -> String {
    common::read_text(&common::root().join(rel)).unwrap_or_default()
}

/// The targets of the periodic review. The set shared by the four, minus the exclusions of this tool alone.
fn claims_targets(values: &[(String, Value)]) -> Vec<String> {
    let keep = common::not_exempt(
        &exemptions::keys(values, "CLAIMS_EXEMPT"),
        &exemptions::keys(values, "CLAIMS_EXEMPT_DIRS"),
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
    let named = named_paths::with_text(common::root(), targets);
    let docs = if targets.is_empty() {
        claims_targets(values)
    } else {
        named.clone()
    };
    let known = extract::known_identifiers(&config::typed::texts(values, "IDENTIFIER_SOURCE_EXTENSIONS"));
    let declared: BTreeSet<String> = exemptions::keys(values, "IDENTIFIER_PLACEHOLDERS")
        .into_iter()
        .collect();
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
    // A named document that cannot be read; a tracked file that is gone from the working tree stays counted and empty.
    let unreadable: Vec<String> = named
        .iter()
        .filter(|doc| common::read_text(&common::root().join(doc)).is_none())
        .cloned()
        .collect();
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
    let mut fields = vec![
        ("docs", Json::Int(docs.len() as i64)),
        ("sources", Json::Int(known.len() as i64)),
        ("tokens", Json::Int(tokens)),
        ("missing", Json::Array(missing)),
        ("declared", Json::strings(&declared_all.into_iter().collect::<Vec<_>>())),
        ("declaredHits", Json::Int(declared_hits)),
        ("claims", Json::Array(claims)),
        ("countUnits", list_json(values, "COUNT_UNITS")),
    ];
    if !unreadable.is_empty() {
        fields.push(("unreadable", Json::strings(&unreadable)));
    }
    Json::object(fields)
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
/// return), the list (the counts, the named documents that cannot be read, the identifiers that are not in the sources,
/// the countable claims), and the decision to stop the commit (exit code 1). A named document that cannot be read ends
/// with 1 also with `--json` and `--no-gate`, which only keep the findings from failing.
pub fn main(args: &[String]) -> i32 {
    if let Some(code) = crate::args::refuse_args("claims", args) {
        return code;
    }
    common::reset();
    let values = common::settings();
    if !config::typed::truthy(&values, "ENABLED") {
        println!("{}", common::nothing_checked_text());
        return 0;
    }
    let report = collect(&values, &targets(args));
    let gate = !args.iter().any(|arg| arg == "--no-gate");
    let unreadable = list::rows(&report, "unreadable");
    let read_all = i32::from(!unreadable.is_empty());
    if args.iter().any(|arg| arg == "--json") {
        println!("{}", pyjson::dump::dumps_with(&report, Some(2), false));
        // The note says that this form does not fail, which is not so when a named document cannot be read.
        if unreadable.is_empty() {
            eprintln!("{}", list::json_note());
        } else {
            for line in list::unreadable_lines(unreadable) {
                eprintln!("{line}");
            }
        }
        return read_all;
    }
    let missing = list::rows(&report, "missing");
    println!("{}", list::headline(&report, gate));
    let tables = ["CLAIMS_EXEMPT", "CLAIMS_EXEMPT_DIRS", "IDENTIFIER_PLACEHOLDERS"];
    for note in exemptions::notes(&values, &[&exemptions::LEFT_OUT[..], &tables].concat()) {
        println!("  {note}");
    }
    for line in list::unreadable_lines(unreadable)
        .into_iter()
        .chain(list::missing_lines(missing))
        .chain(list::claims_lines(&report))
    {
        println!("{line}");
    }
    if list::blocks(gate, missing) {
        eprintln!("\n{}", list::fix_text(missing.len()));
        return 1;
    }
    read_all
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
