//! The subcommand `template apply`: the description for `--help`, the arguments, and the body that runs the stages in
//! order (the checks and the plan, the first-stage list, the writes and the second stage).

use std::path::Path;

use super::output::list::render;
use super::output::report::{failure, report, stage_paths};
use super::output::write::apply;
use super::plan::{Options, Plan};
use super::ready::ready;
use super::source::Source;
use crate::agents::sync;
use crate::{config, msg};

/// The description shown in `template --help`.
pub fn description() -> String {
    msg!(
        "template.help",
        "ハーネスに同梱したテンプレートの seed（最初に 1 回置き、その後はこのリポジトリが編集するファイル）を、今のディレクトリの clone に適用する。

    harness template apply [<単位>...] [--check] [--decline <単位>]... [--overwrite <単位>]... [--resolved <パス>]...

seed は、README・AGENTS.md・設定ファイルのテンプレート・一部の skill・CI の workflow などで、sync が配布するファイルとは別のもの。
単位は、まとめて適用するファイルのグループ。対話はしない。適用するのは実行中のハーネスに同梱したバージョンで、ネットワークは使わない。
言語は、この clone の設定の [language] repository で決まる（訳の無い seed は原文）。

ファイルごとの扱い:

- この clone に無い: 置く。前に適用した後でこのリポジトリが削除したファイルは、置き直さない。
- 同梱のバージョンと同じ: 何もしない。
- 編集していない古いバージョン、または init が置いた設定ファイルのまま: 同梱のバージョンで上書きする。
- 編集したファイル: 前に反映したのが同梱のバージョンなら、何もしない。古いバージョンなら 3 方向マージして、衝突が無ければ書く。
  3 方向マージの基点（基にする内容）は、適用の記録か、このリポジトリの git の履歴と同梱の過去のバージョンから決める。
  記録にあるバージョンの内容をこの clone の git から読めないときは、より古いバージョンを基点にし、削除した行が戻ることがあると表示する。
- 記録にあるのと別の、同梱の過去のバージョンと一致するファイル（古いバージョンに戻したファイルなど）で、記録にあるバージョンを基点にできないもの:
  書かずに、エラーにする。
- 設定の 2 ファイル（.config/agent-harness.toml と .config/agent-harness-cases.toml）は、3 方向マージが衝突したら、見出しとキーごとに分けて
  もう一度マージする。テンプレートがコメントを直したキーにこのリポジトリが値を書いていても、衝突にしない。config set が値の行を足した場所に
  テンプレートがコメントの行を足したときも衝突にせず、値の行をコメントの行の上に置く。値を書いたキーの既定値か名前をテンプレートが直したとき、
  同じコメントを両方が直したとき、足した行の表か順が決まらないとき（このリポジトリがそこに自分のコメントも足したとき、テンプレートがキーも
  足したときなど）、形を読み取れないときは、衝突のままにする。
- マージしたファイルと --resolved のファイルは、次のバージョンの基点にするため、同梱のバージョンの内容を git の object にも書く
  （SHA-256 の clone では書かない）。
- 基点が無い・衝突する・マージの結果が TOML として読めない・別の言語のバージョンを編集した: ファイルは変えず、その単位をエラーにする
  （単位のほかのファイルは適用する）。確認用のファイル（衝突はマーカー付きのマージ結果）を tmp/<日付>-harness-seed-merge/ に
  出力する（前回の出力は削除する）。

適用の記録は、追跡するファイル .config/agent-harness-template.toml に書く。記録の無い clone の 1 回目は、この clone に無いファイルを
すべて置くので、先に --check で確認して、不要な単位を --decline で断る。

オプション:

- <単位>: その単位だけを扱う。--decline・--overwrite・--resolved で指定した単位も扱う。
- --check: 何も書かず、予定とステージするパスを出力する。
- --decline <単位>: 単位を断る（記録の declined に追加し、以後は置かない）。ほかの単位は同じ実行で適用するので、断るだけにするときは
  harness template apply <単位> --decline <単位> とする。取り消すには、記録から手動で削除するか、--overwrite を使う。
- --overwrite <単位>: 単位のファイルを同梱のバージョンにする。編集した内容は tmp/<日付>-harness-seed-overwritten/ に退避してから書く
  （同じ日の退避が別の内容で残っているファイルは書かない）。削除したファイルも置き直す。
- --resolved <パス>: 適用できなかったファイルを手動で直した後に、同梱のバージョンを反映したと記録する。ファイルは変えない。

出力: 単位ごとの結果と要約。書いたときは、続けて、やったことと次にすること。
書いた後は、書いたファイル・--resolved のファイル・記録を、パスを指定して git add でステージする（commit はしない）。
--overwrite が変更を消すので、エージェントが harness template を実行すると権限の確認を求められる。

終了コード:

- 0: 適用できないファイルが無い。--check では、書くものが無い。
- 1: 適用できないファイルがある（ほかは適用した）、または読み書きに失敗した。--check では、書くファイル・記録の変化・適用できないファイルがある。
- 2: 何も書かずに止めた。使い方の誤り、ハーネスのリポジトリ、固定ファイルが無い、固定ファイルに衝突のマーカーがある、記録が読めない、実行中のバージョンが固定したバージョンと
  違う。バージョンが違うときは、.agents/harness/bin/bootstrap template apply で実行するか、harness sync --to でバージョンをそろえる。

詳しくは、ハーネスのリポジトリの docs/upgrade.md の「seed の更新を受け取る」を参照。"
    )
}

/// One line of usage.
fn usage() -> String {
    msg!(
        "template.usage",
        "使い方: template apply [<単位>...] [--check] [--decline <単位>]... [--overwrite <単位>]... [--resolved <パス>]..."
    )
}

/// Arguments.
#[derive(Debug, Default, PartialEq)]
struct Args {
    check: bool,
    options: Options,
}

/// Reads the arguments. Returns Err(the message to stop with) if they cannot be read. Whether a unit name is in the
/// ledger is not checked here.
fn parse(rest: &[String]) -> Result<Args, String> {
    match rest.first().map(String::as_str) {
        Some("apply") => {}
        Some("bootstrap" | "merge") => {
            return Err(msg!(
                "template.replaced",
                "template {command} は template apply に置き換えた（テンプレートのファイルはハーネスに同梱した。docs/adr/0003-bundle-template-seeds-in-harness.md）。{usage}",
                command = rest[0],
                usage = usage()
            ));
        }
        _ => return Err(usage()),
    }
    let mut args = Args::default();
    let mut index = 1;
    while index < rest.len() {
        let arg = rest[index].as_str();
        index += 1;
        match arg {
            "--check" => args.check = true,
            "--decline" | "--overwrite" | "--resolved" => {
                let Some(value) = rest.get(index).filter(|value| !value.starts_with("--")) else {
                    let what = if arg == "--resolved" {
                        msg!("template.what_path", "パス")
                    } else {
                        msg!("template.what_unit", "単位の名前")
                    };
                    return Err(msg!(
                        "template.missing_value",
                        "{arg} に{what}が無い（{usage}）",
                        arg = arg,
                        what = what,
                        usage = usage()
                    ));
                };
                index += 1;
                let list = match arg {
                    "--decline" => &mut args.options.decline,
                    "--overwrite" => &mut args.options.overwrite,
                    _ => &mut args.options.resolved,
                };
                list.push(value.clone());
            }
            _ if arg.starts_with('-') => {
                return Err(msg!(
                    "template.unknown_arg",
                    "知らない引数: {arg}（{usage}）",
                    arg = arg,
                    usage = usage()
                ));
            }
            _ => args.options.only.push(arg.to_string()),
        }
    }
    if let Some(both) = args
        .options
        .decline
        .iter()
        .find(|name| args.options.overwrite.contains(name))
    {
        return Err(msg!(
            "template.decline_and_overwrite",
            "{both} に --decline と --overwrite の両方を渡した（どちらか 1 つにする）",
            both = both
        ));
    }
    Ok(args)
}

/// Writes according to the plan and prints the second stage (what was done and what to do next). After writing, it stages what it
/// wrote by itself, naming each path (`sync::stage::stage_in_index()`; it does not commit), and "What to do next" says how many
/// files are staged or why `git add` failed. `install` calls it too. Returns the exit code (1 if a file cannot be applied or a
/// write fails; a failed staging does not change it). A plan with no difference is excluded by the caller.
pub fn write_and_report(dst: &Path, source: &Source, plan: &Plan) -> i32 {
    if let Err(why) = apply(dst, source, plan) {
        eprintln!("{}", failure(&why));
        return 1;
    }
    let staged = sync::stage::stage_in_index(dst, &stage_paths(plan));
    println!();
    report(plan, &staged);
    i32::from(plan.has_errors())
}

/// The body of `template apply [...]`. Returns the exit code.
pub fn main(rest: &[String]) -> i32 {
    let args = match parse(rest) {
        Ok(args) => args,
        Err(why) => {
            eprintln!("{why}");
            return 2;
        }
    };
    let root = config::repo_root::root();
    let dst = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let (source, plan) = match ready(&dst, &args.options) {
        Ok(ready) => ready,
        Err((code, why)) => {
            eprintln!("{why}");
            return code;
        }
    };
    render(&plan, args.check);
    if args.check {
        return i32::from(plan.has_diff());
    }
    if !plan.has_diff() {
        println!();
        println!("{}", msg!("template.no_diff", "差は無かった。"));
        return 0;
    }
    write_and_report(&dst, &source, &plan)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(std::string::ToString::to_string).collect()
    }

    #[test]
    fn parse_takes_units_and_options() {
        // Passing example: positional arguments are the units to look at, and `--decline` and `--overwrite` each take
        // one value and can be repeated.
        let parsed = parse(&args(&[
            "apply",
            "readme",
            "--check",
            "--decline",
            "node",
            "--overwrite",
            "license",
            "--overwrite",
            "adr",
            "--resolved",
            "README.md",
        ]))
        .unwrap();
        assert!(parsed.check);
        assert_eq!(parsed.options.only, ["readme"]);
        assert_eq!(parsed.options.decline, ["node"]);
        assert_eq!(parsed.options.overwrite, ["license", "adr"]);
        assert_eq!(parsed.options.resolved, ["README.md"]);
        assert_eq!(parse(&args(&["apply"])).unwrap(), Args::default());
    }

    #[test]
    fn parse_stops_wrong_forms() {
        // Failing examples: no verb, an old verb, an unknown flag, a flag without a value, and both flags for the same
        // unit.
        for (given, needle) in [
            (vec![], "使い方"),
            (vec!["bootstrap", "/x"], "template apply に置き換えた"),
            (vec!["merge", "/x", "--check"], "template apply に置き換えた"),
            (vec!["apply", "--force"], "知らない引数: --force"),
            (vec!["apply", "--decline"], "--decline に単位の名前が無い"),
            (
                vec!["apply", "--overwrite", "--check"],
                "--overwrite に単位の名前が無い",
            ),
            (vec!["apply", "--resolved"], "--resolved にパスが無い"),
            (
                vec!["apply", "--decline", "readme", "--overwrite", "readme"],
                "readme に --decline と --overwrite の両方",
            ),
        ] {
            let err = parse(&args(&given)).unwrap_err();
            assert!(err.contains(needle), "{given:?} → {err} (does not contain {needle})");
        }
    }
}
