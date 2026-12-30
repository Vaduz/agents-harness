//! `harness stats`: what the events log and the tasks log add up to (→ docs/decisions/events.md#watch-は構造を持つイベントの記録を-clone-の外に月ごとのファイルで書く).

pub mod cli;
pub mod core;
pub mod io;

use crate::msg;
use cli::args::{Request, read_request};

/// The text of `harness stats --help`.
pub fn description() -> String {
    msg!(
        "stats.help",
        "watch が書いたイベントの記録と担当の記録（harness tasks）を集計して、表と HTML のファイルに出力する。

    harness stats [--days <N> | --since <YYYY-MM-DD> [--until <YYYY-MM-DD>]] [--all] [--only <issues|sessions|waiting|quota>]... [--html <パス>]

出力する表:
- issues: Issue ごとの所要。割り当てから受け入れまでの時間、差し戻しの回数、報告から受け入れまでの時間と、その間に担当の clone のセッションが使ったトークン。
- sessions: セッションの 1 日。セッションと日ごとの busy・waiting・idle・shell・unknown の時間。
- waiting: ユーザ待ち。waiting の時間の合計と、長い順の一覧。Codex は waiting を観測できない。
- quota: クォータの推移。ウィンドウごとの % の推移と、その間に同じ backend のセッションが使ったトークン。

対象:
- 期間の既定は、今日を含む最近の 7 日。--since と --until はローカルの日付で、--until の日を含む。
- 既定は、コマンドを実行したリポジトリ。Issue はそのリポジトリの担当の記録から読む。セッションは、そのリポジトリの記録に名前のある会話と、名前の無い会話のうちそのリポジトリの clone の下で動いていたもの。別の持ち主の記録に名前のある会話は数えない。
- clone を移す前のセッションは、記録に名前の無いもの（会話を保管していない、または保管の前に終わった）を、--all なしでは数えない。
- --all で、表の中の別々の clone が同じディレクトリ名のときは、親のディレクトリ名を付けて表示する。

オプション:
    --days <N>                         最近の N 日
    --since <日付> [--until <日付>]    期間（--days とは一緒に使えない）
    --all                              このマシンのすべてのリポジトリ
    --only <表>                        表を絞る（複数回指定できる）
    --html <パス>                      同じ内容を 1 つの HTML のファイルに書く。外部のスクリプト・スタイル・フォント・画像を読まないので、ネットワークが無くても同じに表示される

記録の読み方:
- 記録は watch が書く。このマシンで同時に 1 つの watch だけが書く。場所は agents-harness/events/<年>-<月>.jsonl（XDG_STATE_HOME の下。無ければ ~/.local/state の下）。
- 記録が始まる前の時間は、0 ではなく「記録が無い」と出る。始まりの時刻は表に出る。
- watch が無かった時間は「観測していない」とし、busy・waiting・idle のどれにも数えない。
- 会話の記録が無いか読めないトークンは、0 ではなく「読めない」と出る。トークンは Claude の subagent を含まない。
- --html のパスのほかには、何も書かない。

終了コード:
    0  出力した
    1  ファイルを書けない
    2  引数の誤り"
    )
}

/// The entry of `harness stats`.
pub fn main(args: &[String]) -> i32 {
    match read_request(args) {
        Ok(Request::Help) => {
            println!("{}", description());
            0
        }
        Ok(Request::Run(options)) => cli::run::stats(&options),
        Err(message) => {
            eprintln!("{message}");
            2
        }
    }
}
