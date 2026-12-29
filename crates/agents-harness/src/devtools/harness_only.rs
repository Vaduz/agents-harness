//! harness-only.
//!
//! This module holds the entry (arguments and `-h`), the order of the stages, and what both children use (`Stop`). The
//! parts shared with check-derived are in the siblings `closed_clone` (the closed mise environment and launching a child)
//! and `doctor_json` (reading `doctor --json`). The children, by what changes together:
//! - `prepare`: preparing the clone (closing the environment, placing the executable, `init` and its commit).
//! - `checks`: what is checked in the clone, and the block to attach for each.

mod checks;
mod prepare;

use std::path::{Path, PathBuf};

use super::closed_clone::{source_executable, status};
use crate::msg;
use crate::pin;
use crate::tempdir::TempDir;

/// The description for `harness-only -h`.
pub fn description() -> String {
    msg!(
        "harness_only.help",
        "実行ファイルを入れて init しただけの clone で、check（hook）と doctor が成功するかをチェックする。

    harness harness-only [--keep] [--package-dir <dir>]

実行するステップ:
1. 一時ディレクトリに隔離した mise のディレクトリを作り（ネットワークに接続しない）、固定するバージョンのディレクトリに実行ファイルを置く。
2. 空の git の clone で、その実行ファイルから `init --no-template` を実行する。
3. init が置いたファイルを commit し、その clone の bootstrap から check hook と doctor を実行する。
4. 必ず失敗する step を設定に追加した commit が、git の hook で止まることを確認する。

成功の条件:
- check hook が 0 で終わり、doctor に defect が無く、どちらも clone を変更しない。
- 配布するファイルに必ず含まれる種類が、clone にある。
- core.hooksPath が、エントリーポイントを起動する pre-commit のディレクトリを指す。
- ステップ 4 の commit が止まる。

派生リポジトリが自分で作るファイル（README・AGENTS.md・CI など）を前提にしていると、失敗する。

オプション:
    --package-dir <dir>  この実行ファイルの代わりに <dir>/harness を置く
    --keep               一時ディレクトリを残して、場所を出す

出力は、結果の 1 行と、失敗した項目の出力。

終了コード:
    0  成功した。mise が無いマシンでは、実行していないことを 1 行出して 0
    1  失敗した
    2  引数の誤り、ハーネスのリポジトリでない

詳細は {ref:docs/development.md#rust-のテスト}。"
    )
}

/// A stop before the end: (the one-line reason, the output to attach).
pub(super) type Stop = (String, Vec<String>);

/// A stop with nothing to attach.
pub(super) fn stop(why: String) -> Stop {
    (why, Vec::new())
}

/// The stages of `check` in order. A stage that cannot go on stops the whole with its reason (`Stop`). Otherwise the
/// result is the blocks to attach, which are empty when everything passed.
fn run_stages(
    scratch: &Path,
    mise: &Path,
    package_dir: Option<&Path>,
    timings: &mut Vec<String>,
) -> Result<Vec<String>, Stop> {
    let env = prepare::closed_scratch_env(scratch, mise).map_err(stop)?;
    let source = source_executable(package_dir).map_err(stop)?;
    let placed = prepare::place_executable(scratch, &source, package_dir.is_some(), timings).map_err(stop)?;
    let tree = prepare::init_clone(scratch, &placed, &env, timings)?;
    prepare::commit_init(&tree, &env)?;
    let bootstrap = tree.join(crate::githooks::ENTRY).to_string_lossy().into_owned();
    // The order is the order of running: the later ones look at what the earlier ones left, and the probe changes the
    // clone last.
    let blocks = vec![
        checks::run_check_hook(&bootstrap, &tree, &env, timings),
        checks::run_doctor(&bootstrap, &tree, &env, timings),
        checks::dirty_block(&status(&tree, &env)),
        checks::lacking_block(&checks::required_missing(&placed, &tree, &env)),
        checks::hook_block(&checks::hook_missing(&tree, &env)),
        checks::run_probe(&tree, &env, timings),
    ];
    Ok(blocks.into_iter().flatten().collect())
}

/// What `check` came to: whether it passed, a one-line result, and the output to attach when it fails.
struct Outcome {
    passed: bool,
    summary: String,
    attached: Vec<String>,
}

/// Builds and runs in a temporary directory. The stages, in order (`run_stages`): make the closed environment (`closed_scratch_env`), choose and place the
/// executable (`source_executable`, `place_executable`), make the clone and run `init` (`init_clone`), commit what it
/// wrote (`commit_init`), then run the checks in the clone (`run_check_hook`, `run_doctor`, `dirty_block`,
/// `lacking_block`, `hook_block`, `run_probe`). The one-line result is the times of the stages, or the reason when a stage
/// stopped the whole.
fn check(scratch: &Path, mise: &Path, package_dir: Option<&Path>) -> Outcome {
    let mut timings: Vec<String> = Vec::new();
    match run_stages(scratch, mise, package_dir, &mut timings) {
        Ok(blocks) => Outcome {
            passed: blocks.is_empty(),
            summary: timings.join("・"),
            attached: blocks,
        },
        Err((why, attached)) => Outcome {
            passed: false,
            summary: why,
            attached,
        },
    }
}

pub fn main(args: &[String]) -> i32 {
    let keep = args.iter().any(|arg| arg == "--keep");
    let mut package_dir: Option<PathBuf> = None;
    let mut unknown = Vec::new();
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--keep" => {}
            "--package-dir" => {
                let Some(dir) = args.get(index + 1) else {
                    eprintln!("--package-dir <harness のあるディレクトリ> を指定する");
                    return 2;
                };
                package_dir = Some(std::fs::canonicalize(dir).unwrap_or_else(|_| PathBuf::from(dir)));
                index += 1;
            }
            other => unknown.push(other.to_string()),
        }
        index += 1;
    }
    if !unknown.is_empty() {
        eprintln!(
            "知らない引数: {}（使い方: harness-only [--keep] [--package-dir <dir>]）",
            unknown.join(" ")
        );
        return 2;
    }
    let Some(mise) = pin::mise::find_mise() else {
        println!("harness-only: mise が無いので実行しない（インストール: https://mise.jdx.dev/）");
        return 0;
    };
    let mut scratch = match TempDir::new("agents-harness-only-") {
        Ok(dir) => dir,
        Err(err) => {
            println!("harness-only: 失敗（一時ディレクトリを作れない: {err}）");
            return 1;
        }
    };
    if let Err(err) = scratch.resolve() {
        println!("harness-only: 失敗（一時ディレクトリのパスを取得できない: {err}）");
        return 1;
    }
    let outcome = check(&scratch.path, &mise, package_dir.as_deref());
    let kept = if keep {
        format!(" 残した: {}", scratch.keep().display())
    } else {
        drop(scratch);
        String::new()
    };
    println!(
        "harness-only: {}（{}）{kept}",
        if outcome.passed { "成功" } else { "失敗" },
        outcome.summary
    );
    for block in &outcome.attached {
        println!("{block}");
    }
    i32::from(!outcome.passed)
}
