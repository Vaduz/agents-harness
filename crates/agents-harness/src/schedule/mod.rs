//! `harness schedule`: requests that the watch delivers to the Organizer at fixed times, after the owner of the machine approves them (→ docs/decisions/schedule.md#決まった時刻の依頼は承認した定義だけを-organizer-へ文として届ける).

pub mod cli;
pub mod core;
pub mod io;

use crate::msg;
use cli::args::{Request, read_request};

/// The text of `harness schedule --help`.
pub fn description() -> String {
    msg!(
        "schedule.help",
        "決まった時刻の依頼を、watch が、そのリポジトリの Organizer へメッセージで届ける。届けるのは文だけで、ハーネスはコマンドもスクリプトも実行しない。

    harness schedule list [--json] [--check]   依頼と、承認したか、次の回、最後の結果（--check は設定の誤りだけを見る）
    harness schedule approve [--check]         承認を待つ依頼を、全文を見せて、端末で承認する（--check は何も書かない）

依頼は設定の [[schedule.items]] に書く: name・message と、at（\"HH:MM\"。days に曜日の並びも書ける）か every_hours（1・2・3・4・6・8・12）のどちらか。cron 式は読まない。時刻はマシンの地方時。
既定は依頼が 1 件も無いこと。[schedule] late_hours（既定 12）を過ぎた回は届けない。[watch] schedule = false で、watch の配信を止める。
承認: 依頼の文はリポジトリに commit されるので、持ち主が承認した定義（name・時刻・文の全部の hash）だけを届ける。新しい依頼と、直した依頼は、承認し直すまで届かない（watch が、変わるたびに 1 回だけ画面に出す）。
承認は、標準入力と標準出力がどちらも端末のときだけ受け付け、文の全文を見せてから yes を求める（エージェントの Bash の道具も、Claude Code の ! も、出力を取り込むので断られる。エージェントの外の、別のペインやシェルで打つ）。承認と配信の記録は、リポジトリごとに 1 つの追記だけのファイル（XDG_STATE_HOME の下。無ければ ~/.local/state の下の agents-harness/schedule/<リポジトリ>/events.jsonl）で、clone の外にある。
届く文は、頭の 1 行に、予定の名前と回・設定の依頼で持ち主が承認したこと・ユーザの指示ではないことを書き、罫線の間に文を置く。Organizer が busy のときは、メッセージの保留に任せる。逃した回は、最新の 1 回だけを届け、古い回は取り戻さない。
終了コード: 受け付けたときは 0、断ったとき・設定に誤りがあるときは 1、引数の誤りは 2。"
    )
}

/// The entry of `harness schedule`.
pub fn main(args: &[String]) -> i32 {
    match read_request(args) {
        Ok(Request::Help) => {
            println!("{}", description());
            0
        }
        Ok(Request::List { json, check }) => cli::list::list(json, check),
        Ok(Request::Approve { check }) => cli::approve::approve(check),
        Err(message) => {
            eprintln!("{message}");
            2
        }
    }
}
