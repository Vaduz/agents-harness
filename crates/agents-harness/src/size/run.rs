//! `harness size`: stop a file, a function or an argument list over its limit, for the languages that are present.
//!
//! The three items and their limits are in `[size]`, and a language can have its own in `[size.<language>]`. A language
//! that is not in the repository is not mentioned, so the step can be written in any repository. A missing tool does not
//! fail the run: it prints one line saying what was not measured, and exits 0. The step stops (exit 1) when something is
//! over its limit, when a row of the exemption table is not needed, or when the measuring itself fails.

use super::finding;
use super::judge::{self, Measured, Over, Stale, Verdict};
use super::measure::{self, Context};
use crate::{config, languages, msg};

pub fn description() -> String {
    msg!(
        "size.help",
        "リポジトリにある言語のコードの大きさを測り、限度を超えるものがあれば終了コード 1 で終わる。

    harness size [--no-gate] [--findings <ファイル>]

測るもの:
- ファイルの行数、関数の行数、関数の引数の数。限度は設定の `[size]` の `file_lines`・`function_lines`・`arguments` で、既定は 300 行・100 行・7 つ。
- 言語ごとの限度は `[size.<言語>]` に書く。0 は共通の限度を使い、負の数はその言語でその項目を判定しない。
- ファイルと関数の行数には、空白の行とコメントの行を数えない。テストだけのファイルは数えない。
- 意味空間が 1 つで分けないファイルは、`[size.exempt]` にパスと理由を書けば除外する。理由が空の行と、ファイルが無い・限度を超えていない・数えないファイルの行は、不要な行としてエラーにする。
- 言語ごとの測り方の定義は `languages::size::SIZES` にある。その言語が無いリポジトリでは何も出力しない。ツールが無ければ、測っていないものを出力する。

オプション:
    --no-gate           除外したものも含めて一覧を出力し、失敗にしない
    --findings <ファイル>  測らずに、渡した JSON（測定結果の配列）を言語ごとの限度で判定する

終了コード:
    0  限度を超えるものが無い、または --no-gate
    1  限度を超えるものがある、`[size.exempt]` に不要な行がある、または測定が失敗した
    2  引数の誤り。--findings のファイルを読めないか、形が違う"
    )
}

#[derive(Debug, PartialEq, Eq)]
struct Options {
    gate: bool,
    findings: Option<String>,
}

fn parse(args: &[String]) -> Option<Options> {
    let mut options = Options {
        gate: true,
        findings: None,
    };
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--no-gate" => options.gate = false,
            "--findings" => options.findings = Some(iter.next()?.clone()),
            _ => return None,
        }
    }
    Some(options)
}

/// The text for a stale row.
fn stale_text(why: &Stale) -> String {
    match why {
        Stale::NoReason => msg!("size.stale_no_reason", "理由が空"),
        Stale::Missing => msg!("size.stale_missing", "ファイルが無い"),
        Stale::NotCounted => msg!(
            "size.stale_not_counted",
            "数えないファイル（テストだけか、測らない言語）なので、不要"
        ),
        Stale::Under { lines, limit } => msg!(
            "size.stale_under",
            "{lines} 行で、限度（{limit}）を超えていない",
            lines = lines,
            limit = limit
        ),
        Stale::NotJudged => msg!("size.stale_not_judged", "その言語はファイルの行数を判定しない設定"),
    }
}

fn print_headline(verdict: &Verdict, gate: bool) {
    println!(
        "{}",
        msg!(
            "size.headline",
            "限度を超えるファイル {total} 件（除外 {exempt}・エラー {over}）・限度を超える関数 {functions} 件・限度を超える引数 {arguments} 件・除外の一覧の不要な行 {stale} 件・{mode}",
            total = verdict.files.len() + verdict.exempt.len(),
            exempt = verdict.exempt.len(),
            over = verdict.files.len(),
            functions = verdict.functions.len(),
            arguments = verdict.arguments.len(),
            stale = verdict.stale.len(),
            mode = if gate {
                msg!("size.gate", "超過はエラーにする")
            } else {
                msg!("size.no_gate", "超過を失敗にしない（--no-gate）")
            }
        )
    );
}

/// Prints one line for a function: where it is declared, its name, and what is over.
fn print_located(finding: &finding::Finding, over: String) {
    println!("  {}:{}  {}  {over}", finding.path, finding.line, finding.name);
}

fn print_listing(verdict: &Verdict, gate: bool) {
    for Over { finding, limit } in &verdict.files {
        println!(
            "  {}  {}",
            finding.path,
            msg!(
                "size.file_over",
                "{lines} 行（限度 {limit}）",
                lines = finding.value,
                limit = limit
            )
        );
    }
    if !gate {
        for (over, reason) in &verdict.exempt {
            println!(
                "  {}  {}  {}  {reason}",
                over.finding.path,
                msg!("size.lines", "{lines} 行", lines = over.finding.value),
                msg!("size.exempt_mark", "除外")
            );
        }
    }
    for Over { finding, limit } in &verdict.functions {
        print_located(
            finding,
            msg!(
                "size.function_over",
                "{lines} 行（限度 {limit}）",
                lines = finding.value,
                limit = limit
            ),
        );
    }
    for Over { finding, limit } in &verdict.arguments {
        print_located(
            finding,
            msg!(
                "size.arguments_over",
                "引数 {count}（限度 {limit}）",
                count = finding.value,
                limit = limit
            ),
        );
    }
    for (path, why) in &verdict.stale {
        println!("  {path}  {}", stale_text(why));
    }
}

/// What to do about what stopped the run, said once per kind.
fn print_fixes(verdict: &Verdict) {
    if !verdict.files.is_empty() {
        eprintln!(
            "{}",
            msg!(
                "size.fix_files",
                "限度を超えるファイルが {count} 件ある。意味空間ごとのファイルに分ける。意味空間が 1 つで分けられないときだけ、設定の `[size.exempt]` にパスと理由（意味空間が 1 つであること）を追加する",
                count = verdict.files.len()
            )
        );
    }
    if !verdict.functions.is_empty() {
        eprintln!(
            "{}",
            msg!(
                "size.fix_functions",
                "限度を超える長さの関数が {count} 件ある。場面やステップごとの関数に分ける",
                count = verdict.functions.len()
            )
        );
    }
    if !verdict.arguments.is_empty() {
        eprintln!(
            "{}",
            msg!(
                "size.fix_arguments",
                "限度を超える数の引数を持つ関数が {count} 件ある。いつも一緒に渡す値を型にまとめて渡す",
                count = verdict.arguments.len()
            )
        );
    }
    if !verdict.stale.is_empty() {
        eprintln!(
            "{}",
            msg!(
                "size.fix_stale",
                "`[size.exempt]` に不要な行が {count} 件ある。その行を削除するか、理由を追加する",
                count = verdict.stale.len()
            )
        );
    }
}

/// What the measurers found, as `Measured` per language: measured here, or read from the JSON file given with
/// `--findings` (each finding goes to the language whose extension its path ends with, and to the common limits when there
/// is none). The second is whether a measurer failed.
fn collect(root: &std::path::Path, tracked: &[String], file: Option<&str>) -> Result<(Vec<Measured>, bool), i32> {
    if let Some(file) = file {
        let text = std::fs::read_to_string(file).map_err(|err| {
            eprintln!(
                "{}",
                msg!(
                    "size.findings_unreadable",
                    "{file} を読めない: {err}",
                    file = file,
                    err = err
                )
            );
            2
        })?;
        let found = finding::parse(&text).map_err(|why| {
            eprintln!(
                "{}",
                msg!("size.findings_invalid", "{file}: {why}", file = file, why = why)
            );
            2
        })?;
        let mut by_language: Vec<(Option<&'static languages::size::Size>, Vec<finding::Finding>)> = Vec::new();
        for one in found {
            let spec = languages::size::SIZES
                .iter()
                .find(|spec| spec.extensions.iter().any(|extension| one.path.ends_with(extension)));
            match by_language
                .iter_mut()
                .find(|(known, _)| known.map(|spec| spec.name) == spec.map(|spec| spec.name))
            {
                Some((_, list)) => list.push(one),
                None => by_language.push((spec, vec![one])),
            }
        }
        let measured = by_language
            .into_iter()
            .map(|(spec, findings)| Measured {
                limits: languages::size::limits(spec.map_or("", |spec| spec.name)),
                findings,
            })
            .collect();
        return Ok((measured, false));
    }
    let mut measured = Vec::new();
    let mut failed = false;
    for spec in languages::size::active(root) {
        let limits = languages::size::limits(spec.name);
        let context = Context {
            root,
            tracked,
            extensions: spec.extensions,
            limits,
            args: languages::size::tool_args(spec.name),
        };
        let Some(outcome) = measure::measure(spec, &context) else {
            continue;
        };
        for note in &outcome.notes {
            println!("{note}");
        }
        failed |= outcome.failed;
        measured.push(Measured {
            limits,
            findings: outcome.findings,
        });
    }
    Ok((measured, failed))
}

pub fn main(args: &[String]) -> i32 {
    let Some(options) = parse(args) else {
        eprintln!(
            "{}",
            msg!("size.usage", "使い方: harness size [--no-gate] [--findings <ファイル>]")
        );
        return 2;
    };
    let root = config::repo_root::root();
    if options.findings.is_none() && languages::size::active(root).is_empty() {
        return 0;
    }
    let tracked = languages::tracked_files(root);
    let (measured, failed) = match collect(root, &tracked, options.findings.as_deref()) {
        Ok(found) => found,
        Err(code) => return code,
    };
    let verdict = judge::judge(&measured, &languages::size::exempt(), &tracked);
    print_headline(&verdict, options.gate);
    print_listing(&verdict, options.gate);
    if options.gate && (failed || verdict.stops()) {
        print_fixes(&verdict);
        return 1;
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(ToString::to_string).collect()
    }

    /// Passing example: the flags are read in any order. Failing example: an unknown flag and `--findings` with no file are
    /// refused.
    #[test]
    fn reads_the_flags() {
        assert_eq!(
            parse(&args(&[])),
            Some(Options {
                gate: true,
                findings: None
            })
        );
        assert_eq!(
            parse(&args(&["--findings", "f.json", "--no-gate"])),
            Some(Options {
                gate: false,
                findings: Some("f.json".to_string())
            })
        );
        assert_eq!(parse(&args(&["--nope"])), None);
        assert_eq!(parse(&args(&["--findings"])), None);
    }
}
