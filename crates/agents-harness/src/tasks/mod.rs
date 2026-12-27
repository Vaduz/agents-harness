//! `harness tasks`: which clone holds which Issue, and how far it has come, kept by the machine (→ docs/decisions/tasks.md#worker-の担当は-clone-ごとの追記だけの記録から読み機械で見る).

pub mod cli;
pub mod core;
pub mod io;

use crate::msg;
use cli::args::{Request, read_request};

/// The text of `harness tasks --help`.
pub fn description() -> String {
    msg!(
        "tasks.help",
        "Worker の担当（どの clone がどの Issue を持ち、今どの段階か）を、機械が記録する。割り当てと報告は、記録を書くことと相手へ伝えること（harness message の道）を 1 つのコマンドで行う。

    harness tasks assign <Issue> --worker <番号> [--note <着手条件>] [--body-file <パス> | --stdin] [--check]   Organizer: 割り当てて、Worker に伝える
    harness tasks reject <Issue> --reason <1 行> [--body-file <パス> | --stdin] [--check]   Organizer: 報告を差し戻して、Worker に伝える
    harness tasks accept <Issue> [--head <commit>] [--check]   Organizer: 報告を受け入れる（記録だけ。Worker には伝えない。PR の形では、PR が merge 済みのときだけ受け入れ、Worker の clone を既定のブランチへ戻す。報告の後に branch が進んだ head が merge された担当は、確認した merge 済みの head を --head（12 桁以上）で名指したときだけ受け入れる）
    harness tasks withdraw <Issue> [--reason <1 行>] [--check]   Organizer: 担当を取り下げる（付け替える前に。記録だけ）
    harness tasks report [<Issue>] [--summary <1 行>] [--body-file <パス> | --stdin] [--check]   Worker: 完了を報告して、Organizer に伝える（--summary・--body-file・--stdin のどれかが要る）
    harness tasks list [--json]                       Organizer の clone の隣にある Worker の clone ごとの担当と、そのセッションの今の状態
    harness tasks brief                               Worker: この clone の担当の、割り当てと直近の差し戻しの文を読む（新しいセッション・圧縮や再開の後に使う）

記録は、リポジトリごとに 1 つの追記だけのファイル（XDG_STATE_HOME の下。無ければ ~/.local/state の下の agents-harness/tasks/<リポジトリ>/events.jsonl）で、clone の外にある。
担当は clone に結び付き、今の担当は記録を頭から読んで決める（assigned・rejected は作業中、reported は報告済み、accepted・withdrawn は終了）。GitHub の assignee と label は使わない。
打った側の役割は、打った clone で決める（名前が、同じリポジトリの隣の clone の名前に、その clone が認める番号（max_workers + 1 以下。番号は 2 から数えるので、max_workers 個の Worker は 2〜max_workers + 1）を付けたもので、その隣の clone が Worker でなければ Worker。そういう読みが無ければ Organizer）。配置と AGENT_ROLE には頼らない。
機械で見ること: 終わっていない担当を持つ clone と、ほかの clone が持つ Issue への割り当ては断る。報告は、clone に commit していない変更か、どの remote にも無い commit が在れば断り、--summary・--body-file・--stdin のどれにも内容が無くても断る（--record-only は除く）。
PR の形（設定 [tasks] flow = \"pr\"。担当は割り当てたときの流れのまま進む）の担当は、割り当てのとき PR を作れるか（origin が GitHub か・gh が在るか・gh がそのリポジトリを読めるか）を見て、報告のとき、既定のブランチでない branch に居て push 済みか・既定のブランチの先頭を持つか・head と title と本文の合う OPEN の PR をちょうど 1 つ持つかを見る。差し戻しは PR の番号とアドレスを伝え、受け入れは、PR が報告した commit で merge 済みのときだけ。ハーネスは GitHub を読むだけで、PR を開く・review の comment・merge は、役割が gh で打つ。
伝えるのが先で、記録が後。伝えた後に記録を書けなかったときは、どの段まで済んだかと、記録だけを足す打ち方（--record-only <メッセージの id>）を出して止まる。そのまま打ち直すと二重に届く。
report の宛先は、Organizer の clone の中の生きているセッション（役割 organizer のセッションが先、無ければその clone のルートで動くもの）。役割を持たない手で起動したペインにも届き、別のリポジトリの Organizer には届かない。harness message --to organizer の意味は変わらない。
Codex の sandbox の中の report は、メッセージと記録を送り箱に残し、ターンの終わりに Stop の hook が届けて記録する（宛先は同じ決め方）。
--check は、同じ判断を通り、何も書かず、何も送らない。使うのは Claude 同士でも Codex でも同じ（メッセージの通知の規則は harness message --help）。
brief は、この clone の今の担当（作業中・報告済み）に結び付いたメッセージの本文を、送り手と時刻を添えて出す。宛先が前のセッションでも読め（harness message read は自分のメッセージだけ）、既読の記録は書かない。担当が無い・Organizer の clone では、出すものが無いと答える。
Issue は番号（先頭に # を付けてよい）か、GitHub を使わないリポジトリのための短い名札で書く。
終了コード: 受け付けたときは 0、断ったときは 1、引数の誤りは 2。"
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
        }) => cli::organizer::assign(&issue, worker, note, &common),
        Ok(Request::Reject { issue, reason, common }) => cli::organizer::reject(&issue, &reason, &common),
        Ok(Request::Accept { issue, check, head }) => cli::finish::finish(&issue, None, check, head.as_deref()),
        Ok(Request::Withdraw { issue, reason, check }) => cli::finish::finish(&issue, Some(reason), check, None),
        Ok(Request::Report { issue, summary, common }) => cli::report::report(issue.as_deref(), summary, &common),
        Ok(Request::List { json }) => cli::list::list(json),
        Ok(Request::Brief) => cli::brief::brief(),
        Err(message) => {
            eprintln!("{message}");
            2
        }
    }
}
