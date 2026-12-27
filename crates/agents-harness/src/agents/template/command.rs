//! The subcommand `template apply`: the description for `--help`, the arguments, and the body that runs the stages in
//! order (the checks and the plan, the first-stage list, the writes and the second stage).

use std::path::Path;

use super::APPLY_SINCE;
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
        "ハーネスに同梱したテンプレートの seed を、派生リポジトリに単位ごとに当てる（→
{ref:docs/adr/0003-bundle-template-seeds-in-harness.md#決定}）。

    harness template apply [<単位>...] [--check] [--decline <単位>]... [--overwrite <単位>]... [--resolved <パス>]...

seed は、ハーネスが初回に置き、そのあとは派生リポジトリが育てる持ち物（README・AGENTS.md・設定の雛形・一部の skill・
CI の workflow など）。ハーネスの届けるファイル（sync が一致させるもの）とは別で、手を入れたものを上書きしない。
seed の中身と単位の一覧は実行ファイルに同梱していて（台帳は harness-template.toml）、テンプレートを取りに行かない
（ネットワークも鍵も要らない）。テンプレートのバージョンは、いま起動している実行ファイルのバージョンと同じ。

当てる言語は、対象の clone の設定の言語（`[language] repository`。環境の表示の言語では変えない）。その言語の
訳が在る seed は訳を、無い seed は原文を当てる。設定の言語を替えた clone では、手を入れていない seed は古いだけとして新しい
言語の今のバージョンに替わる。手を入れた seed は、記録のバージョンが別の言語のバージョンなので 3 方向マージを当てず、「前に当てたバージョンが別の言語」
として基点が無いものと同じく扱う（新しい言語のバージョンに自分の変更を写して --resolved で記録するか、--overwrite で単位ごと
そろえて退避から写す）。

単位（意味のあるまとまり）ごとに順に当て、単位ごとに結果を出す。対話はしない。位置引数に単位の名前を並べると、その単位
だけを見る。単位の中のファイルは次の順に分ける。

- 手元に無い: 置く。ただし、記録上は当てたことがあり派生リポジトリが消したファイルは置き直さない。
- 同梱の今のバージョンと同じ: パス。単位の全部のファイルがパスなら、その単位はパス（派生リポジトリが足したファイルは見ない）。
- 古いだけ（記録のバージョンのまま。記録が無ければ、台帳のどれかの言語の過去のバージョンのまま）: 今のバージョンで上書きする。設定
  （.config/agent-harness.toml）が init の置いた雛形のまま（いま起動しているバージョンの雛形と byte 単位で同じ）なら、同じく
  今のバージョンで置き換える。
- それ以外（派生リポジトリが手を入れた）: 記録のバージョンが今のバージョンと同じなら、取り込み済みでパス。そうでなければ 3 方向マージを
  当て、きれいに当たれば書く。基点は記録のバージョンか、派生リポジトリのそのパスの履歴（HEAD の履歴・index・今の中身）と台帳の
  過去のバージョンの突き合わせで決め、中身は派生リポジトリ自身の git から読む。.toml のファイルは、きれいに当たっても結果が TOML
  として読めなければ（同じ表が 2 つになったなど）書かない。基点が無い・衝突する・当てられないファイルは
  書かずに飛ばし、その単位をエラーとして出す（単位のほかのファイルは当てる）。衝突は印つきの結果を、基点が無いものは
  同梱の今のバージョンを（TOML として読めないものは当てた結果を）、tmp/<日付>-harness-seed-merge/ の下に同じ相対パスで出す（派生リポジトリのファイルは変えない。前の回の
  置き場は日付を問わず消して作り直す）。記録のバージョン（前に取り込んだバージョン）の中身をこの clone の git から読めず、ほかに基点も
  無いものは、「取り込んだバージョンの中身が無い」として基点が無いものと分けて出す。

当てた記録は .config/agent-harness-template.toml に持つ（追跡するファイル。当てた単位・断った単位・ファイルごとの
blob の名前）。ファイルの値は、そのファイルが取り込んだテンプレートのバージョンの blob の名前で、マージの結果の blob の名前は
書かない。単位は、全部のファイルが当たったときだけ当てた単位に入る。当てられなかったファイルは記録に書かないので、次の回に
また見る。記録は中身が変わるときだけ書き、そのときに version をいま起動しているバージョンにする。記録の無い clone（前から在る派生
リポジトリ）の 1 回目は、断った単位が無いので手元に無いファイルを全部置く。要らない単位は、先に --check で結果を見て
--decline で断ってから当てる。

- `--decline <単位>` は、記録の declined に足す（以後その単位は置かない。その単位のファイルは書かない）。ほかの単位は
  同じ回にいつもどおり当てる（断るだけにするなら、位置引数でその単位だけを名指す）。断りを取り消すのは、記録の declined
  から手で消すか、`--overwrite`。位置引数で単位を絞っても、`--decline` と `--overwrite` で名指した単位と、
  `--resolved` で名指したファイルの単位は見る。
- `--overwrite <単位>` は、単位のファイルを同梱の今のバージョンにそろえる。手を入れたファイルの中身は
  tmp/<日付>-harness-seed-overwritten/ の下に同じ相対パスで退避してから書く（この置き場は消さない。同じ日の同じパスが
  在れば、そのファイルは書かずに飛ばす）。消したファイルも置き直し、その単位を declined から外す。派生リポジトリの変更を
  消すので、届ける permissions.allow の規則では確認なしに通らない（template を通す規則を届けない）。
- `--resolved <パス>` は、当てられないファイル（基点が無い・衝突・前に当てたバージョンが別の言語・マージの結果が TOML として読め
  ない）を手で整えた後に打ち、そのファイルを、同梱の今のバージョンを
  取り込み済みと記録する。ファイルは変えない。記録の値は同梱の今のバージョンの blob の名前で、手元の中身の
  blob の名前ではない（手元の名前を書くと、次の回に古いだけと読んで上書きするため）。次の回からは取り込み済みでパスし、
  単位の他のファイルも当たれば、その単位は当てた単位に入る。テンプレートの次のバージョンで 3 方向マージの基点にするため、同梱の
  今のバージョンの中身をこの clone の git の object の置き場に書く（git hash-object -w。参照も作業ツリーも変えない）。この object は
  どの commit からも辿れないので、git gc が消すことがあり、他の clone には届かない。SHA-256 の clone では書かない。読めなく
  なったファイルは、次のバージョンで「取り込んだバージョンの中身が無い」と出るので、手で整えて記録し直す。clone を問わず次のバージョンで当てたい
  ファイルは、同梱の今のバージョンの中身を一度そのパスで commit して履歴に残す（例: `--overwrite` で同梱のバージョンにそろえて commit し、
  退避から手元の形に戻して commit する）。受け付けるのは、今の判定でそれらに当たるファイルだけで、それ以外のファイル・
  断った単位・当てる条件に合わない単位・`--overwrite` の単位のファイルは使い方の誤り（2。何も書かない）。
- `--check` は 1 工程目の一覧だけを出し、1 バイトも書かない（tmp/ も記録も git の object も。index も変えない）。ステージする
  予定のパスを、注記の前に一覧に出す。書くファイル・記録の変化・当てられないファイルのどれかが在れば終了コード 1。採らないと
  決めた単位は断れば 0 になる。

書き終えた後に、置いた・上書きした・当てたファイル・`--resolved` で記録したファイル・書いた記録を、apply が自分でパスを名指して
`git add` でステージする（commit はしない。`git add -A` と `git add .` は使わず、パスは文字どおりに読む。apply の外でステージした変更と、
ステージしていない編集には触れない。当てられずに飛ばしたファイルと、tmp/ の下に出した結果はステージしない。当てた
ファイルのうち 3 方向マージで当てたものと `--resolved` のファイルは、派生リポジトリが手を入れた中身ごとステージされる）。
「次にすること」は、ステージしたファイルの数を言う。`git add` が失敗したとき（`.git/index.lock` が在るなど）は、終了コードを
ほかの工程の判定のままにして、理由と、まとめた 1 行の `git add` を出して使う人に任せる。
`harness install` が当てた seed も同じようにステージされる。

終了コードは、当てられないファイルが無ければ 0、在れば 1（ほかは当てた）。使い方の誤りと、当てる前に止めるもの
（ハーネスのリポジトリ・バージョンの固定ファイルが無い・記録が読めない・いま起動しているバージョンが固定したバージョンと違う）は 2 で、何も
書かない。固定したバージョンと違うバージョンの同梱を当てると、次に固定したバージョンで当てたときに「古いだけ」と読んで戻すため、bootstrap
（.agents/harness/bin/bootstrap template apply）から打つか、sync --to でバージョンを合わせてから打つ。固定したバージョンが apply を
持たないバージョン（{since} より前）の clone では、bootstrap からは打てないので sync --to で合わせる。`--check` も同じく止める（違う
バージョンの同梱で見た差は、固定したバージョンで当てるときの差と一致しない）。

対象は cwd の clone（`config::find_root()`）で、バージョンの固定ファイルが在る派生リポジトリでだけ動く。`template bootstrap` と
`template merge`（テンプレートの checkout か URL を渡して受け取る形）は、この apply に置き換えた。",
        since = APPLY_SINCE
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
                "template {command} は apply に替わった（seed はハーネスに同梱した。docs/adr/0003-bundle-template-seeds-in-harness.md）。{usage}",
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
            (vec!["bootstrap", "/x"], "apply に替わった"),
            (vec!["merge", "/x", "--check"], "apply に替わった"),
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
