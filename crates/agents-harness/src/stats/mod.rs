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
        "watch が書いたイベントの記録と、担当の記録（harness tasks）から、次の 4 つを集計して表に出す。

    harness stats [--days <N> | --since <YYYY-MM-DD> [--until <YYYY-MM-DD>]] [--all] [--only <issues|sessions|waiting|quota>]... [--html <パス>]

  issues     Issue ごとの所要: 割り当てから受け入れまでの時間・差し戻しの回数・報告から受け入れまでの時間と、その間に担当の clone のセッションが使ったトークン
  sessions   セッションの 1 日: セッションごと・日ごとの busy・waiting・idle・shell・unknown の時間
  waiting    ユーザ待ち: waiting にいた時間の合計と、長かった順の一覧（Codex は waiting を観測できない）
  quota      quota の推移: ウィンドウごとの % の推移と、その間に同じ backend のセッションが使ったトークン

期間は、既定が今日を含む最近の 7 日（--days で変える）。--since と --until は、ローカルの日付で、--until の日を含む。
対象は、既定が打ったリポジトリで、--all でマシン全体。--only で表を絞る（複数回指定できる）。
--html <パス> は、同じ内容を 1 つの HTML のファイルに書く。グラフはファイルの中に埋め込み、外部のスクリプト・スタイル・フォント・画像を読まないので、ネットワークの無い所で開いても同じに見える。

記録は watch が書く（マシンの上で同時に 1 つの watch だけ。XDG_STATE_HOME の下。無ければ ~/.local/state の下の agents-harness/events/<年>-<月>.jsonl）。記録が始まった時刻が表に出て、それより前の時間は 0 ではなく「記録が無い」と出る。
watch が居なかった時間は「観測していない」として、busy・waiting・idle のどれにも数えない。会話の記録が無い・読めないトークンは 0 ではなく「読めない」と出す。トークンは Claude の subagent を含まない。
読むだけで、何も書かない（--html のパスを除く）。終了コード: 0、書けなかったときは 1、引数の誤りは 2。"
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
