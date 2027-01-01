//! `harness tasks`: which clone holds which Issue, and how far it has come, kept by the machine (→ docs/decisions/tasks.md#worker-の担当は-clone-ごとの追記だけの記録から読み機械で見る).

pub mod cli;
pub mod core;
pub mod io;

use crate::msg;
use cli::args::{Request, WorkerRef, read_request};

/// The text of `harness tasks --help`.
pub fn description() -> String {
    msg!(
        "tasks.help",
        "Worker の担当（どの clone がどの Issue を持ち、今どの段階か）を記録し、割り当て・報告・差し戻しを相手に送る。

    harness tasks assign <Issue> --worker <番号|cloud-番号> [--note <着手条件>] [--body-file <パス> | --stdin] [--check]
    harness tasks reject <Issue> --reason <1 行> [--body-file <パス> | --stdin] [--check]
    harness tasks accept <Issue> [--head <commit>] [--check]
    harness tasks withdraw <Issue> [--reason <1 行>] [--check]
    harness tasks report [<Issue>] [--summary <1 行>] [--body-file <パス> | --stdin] [--check]
    harness tasks report <Issue> --mark <mark> [--question | --blocked] [--summary <1 行>] [--body-file <パス> | --stdin] [--check]
    harness tasks take <Issue> [--wait <分>] [--check]
    harness tasks list [--json]
    harness tasks brief

サブコマンド:
- assign（Organizer）: 割り当てを Worker に送り、記録する。
- reject（Organizer）: 差し戻す理由を Worker に送り、担当を作業中に戻す。
- accept（Organizer）: 報告を受け入れ、担当を終了にする。Worker には何も送らない。
- withdraw（Organizer）: 担当を取り下げる。別の clone に割り当て直す前に使う。Worker には何も送らない。
- report（Worker）: 完了を Organizer に報告する。--summary・--body-file・--stdin のどれかが要る。
- take（Organizer）: クラウドの Worker が Issue に書いた報告・質問・停止の連絡を読む。報告は確認して記録する。
- list: Worker の clone ごとの担当と、そのセッションの今の状態を表示する。
- brief（Worker）: この clone の担当の、割り当てと直近の差し戻しのメッセージを表示する。新しいセッションや、圧縮・再開の後に使う。

Organizer と Worker の区別:
- コマンドを実行した clone で決まる。同じリポジトリの隣の clone の名前に番号を付けた名前の clone は Worker の clone、それ以外は Organizer の clone。番号は、その隣の clone の設定で 1 以上 [launch] max_workers + 1 以下（Worker の番号は 2 から割り当てる）か、その clone の tmux の配置に書いた番号。それ自身が Worker の clone である隣の clone は、Organizer の clone にならないので、その名前に番号を付けた clone は Worker の clone と判定しない。
- AGENT_ROLE と、tmux のどのペインで実行したかは使わない。

チェックすること:
- 終わっていない担当を持つ clone への割り当てと、別の clone が持つ Issue の割り当ては止める。
- 報告は、clone に commit していない変更か、どの remote にも無い commit があれば止める。

クラウドのセッションの Worker（harness workers add --cloud）:
- assign と reject は、記録にあるセッションに claude -p … --cloud <id> で本文を送る。別の Issue を受け持ったセッションには、先に /clear を送る。clone を持たない担当なので、PR の形だけで使える。
- reject は、take が受け付けなかった報告があるときは、作業中の担当にも使える。
- 質問と停止の連絡への返事は、take が表示する claude -p の行で送る（何も記録せず、mark は変わらない）。
- 本文は mark を持つ。Worker は、クラウドのセッションで report <Issue> --mark <mark> を実行して、表示された gh api の行で Issue に comment する。
- take は、関係者が書いた、今の mark の最後の comment を読む。報告は report と同じ条件を確認して記録する。--wait は届くまで待つ。watch の GitHub の知らせが届くと分かるとき以外は付ける。
- take の終了コード: 0 報告を記録した、1 止めた、3 まだ届いていないか確認できなかった、4 質問か停止の連絡。

PR の形（設定 [tasks] flow = \"pr\"）の担当は、次もチェックする。担当は、割り当てたときの形のまま進む。
- assign: origin が GitHub のリポジトリで、gh がそれを読める。
- report: 既定のブランチでない branch を push してあり、その branch が既定のブランチの先頭を含む。head・base・title・本文が条件を満たす OPEN の PR がちょうど 1 つある。
- reject: PR の番号とアドレスをメッセージに入れる。
- accept: PR が、報告した commit で merge 済みである。報告の後に進んだ head が merge されたときは、確認した head を --head（12 桁以上）で指定する。
- accept の後: Worker の clone を、何も失わないときは既定のブランチに戻す。戻さないときは、Worker が実行するコマンドを表示する。
- GitHub は読むだけで、PR の作成・review・merge は、各自が gh で行う。

送信と記録:
- メッセージを送ってから記録する。
- 送った後に記録できなければ、記録だけを足すコマンド（--record-only <メッセージの id>）を表示して終了コード 1 で終わる。同じコマンドをそのまま実行すると、メッセージが 2 回送られる。
- report の宛先は、Organizer の clone で動いているセッション（役割 organizer のセッションを優先する）。
- Codex の sandbox の中では、report・list・brief だけが使える。report はメッセージと記録を送り箱に残し、ターンの終わりにフックが送って記録する。

オプション:
    --check      同じ判断をして、すること（または止める理由）を表示する。何も書かず、何も送らない
    --record-only <id>   assign・reject・report で、メッセージを送らずに記録だけを足す
    --json       list の結果を JSON で出力する

Issue は番号（先頭の # は付けてもよい）か、GitHub を使わないリポジトリでは短い名前で書く。
記録は、clone の外の、リポジトリごとの追記だけのファイル agents-harness/tasks/<リポジトリ>/events.jsonl（XDG_STATE_HOME の下。無ければ ~/.local/state の下）。

終了コード:
    0  受け付けた
    1  止めた
    2  引数の誤り

詳しくは {ref:src/agents_harness/docs/multi-agent.md#割り当てと報告} を参照。"
    )
}

/// The entry of `harness tasks`.
pub fn main(args: &[String]) -> i32 {
    match read_request(args) {
        Ok(Request::Help) => {
            println!("{}", description());
            0
        }
        Ok(Request::Assign {
            issue,
            worker,
            note,
            common,
        }) => match worker {
            WorkerRef::Clone(number) => cli::organizer::assign(&issue, number, note, &common),
            WorkerRef::Cloud(name) => cli::cloud::assign(&issue, &name, note, &common),
        },
        Ok(Request::Reject { issue, reason, common }) => cli::reject::reject(&issue, &reason, &common),
        Ok(Request::Accept { issue, check, head }) => cli::finish::finish(&issue, None, check, head.as_deref()),
        Ok(Request::Withdraw { issue, reason, check }) => cli::finish::finish(&issue, Some(reason), check, None),
        Ok(Request::Report { issue, summary, common }) => cli::report::report(issue.as_deref(), summary, &common),
        Ok(Request::CloudReport {
            issue,
            mark,
            kind,
            summary,
            common,
        }) => cli::cloud_report::write(&issue, &mark, kind, summary, &common),
        Ok(Request::Take { issue, wait, check }) => cli::take::take(&issue, wait, check),
        Ok(Request::List { json }) => cli::list::list(json),
        Ok(Request::Brief) => cli::brief::brief(),
        Err(message) => {
            eprintln!("{message}");
            2
        }
    }
}
