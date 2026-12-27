//! `harness message`: messages between agent sessions, Claude and Codex in either direction
//! (→ docs/decisions/message.md#claude-と-codex-のメッセージは-harness-が中継し通知の-1-行だけをペインへ打つ, src/agents_harness/docs/multi-agent.md#メッセージの流れ).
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
        "Claude と Codex のセッションの間でメッセージを送る（どちら向きでも。送り手と宛先は、このマシンで生きている対話のセッション）。

    harness message send --to <宛先> [--reply-to <id>] [--check] [--body <文> | --body-file <パス>]   送る（どちらも無ければ標準入力）
    harness message read [<id>…] [--json]      自分宛てと自分が送ったメッセージを読む（id を省くと、自分宛てで読んでいないもの）
    harness message list [--pending] [--with <宛先>] [--json]   本文を除いた一覧

宛先 `--to` は、claude-<会話の id>・codex-<会話の id>・会話の id の先頭 8 桁以上（一意なとき）・organizer（送り手と同じ tmux セッションの Organizer）・
worker:<番号>（restart --worker と同じ数え方）・ペイン id（%17）のどれか。候補が複数・無い・自分・ペインが無いときは、理由を出して終了コード 1 で止める。
送り手は harness がプロセスから決める（--from は無い）。本文は 32 KiB まで。制御文字（改行と tab を除く）は断る。

送ると、本文は置き場（XDG_STATE_HOME の下。無ければ ~/.local/state の下の agents-harness/messages/）に書き、宛先が idle のときだけ、宛先のペインへ通知の 1 行を打つ。
本文は打たない。宛先が idle でないとき（busy・waiting・shell・状態が分からない）・コピーモード・直近 10 秒以内に人がキーを押したペインは、打たずに保留する。
保留したメッセージは、宛先の Stop の hook が後で通知する。Claude には hook message-wait（asyncRewake。待つ間に保留が現れたら Claude を動かす。非対話の claude -p では待たず、保留を 1 回だけ探す）、Codex には hook message-stop（ターンの終わりに送り箱を届け、idle になるのを待って通知の 1 行を打つ）。
Claude のターンが API の失敗で終わったときは、同じ message-wait が StopFailure で走り、1 分・5 分・15 分・1 時間の間隔を空けて、読んでいないメッセージの通知で Claude を動かす（続けて 5 回目の失敗からは動かさない）。
受け手は通知の 1 行にある id を harness message read で読み、返信は harness message send --to <送り手> --reply-to <id> で送る。
送り手が harness のメッセージ（送り箱の件を届けられなかった理由の答え）には返信できないので、read は返信のコマンドを出さない。元の件の --to を直して送り直す。
本文を --body に書くより、--body-file（Write で書いたファイル）か標準入力が安全。
--check は、送り手・宛先・すること（通知する・保留する・止める理由）を出し、何も書かない。ディレクトリも作らない。
Codex の sandbox の中では、宛先を解決も通知もできないので、送り箱（TMPDIR の下。無ければ /tmp の下の agents-harness-<uid>/outbox/）に 1 件残して 0 で終わる。
read と list は読むだけで、sandbox の中でも動く。/proc の無い OS（macOS）では、send は止める。
終了コード: 受け付けたとき（通知したか保留したか）は 0、止めたときは 1、引数の誤りは 2。"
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
