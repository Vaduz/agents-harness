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
        "設定に書いたコマンドを、決まった時点（フェーズ）で、確認を求めずに実行する。phases list は、各フェーズで実行するコマンドを表示し、何も実行しない。

    harness phases list [--json] [--check]

フェーズ:
- worker_add: harness workers add が clone を用意した後、ペインを開く前。
- worker_remove: harness workers remove がペインを閉じた後。
- task_accept: harness tasks accept が受け入れを記録した後。その clone のセッションがすべて idle のときだけ。
- session_start: Claude のセッションの開始。Codex では実行しない。

設定（[[phase.<フェーズ>]] の配列の 1 件ごと）:
- command（必須）、label（表示する名前。既定は command）、args
- timeout_seconds: 1〜3600（session_start は 1〜300）。既定は 600（session_start は 60）。過ぎると、子プロセスと一緒に停止する。
- required: 既定は false。
書かなければ、何も実行しない。

実行のしかた:
- HEAD に commit した設定だけを使う。worker_add・worker_remove・task_accept は Organizer の clone の HEAD、session_start はそのセッションの clone の HEAD。
- 書いた順に 1 つずつ、対象の clone のルートで実行する。shell は使わない。
- 環境は、その clone で mise env が解決するものと、HARNESS_PHASE・HARNESS_PHASE_LABEL・HARNESS_PHASE_CLONE・HARNESS_PHASE_ORGANIZER_ROOT。分かるときは HARNESS_PHASE_WORKER・HARNESS_PHASE_ISSUE も渡す。
- 設定に誤りがあると、理由を表示して何も実行しない。
- 失敗は警告して、元の操作を続ける。required = true の行が失敗すると、後の行を実行せず、元の操作も止める。session_start には required = true を書けない。
- 成功は 1 行で出す。失敗は、終了コードかタイムアウト、出力の末尾 20 行、全文を書いたファイルを出す。ファイルは agents-harness/phases/<リポジトリ>/（XDG_STATE_HOME の下）で、新しい 20 件を残す。

注意: 設定に書いたコマンドは、確認を求めずに実行される。harness workers add・workers remove・tasks accept は許可の規則で確認なしに通る。信頼していないリポジトリでは、使う前に [[phase.*]] を読む。

モードとオプション:
    --check   設定の誤りだけをチェックする
    --json    結果を JSON で出力する

終了コード:
    0  成功
    1  設定に誤りがある、または読めない
    2  引数の誤り

詳しくは {ref:src/agents_harness/docs/configuration.md#決まった時点で回すコマンドは-phase-に書く} を参照。"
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
