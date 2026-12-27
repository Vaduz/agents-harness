//! `harness tmp-clean`, and what `harness restart` runs after a Worker's pane is handed to tmux: deleting the working directories of a Worker whose task is over (→ docs/decisions/tmp-clean.md#担当が終わった-worker-の作業用のディレクトリは破棄する).
//!
//! The deletion is a function of its own, not a part of `restart`: `core` decides what may go (no files are read), `io` reads the directory, the sessions and git and removes, and `cli` says what it did. `restart` and
//! `harness tmp-clean` both call `cli::run::run`, and so can anything that ends a task without a restart.

pub mod cli;
pub mod core;
pub mod io;

use crate::msg;
use cli::args::{Request, read_request};

/// The text of `harness tmp-clean --help`.
pub fn description() -> String {
    msg!(
        "tmp_clean.help",
        "担当が終わった Worker の clone の作業用のディレクトリ（tmp/claude-<8 桁>-<作業名>/）を、会話が終わっているものだけ消す。

    harness tmp-clean --worker <番号> [--check]   Organizer が Worker の clone を指して打つ
    harness tmp-clean [--check]                   今の clone（Worker の clone）の分

消すのは、担当が終わった（受け入れた・取り下げた）Worker の clone の tmp/ の直下で、実体のディレクトリ・名前が claude-<8 桁>-<作業名>・git が追跡するファイルを含まない・名前の 8 桁が、今動いているどの会話の id（の先頭 8 桁）とも違うもの。/clear の後は、プロセスが生きたまま会話の id が変わるので、プロセスの生死でなく会話の id で決める。
残すのは、動いている会話のもの・追跡するファイルを含むもの・claude- で始まらない名前（日付の形・人が置いた素材）・symlink。担当が作業中・差し戻し・報告済み・記録なしの clone と、Organizer の clone では何も消さない。セッションの会話の id を読めないときも何も消さない。
--check は消すものを出すだけで、消さない。設定の [harness] worker_tmp_clean が false なら消さない。Organizer が Worker のペインを新しい会話として再起動する harness restart（Issue を閉じた後と、新しく始め直すとき）も、ペインを tmux へ渡した後に、同じものを回す。
終了コード: 0、設定かセッションを読めない・消せなかったものが在るときは 1、引数の誤りは 2。"
    )
}

/// The entry of `harness tmp-clean`.
pub fn main(args: &[String]) -> i32 {
    match read_request(args) {
        Ok(Request::Help) => {
            println!("{}", description());
            0
        }
        Ok(Request::Clean { worker, check }) => cli::point::run_pointed(worker, check),
        Err(code) => code,
    }
}
