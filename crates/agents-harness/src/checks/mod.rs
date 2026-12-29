//! The runner of the checks run before a commit (`harness check`; C12, C13, and C30 of doctor).
//!
//! To launch it from outside, go through `harness check …` (in the harness repository,
//! `src/agents_harness/bin/bootstrap check …`). `hook` is the form launched by the tracked git hook, and is
//! `pre-commit` in a derived repository (where the version pin file exists) and the same as `--harness` in the harness
//! repository.
//!
//! What to run is `[git.pre_commit] steps` in `.config/agent-harness.toml`. This runner does not know languages. It
//! launches the command strings written in steps with the shell as they are (→
//! src/agents_harness/docs/languages.md#言語ガードとツール). It can be written in the same form for `bun run lint` in a Node
//! repository, `ruff check` in Python, or a tool that is neither.
//!
//! Only the following 3 were copied from the exporting source's pre-commit runner. The processing that waits while
//! watching the CPU and free memory, and the execution marks of other clones, are not brought over because they
//! presuppose running multiple clones in parallel on the same machine.
//!
//! - lane — steps in the same lane run in series in the written order, and different lanes in parallel. If heavy checks
//!   (tests, builds) and light checks (lint, types) are put in different lanes, the lighter one fails first.
//! - failFast — when one fails in a lane, the following ones of that lane are not started. Other lanes are not stopped
//!   (so that other failures can also be seen in one run).
//! - docs_only — narrows the steps run when the change is documentation-only. A step with `docs_only = true` runs even
//!   for a documentation-only change. A step without it is skipped.
//!
//! The runner, which does not know languages, holds 2 stages itself, run before the lanes and even if steps is empty:
//! whether the harness's wiring JSON can be read from the contents going into the commit (`wiring::WIRING_ID`; →
//! docs/decisions/checks.md#配線の-json-が読めない状態は-commit-前に止める), and whether the added lines look like they
//! hold a key (`keys::KEY_ID`; a finding starts no lane, so that no step prints the line; →
//! docs/decisions/checks.md#鍵の形をした行は-commit-前の検査の固定の工程が止める).
//!
//! The elapsed time is appended to `log/test/times-<mode>.jsonl`, one step per line (C30). With `--json`, the result of
//! that run is output as JSON.
//!
//! How to write a step (`[git.pre_commit] steps`):
//!
//! ```toml
//! steps = [
//!   { id = "lint",     cmd = "bun run lint",      lane = "static" },
//!   { id = "types",    cmd = "bun run typecheck", lane = "static" },
//!   { id = "unit",     cmd = "bun test ./src",    lane = "heavy"  },
//!   { id = "docs",     cmd = "...",               lane = "static", docs_only = true },
//! ]
//! ```
//!
//! ```toml
//! steps = [
//!   { id = "lint",     cmd = "bun run lint",      lane = "static" },
//!   { id = "types",    cmd = "bun run typecheck", lane = "static" },
//!   { id = "unit",     cmd = "bun test ./src",    lane = "heavy"  },
//!   { id = "docs",     cmd = "...",               lane = "static", docs_only = true },
//! ]
//! ```
//!
//! If `lane` is omitted, it is `"default"`. If `docs_only` is omitted, it is false.
//!
//! The `cmd` of `unit` is given the location of the tests. `bun test` with no arguments does not scan directories that
//! start with a dot, so the tests under `.agents/` are left out. Even when passing the location, `./` is needed if it
//! starts with a dot (→ src/agents_harness/docs/languages.md#ドットで始まるディレクトリを対象にする). That the example of
//! `[git.pre_commit] steps` in README.md passes in a derived repository is confirmed by `harness check-derived`
//! (`crates/agents-harness/src/devtools/check_derived.rs`) by actually committing.
//!
//! The source of truth for the list of stages of `--harness` (the harness's own checks) is placed in a Rust table
//! (`crates/agents-harness/src/checks/harness.rs`).
//!
//! The runner is split by what changes together: `steps` (what a stage is, and reading the stages from the settings), `plan`
//! (which stages to run in this execution, and the lanes), `mode` (the mode, and whether the checks are turned off), `launch`
//! (starting one stage), `excerpt` (what is shown of a long output), `kept` (the file that holds the whole of it), `run` (the lanes in series and in parallel, the wiring stage, the record of the elapsed time), `row`
//! (the result of a stage and its forms), `progress` (what is shown while the stages run), `report` (what is printed at the
//! end), and the existing `harness` (the table of `--harness`), `wiring` and `live`. This module keeps the description and the
//! entry point that put them in order.

mod excerpt;
mod harness;
mod kept;
mod keys;
mod launch;
mod live;
mod mode;
mod plan;
mod progress;
pub(crate) mod report;
mod row;
mod run;
mod steps;
mod wiring;

use crate::config::{self, defaults};
use crate::msg;
use report::Format;

pub fn description() -> String {
    msg!(
        "check.help",
        "commit の前に、設定ファイルに書いたコマンド（ステップ）を実行し、1 つでも失敗すれば終了コード 1 で終わる。

    harness check [pre-commit|all|hook] [--harness] [--plan] [--json] [-q]

実行するステップ:
- .config/agent-harness.toml の [git.pre_commit] steps に書いたコマンドを、そのままシェルで実行する。言語やツールは問わない。
- レーンは、設定の `lane` が同じステップのグループ。同じレーンのステップは書いた順に 1 つずつ実行し、違うレーンは並行して実行する。1 つ失敗すると、そのレーンの残りは実行しない。
- ほかに、固定のステップを先に 2 つ実行する。steps が空でも実行する。
  - wiring-json: commit に入る .claude/settings.json と .agents/hooks.json が JSON として読めるかを確認する。
  - key-check: 追加する行に API キーや秘密鍵の形をした値があれば、エラーにする。このときレーンは実行しない。[git.pre_commit] key_check = false で無効にできる。
- [git.pre_commit] enabled = false なら、固定のステップも含めて何も実行しない。--harness には適用されない。

モード（書かなければ pre-commit）:
    pre-commit   commit するファイルが .md と .txt だけなら、docs_only = true のステップだけを実行する
    all          常にすべてのステップを実行する
    hook         git のフックが使う。ハーネスを入れたリポジトリでは pre-commit、ハーネスのリポジトリでは --harness と同じ

オプション:
    --harness    ハーネス自身のチェックを実行する（ハーネスのリポジトリでだけ）。pre-commit と同じく、.md と .txt だけの commit ではステップを絞る
    --plan       何も実行せず、実行するレーンとステップを出力する
    --json       結果を JSON で標準出力に出す。進行状況は標準エラー出力に出る
    -q, --quiet  進行状況を出さず、最後に結果と、失敗したステップの出力だけを出す

出力:
- ステップの開始（▶）と終了（✓ 成功、✗ 失敗、— 実行していない、と所要時間）を 1 行ずつ出し、最後に失敗したステップの出力を出す。
- ターミナルの高さがレーンの数に足りるときは、開始の行の代わりに、レーンごとの 1 行をその場で更新する。
- ステップの出力（--json の output も同じ）が 6,000 バイトを超えるときは、先頭と末尾だけを出す。失敗したステップは、全文を保存したファイル（log/test/output/）の名前を示す。CI と、そのファイルを書けないときは、全文を出す。
- 所要時間は log/test/times-<モード>.jsonl に追記する。

終了コード:
    0  失敗したステップが無い
    1  失敗したステップがある
    2  引数の誤り（知らないフラグ、モードでない引数、2 つ目のモード、ハーネスのリポジトリ以外での --harness）

詳しくは {ref:src/agents_harness/docs/checks.md#commit-前のチェック} を参照。"
    )
}

/// Runs `harness check` and returns the exit code.
///
/// The stages, in order: `refuse_args` (an unknown flag stops with the exit code 2 before anything runs), `mode::select` (reads the mode, and refuses `--harness` outside the harness repository);
/// `mode::is_disabled` (the checks turned off in the settings end the run, except for the `harness` mode); `plan::choose`
/// (chooses the stages; `--plan` with no stage prints a note and ends); `plan::group_lanes` (`--plan` prints the plan and
/// ends); `run::run_stages` (runs the wiring stage and the lanes); `report::report` (prints the results; the exit code is 1 if
/// any stage failed).
pub fn main(args: &[String]) -> i32 {
    if let Some(code) = crate::args::refuse_args("check", args) {
        return code;
    }
    let root = config::repo_root::root();
    let mode = match mode::select(root, args) {
        Ok(mode) => mode,
        Err(code) => return code,
    };
    let format = if args.iter().any(|arg| arg == "--json") {
        Format::Json
    } else {
        Format::Text
    };
    let quiet = args.iter().any(|arg| arg == "-q" || arg == "--quiet");
    let planning = args.iter().any(|arg| arg == "--plan");
    let values = config::section::values("git", &defaults::defaults("git"));
    if mode::is_disabled(&mode, &values) {
        println!("{}", mode::disabled_text());
        return 0;
    }
    let chosen = plan::choose(root, &mode, &values);
    let idle = chosen.idle();
    if let Some(why) = idle
        && planning
    {
        println!("{}", report::no_steps(why));
        return 0;
    }
    let lanes = plan::group_lanes(chosen.steps);
    if planning {
        println!("{}", report::plan_text(&mode, &lanes, &run::fixed_ids(&values), format));
        return 0;
    }
    let progress = progress::Progress::new(progress::Sink::of(format, quiet), &lanes, live::terminal_size());
    let results = run::run_stages(root, &mode, &lanes, &values, &progress);
    let failed = report::report(&results, idle, format, progress.sink);
    i32::from(!failed.is_empty())
}
