//! `harness coverage`: measure the tests of the languages that are present, and stop a commit whose changed lines the
//! tests do not run (→ src/agents_harness/docs/languages.md#テストのカバレッジ).
//!
//! The changed lines are the lines the commit adds, read from `git diff --cached`. The step therefore has to be started
//! with the environment of the git hook (the checks of a derived repository are; the harness's own stage sets
//! `git_env`), so that `GIT_INDEX_FILE` names the index of the commit being made. The measuring run itself is started
//! without the git variables.
//!
//! A missing tool does not fail the run: it prints one line with the install command and exits 0 (`--strict` makes it
//! exit 1, for a CI that has the tools). What was measured and what was not is always printed.
//!
//! A line that begins with `— ` is a notice that the runner of the checks before a commit shows even when the stage passed (the
//! measurement was not done, or part of it was left out); the two lines that report the normal case (no changed file of the
//! language, too few changed lines to judge) begin with `· ` so that they do not appear in every commit.

use super::language::run_language;
use super::scope;
use crate::{config, languages, msg};

pub fn description() -> String {
    msg!(
        "coverage.help",
        "在る言語のテストのカバレッジを測り、変えた行をテストが通っていない commit を止める。

    harness coverage [--always] [--strict] [--install] [--parallel] [--lcov <ファイル>]

言語ごとの測り方は言語ガードの表（{ref:src/agents_harness/docs/languages.md#テストのカバレッジ}）が正本。変えた行は
`git diff --cached` が足した行で、そのうち数えられる行（計測した行。テストのコードと `[coverage] exclude` に当たるファイルを除く）の
通った割合が `[coverage] min_changed` 未満なら 1 で終わり、通っていない行を出す。数えられる変えた行が `[coverage] min_lines` に
満たなければ判定しない。全体の割合は参考に出すだけで、前の値は保存しない。その言語が無いリポジトリでは何も出さない。
道具（cargo-llvm-cov と llvm-tools）が無いことでは落ちず、測っていないことと入れるコマンドを 1 行出して 0 で終わる。
`--always` は、変えた行が無くても測る（この工程がテストの実行を兼ねるとき）。`--strict` は、道具が無いときも 1 で終わる
（道具を入れた CI 向け）。`--install` は、測る前に足りない道具を入れる（`[coverage] install = false` なら何もしない）。
`--lcov` は、測らずに、渡したレポートで判定する。
`--parallel` は、このリポジトリ自身の `check --harness` のためのもので、Rust のテストの実行ファイルを複数同時に回して測る。"
    )
}

#[derive(Default)]
pub(super) struct Options {
    pub(super) always: bool,
    pub(super) strict: bool,
    pub(super) install: bool,
    pub(super) parallel: bool,
    pub(super) lcov: Option<String>,
}

fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut options = Options::default();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--always" => options.always = true,
            "--strict" => options.strict = true,
            "--install" => options.install = true,
            "--parallel" => options.parallel = true,
            "--lcov" => match iter.next() {
                Some(path) => options.lcov = Some(path.clone()),
                None => return Err(msg!("coverage.lcov_needs_path", "--lcov にはレポートのパスを渡す")),
            },
            other => return Err(msg!("coverage.unknown_argument", "知らない引数: {arg}", arg = other)),
        }
    }
    Ok(options)
}

pub fn main(args: &[String]) -> i32 {
    let options = match parse_args(args) {
        Ok(options) => options,
        Err(why) => {
            eprintln!("{why}");
            return 2;
        }
    };
    let root = config::repo_root::root();
    let scope = match scope::Scope::new(&languages::coverage::exclude()) {
        Ok(scope) => scope,
        Err(why) => {
            println!(
                "✗ {}",
                msg!(
                    "coverage.bad_exclude",
                    "[coverage] exclude の正規表現を読めない: {why}",
                    why = why
                )
            );
            return 1;
        }
    };
    let mut code = 0;
    for spec in languages::coverage::active(root) {
        code = code.max(run_language(root, spec, &options, &scope));
    }
    code
}
