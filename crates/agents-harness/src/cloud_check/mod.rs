//! `harness cloud-check`: the checks of a pull request, run in a Claude Code cloud session and read from the pull request (→ docs/decisions/tasks.md#pr-のチェックはクラウドのセッションで実行し印と-digest-の付いた結果を読む).

pub mod cli;
pub mod core;
pub mod io;

use crate::msg;
use cli::args::{Request, read_request};

/// The text of `harness cloud-check --help`.
pub fn description() -> String {
    msg!(
        "cloud_check.help",
        "Worker の PR のチェックを、Claude Code のクラウドのセッションで実行し、PR に届いた結果を読む。

    harness cloud-check request <Issue> [--also <コマンド>]...
    harness cloud-check session [<id か View のアドレス>] [--forget]
    harness cloud-check wait <Issue> [--timeout <分>]
    harness cloud-check run --pr <番号> --commit <40 桁> --nonce <16 桁> --step <コマンド>...

サブコマンド:
- request（Organizer）: 報告済みの担当の PR を送れるかを確認し、クラウドのセッションへ送るコマンドを表示する。何も起動せず、GitHub にも書かない。
- session（Organizer）: クラウドのセッションの id を、このマシンにだけ記録する。引数が無ければ表示し、--forget で消す。
- wait（Organizer）: 依頼した実行の結果が PR に届くまで待ち、判定して表示する。run_in_background で実行する。
- run: request が表示するコマンドで、クラウドのセッションが実行する。

実行するコマンドは、Organizer の clone に commit した [node] install（あれば）、[tasks] push_check、--also の順である。
設定 [tasks] pr_checks が cloud のリポジトリでだけ使える。

終了コード:
    0  成功（wait は、全部のコマンドが終了コード 0 で、依頼した commit のものだった）
    1  wait: コマンドが失敗した。request: 依頼を作っていない（セッションが記録されていない・PR が報告と違う など）ので、出力の指示に従う。コマンドの失敗ではない。session: 止めた
    2  引数の誤り
    3  クラウドのセッションの結果を使えない（wait が結果を読めないときを含む）。このマシンでチェックを実行する

詳しくは {ref:src/agents_harness/docs/multi-agent.md#チェックをクラウドのセッションで実行する} を参照。"
    )
}

/// The entry of `harness cloud-check`.
pub fn main(args: &[String]) -> i32 {
    match read_request(args) {
        Ok(Request::Help) => {
            println!("{}", description());
            0
        }
        Ok(Request::Ask { issue, also }) => cli::request::request(&issue, &also),
        Ok(Request::Session { given, forget }) => cli::session::session(given.as_deref(), forget),
        Ok(Request::Wait { issue, minutes }) => cli::wait::wait(&issue, minutes),
        Ok(Request::Run {
            pr,
            commit,
            nonce,
            steps,
        }) => cli::run::run(pr, &commit, &nonce, &steps),
        Err(message) => {
            eprintln!("{message}");
            2
        }
    }
}
