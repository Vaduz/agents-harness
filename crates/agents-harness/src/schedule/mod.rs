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
        "決まった時刻の依頼を、watch が、そのリポジトリの Organizer にメッセージで送る。送るのは文だけで、ハーネスはコマンドもスクリプトも実行しない。

    harness schedule list [--json] [--check]
    harness schedule approve [--check]

サブコマンド:
- list: 依頼ごとの、承認の状態・次の回・最後の結果を表示する。
- approve: 承認を待つ依頼の全文を表示し、ターミナルで承認する。

設定（[[schedule.items]]）:
- name と message。
- at（\"HH:MM\"。days に曜日の並びも書ける）か every_hours（1・2・3・4・6・8・12）のどちらか 1 つ。cron 式は使えない。時刻はマシンの地方時。
- [schedule] late_hours（既定 12）時間を超えて遅れた回は送らない。
- [watch] schedule = false で、watch が送るのを止める。
書かなければ、依頼は無い。

承認:
- 持ち主が承認した定義（name・時刻・文の hash）だけを送る。新しい依頼と直した依頼は、承認し直すまで送らない。watch は、変わるたびに 1 回だけ画面に表示する。
- 標準入力と標準出力がどちらもターミナルのときだけ受け付ける。エージェントの Bash のツールと Claude Code の ! は出力を読み取るので止める。エージェントの外の、別のペインかシェルで実行する。

送り方:
- 文の前の 1 行に、依頼の名前と回、持ち主が承認した設定の依頼であること、ユーザの指示ではないことを書く。
- Organizer が busy のときは、メッセージの保留に任せる。
- 送らなかった回は、最新の 1 回だけを送る。

記録は、clone の外の、リポジトリごとの追記だけのファイル agents-harness/schedule/<リポジトリ>/events.jsonl（XDG_STATE_HOME の下。無ければ ~/.local/state の下）。

オプション:
    --check   list: 設定の誤りだけをチェックする。approve: 何も書かない
    --json    list の結果を JSON で出力する

終了コード:
    0  受け付けた
    1  止めた、または設定に誤りがある
    2  引数の誤り

詳しくは {ref:src/agents_harness/docs/configuration.md#dashboard-の設定は-watch-の節に書く} を参照。"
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
