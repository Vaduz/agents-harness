//! `harness coverage`: measure the tests of the languages that are present, and stop a commit whose changed lines the
//! tests do not run (→ src/agents_harness/docs/code-checks.md#テストのカバレッジ).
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
        "リポジトリにある言語のテストのカバレッジを測り、commit で変えた行のテストが足りなければ終了コード 1 で終わる。

    harness coverage [--always] [--strict] [--install] [--parallel] [--lcov <ファイル>]

判定すること:
- 変えた行は、`git diff --cached` が追加した行。このうち、計測した行を数える。テストのコードと `[coverage] exclude` に当たるファイルは数えない。
- 数えた行のうちテストが実行した割合が `[coverage] min_changed`（既定 80）未満なら、実行していない行を出力する。
- 数えた行が `[coverage] min_lines`（既定 10）より少なければ判定しない。
- 全体の割合は参考として出力する。前の値は保存しない。
- 言語ごとの測り方の定義は、言語ガードの表（{ref:src/agents_harness/docs/code-checks.md#テストのカバレッジ}）にある。その言語が無いリポジトリでは何も出力しない。
- ツール（cargo-llvm-cov と llvm-tools）が無ければ測らず、インストールするコマンドを出力する。テストも実行しないので、`--always` を付けているときはそのことも出力する。

オプション:
    --always          変えた行が無くても測る（このコマンドがテストの実行を兼ねるとき）
    --strict          ツールが無いときと、commit の差分を読めないときも失敗にする（ツールを入れた CI 向け）
    --install         測る前に、無いツールをインストールする（[coverage] install = false なら何もしない）
    --lcov <ファイル>  測らずに、渡した lcov のレポートで判定する
    --parallel        Rust のテストの実行ファイルを複数同時に実行して測る（ハーネス自身の check --harness 用）

終了コード:
    0  下限を満たす、または判定しない
    1  下限を満たさない、測定が失敗した、レポートか `[coverage] exclude` の正規表現を読めない。--strict では、ツールが無いときと差分を読めないときも
    2  引数の誤り"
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
