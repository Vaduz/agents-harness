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
        "担当が終わった Worker の clone の作業用のディレクトリのうち、会話が終わっているものを削除する。

    harness tmp-clean --worker <番号> [--check]
    harness tmp-clean [--check]

対象の clone:
- --worker を指定すると、その番号の Worker の clone（Organizer が使う）。
- 省くと、コマンドを実行した clone（Worker の clone）。

削除するもの（tmp/ の直下で、次をすべて満たすもの）:
- symlink でないディレクトリで、名前が claude-<8 桁>-<作業名>。
- git が追跡するファイルを含まない。
- 名前の 8 桁が、動いているどの会話の id の先頭とも違う。/clear の後は、プロセスが同じで会話の id が変わるので、会話の id で判断する。

何も削除しない場合:
- 担当が作業中・差し戻しの後・報告済み・記録が無い clone と、Organizer の clone。
- 設定の [harness] worker_tmp_clean が false。
- 設定を読めない。
- セッションの記録を読めない（harness tmp-owners が「不明」と表示するときと同じ条件）。当たったセッションの pid とディレクトリを表示する。

Organizer が実行する harness restart が、Worker のペインを新しい会話で再起動するときも、同じ削除をする。

オプション:
    --check    削除するものを表示し、削除しない

終了コード:
    0  削除した、または削除するものが無い
    1  設定かセッションを読めない、または削除できないものがあった
    2  引数の誤り

詳しくは {ref:src/agents_harness/docs/agent-rules.md#作業用のファイルはリポジトリの-tmp-に置く} を参照。"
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
