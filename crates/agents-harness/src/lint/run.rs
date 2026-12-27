//! Runs the linters chosen by the extensions of tracked files (`harness lint`. →
//! src/agents_harness/docs/languages.md#拡張子から-linter-を決める).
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
use super::targets::{collect_targets, count_passed, over_limit, parse_max_files, positional};
use crate::config;
use crate::languages;
use crate::msg;

pub fn description() -> String {
    msg!(
        "lint.help",
        "追跡ファイルの拡張子から決まる linter を回す。

    harness lint [パス...] [--json] [--max-files N] [--install]

どの拡張子でどれを回すかは言語ガードの表（{ref:src/agents_harness/docs/languages.md#拡張子から-linter-を決める}）が正本。
パスを渡さなければ追跡ファイル全部。道具が無いことでは落ちず、入れるコマンドを 1 行出して 0 で終わる。落ちるのは
linter が指摘を返したときだけ。`--max-files` は 1 回に掛ける件数の上限（超えたら回さない。0 なら上限なし）。
`--install` は、回す前に足りない道具を入れる（`[linters] install = false` なら何もしない）。"
    )
}

/// Runs the stages in order: collect the targets, stop above the limit, install the missing tools (`--install`), run the linters,
/// then print and return the exit code. The stages hand their results on as values and do not read each other's state.
pub fn main(args: &[String]) -> i32 {
    if let Some(code) = crate::args::refuse_unknown_flag("lint", args) {
        return code;
    }
    let root = config::repo_root::root();
    let as_json = args.iter().any(|arg| arg == "--json");
    let (targets, unreadable) = collect_targets(root, positional(args));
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
