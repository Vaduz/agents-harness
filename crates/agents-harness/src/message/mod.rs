//! `harness message`: messages between agent sessions, Claude and Codex in either direction
//! (→ docs/decisions/message.md#claude-と-codex-のメッセージは-harness-が中継し通知の-1-行だけをペインへ打つ, src/agents_harness/docs/multi-agent.md#codex-とのメッセージ).
//!
//! `send` writes a message to a store shared by the clones of the machine and types one fixed line into the target's pane when the target is idle; the target reads the body with `read`, so the body
//! is never typed and never taken for something the user wrote. `list` shows what the reader sent and received. The work is split as `watch` is: `core` is the pure part, `io` touches the machine,
//! and `cli` reads the arguments and runs one verb each.

pub mod cli;
pub mod core;
pub mod io;

use crate::msg;

use cli::args::{Request, read_request};

/// The text of `harness message --help`.
pub fn description() -> String {
    msg!(
        "message.help",
        "このマシンで動いている Claude と Codex のセッションの間で、メッセージを送る。

    harness message send --to <宛先> [--reply-to <id>] [--check] [--body <文> | --body-file <パス>]
    harness message read [<id>…] [--json]
    harness message list [--pending] [--with <宛先>] [--json]

サブコマンド:
- send: 送る。--body も --body-file も無ければ、標準入力を本文にする。
- read: 自分宛てのメッセージと、自分が送ったメッセージを表示する。id を省くと、自分宛てで読んでいないもの。
- list: 本文を除いた一覧を表示する。

宛先（--to）は、次のどれか:
- claude-<会話の id>、codex-<会話の id>
- 会話の id の先頭 8 桁以上（1 つに決まるとき）
- organizer（送り手と同じ tmux セッションの Organizer）
- worker:<番号>（restart --worker と同じ番号）
- ペイン id（%17）
宛先が無い・複数ある・自分自身・ペインが無いときは、送らずに終了コード 1 で終わる。

通知:
- 本文は、clone の外のファイル（agents-harness/messages/。XDG_STATE_HOME の下、無ければ ~/.local/state の下）に書く。ペインには入力しない。
- 宛先が Claude で、メッセージを待つフックが動いているときは、ペインには何も入力せず、保留する。そのフックが、宛先が idle ならすぐ、busy なら進行中のターンの中で、AskUserQuestion のダイアログを開いていれば閉じた後に、通知する。
- それ以外で宛先が idle なら、宛先のペインに通知の 1 行を入力する。
- それ以外で、宛先が idle でない・ペインがコピーモード・直近 10 秒以内に人がキーを押した、のどれかなら、保留する。保留したメッセージは、宛先のフックが後で通知する。
- 宛先の Claude のターンが API の失敗で終わったときは、1 分・5 分・15 分・1 時間の間隔を空けて、読んでいないメッセージを通知する。5 回目の連続した失敗からは通知しない。
- 非対話の実行（claude -p）では、実行の間に届いたメッセージがターンを 1 つ増やし、テキストの出力が変わることがある。

返信:
- 受け手は、通知の 1 行にある id を harness message read で読み、harness message send --to <送り手> --reply-to <id> で返信する。
- 送り手が harness のメッセージには返信できない。元のメッセージの --to を直して送り直す。

制限:
- 送り手は、プロセスから決める（--from は無い）。
- 本文は 32 KiB まで。改行と tab を除く制御文字は使えない。
- /proc の無い OS（macOS）では、send できない。read と list は使える。

Codex の sandbox の中:
- send は、送り箱（TMPDIR の下、無ければ /tmp の下の agents-harness-<uid>/outbox/）に 1 件残して終了コード 0 で終わる。sandbox の外のフックが宛先を決めて通知する。
- read と list は、そのまま使える。

オプション:
    --check      send で、送り手・宛先・すること（通知・保留）か止める理由を表示し、何も書かない
    --pending    list で、保留中のものだけを表示する
    --with <宛先>   list で、その相手とのものだけを表示する
    --json       read と list の結果を JSON で出力する

本文は、--body に書くより、--body-file（Write で書いたファイル）か標準入力で渡す。shell が本文を解釈しない。

終了コード:
    0  受け付けた（通知したか保留した）
    1  止めた
    2  引数の誤り

詳しくは {ref:src/agents_harness/docs/multi-agent.md#codex-とのメッセージ} を参照。"
    )
}

/// The entry of `harness message`.
pub fn main(args: &[String]) -> i32 {
    match read_request(args) {
        Ok(Request::Help) => {
            println!("{}", description());
            0
        }
        Ok(Request::Send(request)) => cli::send::run(&request),
        Ok(Request::Read { ids, json }) => cli::read::run(&ids, json),
        Ok(Request::List { pending, with, json }) => cli::list::run(pending, with.as_deref(), json),
        Err(message) => {
            eprintln!("{message}");
            2
        }
    }
}
