//! Runs the linters chosen by the extensions of tracked files (`harness lint`. →
//! src/agents_harness/docs/languages.md#拡張子ごとの-linter).
//!
//! Which linter runs for which extension is defined by `LINTERS` in `crates/agents-harness/src/languages/linters.rs`. This module only
//! collects the targets, resolves the tools, launches them, and reports what was run and what was skipped. With no paths, all tracked files are targets.
//!
//! A missing tool does not fail the run: it prints one line with the install command and exits 0. Failing would block every
//! commit on a machine without the tools (right after a clone, or in CI). It fails only when a linter reports a finding.
//!
//! What was run and what was skipped is always printed. Without it, a clone with no tools installed could be read as "green, so the
//! checks passed" (when nothing was looked at).
//!
//! `--max-files` is the upper limit on the number of files handled in one run; above it nothing is run and that fact is returned (a limit so
//! that a large check is not started silently at the end of a turn. What is counted is the number actually passed to linters, not the number of edited files). 0 means no limit.
//!
//! `--install` installs the missing tools before running (the entry point for CI and for aligning by hand; with `[linters] install = false`
//! it does nothing). How to install is held in one place by `install` in languages, and the hook at the start of a session goes through the same code.

use super::launch::{install_absent, run_groups};
use super::report::{exit_code, print_over_limit, print_result};
use super::targets::{collect_targets, count_passed, over_limit, parse_max_files, positional, report_unreadable};
use crate::config;
use crate::languages;
use crate::msg;

pub fn description() -> String {
    msg!(
        "lint.help",
        "追跡ファイルの拡張子から決まる linter を実行し、指摘があれば終了コード 1 で終わる。

    harness lint [パス...] [--json] [--max-files N] [--install]

実行する linter:
- 拡張子と linter の対応の定義は、言語ガードの表（{ref:src/agents_harness/docs/languages.md#拡張子ごとの-linter}）にある。
- パスを指定しなければ、追跡ファイルの全部が対象。
- 設定の `[linters] skip` に書いた linter は実行しない。
- ツールが無い linter は実行せず、インストールするコマンドを出力する。これは失敗にしない。

オプション:
    --install       実行する前に、無いツールをインストールする（[linters] install = false なら何もしない）
    --max-files N   linter に渡すファイル数の合計が N を超えたら、何も実行せず、その件数を出力する。0 か指定なしは上限なし
    --json          結果を JSON で出力する

指定したパスが、ディレクトリを指すシンボリックリンクかサブモジュールのときは、読まずに除き、指摘にしない。

終了コード:
    0  指摘が無い（ツールが無い場合と、上限を超えた場合も含む）
    1  linter が指摘を返した、起動できない、300 秒で終わらない、または指定したパスのファイルを読み取れない（このときは何も実行しない）
    2  知らないフラグ"
    )
}

/// Runs the stages in order: collect the targets, stop above the limit, install the missing tools (`--install`), run the linters,
/// then print and return the exit code. The stages hand their results on as values and do not read each other's state.
pub fn main(args: &[String]) -> i32 {
    if let Some(code) = crate::args::refuse_args("lint", args) {
        return code;
    }
    let root = config::repo_root::root();
    let as_json = args.iter().any(|arg| arg == "--json");
    let given = positional(args);
    if report_unreadable(root, &given) {
        return 1;
    }
    let (targets, unreadable) = collect_targets(root, given);
    let groups = languages::linters::group(&targets);
    let total = count_passed(&groups);
    if over_limit(total, parse_max_files(args)) {
        print_over_limit(as_json, total);
        return 0;
    }
    if args.iter().any(|arg| arg == "--install") {
        install_absent(root, &groups, as_json);
    }
    let (rows, missing) = run_groups(root, &groups);
    print_result(as_json, &rows, &missing, unreadable);
    exit_code(&rows)
}
