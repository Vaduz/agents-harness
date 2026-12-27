//! `harness phases`: commands the repository's settings name, which the harness runs at fixed moments of the work of the agents, with no confirmation (→ docs/decisions/phases.md#決まった時点フェーズに回すコマンドを設定に書き確認なしで回す).

pub mod cli;
pub mod core;
pub mod io;

use crate::msg;
use cli::args::{Request, read_request};

/// The text of `harness phases --help`.
pub fn description() -> String {
    msg!(
        "phases.help",
        "決まった時点（フェーズ）で回すコマンドを、リポジトリが設定に書く。ハーネスが、その時点で、書いた順に 1 つずつ、確認なしで回す。

    harness phases list [--json] [--check]   フェーズごとに回すもの（--check は設定の誤りだけを見る）

フェーズは 4 つ。worker_add（harness workers add が、clone を用意した後、ペインを開く前）・worker_remove（harness workers remove が、ペインを閉じた後）・task_accept（harness tasks accept が、受け入れを記録した後。その clone のセッションが全部 idle のときだけ）・session_start（Claude のセッションの開始。Codex は回さない）。
設定は [[phase.<フェーズ>]] の表の配列: command と、label（呼び名。既定は command）・args・timeout_seconds（1〜3600。session_start は 1〜300。既定は 600、session_start は 60。過ぎれば子と一緒に止める）・required（既定 false）。既定はコマンドが無いこと。
コマンドは、対象の clone のルートで、その clone で mise env が解決する環境と HARNESS_PHASE・HARNESS_PHASE_LABEL・HARNESS_PHASE_CLONE・HARNESS_PHASE_ORGANIZER_ROOT（と、分かるとき HARNESS_PHASE_WORKER・HARNESS_PHASE_ISSUE）の変数で回る。shell は通さない。
失敗は、警告して元の操作を続ける。required = true の行の失敗だけが、その行で止め、元の操作を続けない（session_start には書けない）。成功は 1 行、失敗は終了コードか期限と出力の末尾 20 行と、全文を書いたファイル（XDG_STATE_HOME の下の agents-harness/phases/<リポジトリ>/。新しい方から 20 件を残す）を言う。
回す定義は、HEAD に commit した設定のものだけ（作業ツリーの書きかけは回さない）。Organizer の側の 3 つのフェーズは Organizer の clone の HEAD、session_start はそのセッションの clone の HEAD。設定に誤りがあるときは、理由を言って何も回さない。
**確認なしで回る**: 設定に書いたコマンドは、harness workers add・workers remove・tasks accept とセッションの開始で、確認なしで回る（許可の規則で確認なしに通る下位コマンドから、設定のコマンドが回る）。信頼していない由来のリポジトリでは、[[phase.*]] を読んでから使う。
終了コード: 0、設定に誤りがあるとき・読めないときは 1、引数の誤りは 2。"
    )
}

/// The entry of `harness phases`.
pub fn main(args: &[String]) -> i32 {
    match read_request(args) {
        Ok(Request::Help) => {
            println!("{}", description());
            0
        }
        Ok(Request::List { json, check }) => cli::list::list(json, check),
        Err(message) => {
            eprintln!("{message}");
            2
        }
    }
}
