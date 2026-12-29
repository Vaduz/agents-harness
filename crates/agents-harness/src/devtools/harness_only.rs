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
        "実行ファイルを入れて init しただけの clone で、check（hook）と doctor が通るかを見る（{ref:docs/development.md#commit-前のチェック}）。

    harness harness-only [--keep] [--package-dir <dir>]

ハーネスの検査と点検が、派生リポジトリが自分で置くもの（seed に当たる README・AGENTS.md・CI など）を前提に
していないかを機械で見る。前提にしていると、ハーネスを入れただけの clone で落ちる。

1. 一時ディレクトリに mise の置き場を閉じ（ネットワークに出ない）、固定するバージョンの置き場（installs の下の
   github-vaduz-agents-harness/<バージョン>/harness。mise の github の backend が入れる形）に、この実行ファイルを置く。
2. その置き場の実行ファイルで、一時ディレクトリの空の git の clone に init する。init は conf.d にバージョンを書き、届ける
   ファイルと bootstrap を置く。
3. 届けたものを commit し、その clone の bootstrap から check hook（git の pre-commit と同じ）と doctor を回す。check が 0 で
   終わり、doctor の fail が 0 で、どちらも clone を汚さないことを見て、結果を 1 行にまとめる。届けるファイルが必ず含む種類
   （置き場の実行ファイルの照合）と、git の hook の向き（core.hooksPath）も見る。
4. 必ず失敗する step を設定に足した commit を、git の hook を通して打ち、止まることを見る（commit 前の検査が bootstrap
   越しに回っていることの確認）。試した後は設定と変更を戻す。

`--package-dir <dir>` を渡すと、この実行ファイルの代わりに <dir>/harness を置き場に置く。判定表が、振る舞いを壊した
実行ファイルで落ちることを見るための口。

mise が無いマシンでは 1 行知らせて 0 で終わる（道具が無いマシンで赤くしない）。ハーネスのリポジトリでだけ回る（入口の開発用の
下位コマンド）。使う一時ディレクトリは終わったら消す（`--keep` なら残して場所を出す）。"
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
                    eprintln!("--package-dir <harness の在る置き場> を渡すこと");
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
        println!("harness-only: mise が無いので回さない（入れる: https://mise.jdx.dev/）");
        return 0;
    };
    let mut scratch = match TempDir::new("agents-harness-only-") {
        Ok(dir) => dir,
        Err(err) => {
            println!("harness-only: 落ちた（一時ディレクトリを作れない: {err}）");
            return 1;
        }
    };
    if let Err(err) = scratch.resolve() {
        println!("harness-only: 落ちた（一時ディレクトリを引けない: {err}）");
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
        if outcome.passed { "通った" } else { "落ちた" },
        outcome.summary
    );
    for block in &outcome.attached {
        println!("{block}");
    }
    i32::from(!outcome.passed)
}
