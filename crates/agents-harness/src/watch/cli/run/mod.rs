//! `harness watch`: assembles the pure layer and the I/O layer into the screen loop.
//!
//! The parts: **`once`** (`--once`: one panel, printed), **`live`** (the watch: setup, the loop, and the way out), **`screen_loop`** (what the loop does with a key, a verb, and a typed line),
//! and **`input`** (the keyboard: raw mode and the key reader). This file holds the entry point and the help text.

mod input;
mod live;
mod once;
mod screen_loop;

use std::path::{Path, PathBuf};

use super::args;
use super::readers;
use crate::config::value::Value;
use crate::config::{self, defaults};
use crate::msg;

/// The name of the settings section.
const SECTION: &str = "watch";

/// The text of `harness watch --help`.
pub fn description() -> String {
    msg!(
        "watch.help",
        "このマシンのエージェントのセッション・クォータ・CLI のバージョン・status・ssh-agent を、1 つの画面に表示する。

    harness watch [オプション]                  ターミナルでは画面を更新し続け、ターミナルでなければイベントを 1 行ずつ出力する。Ctrl-C で終了する
    harness watch --once [オプション]           画面を 1 回出力して終了する
    harness watch --once --json [オプション]    画面のデータを JSON で 1 回出力して終了する

読むもの:
- エージェントのセッションと、マシンの資源。
- クォータ、CLI のバージョン、status ページ、ssh-agent。
- このマシンに記録があるクラウドのセッションの Worker と、その担当。
- イベントの記録。
- clone グループ: watch を起動した clone の git の状態と、dev サーバ。

画面のキー:
- Tab / Shift-Tab でカーソルを動かし、( ) の中の文字を押すと、その操作を実行する。h でキーと操作の一覧を表示する。

--once:
- メッセージの送信、CLI の更新、merge、サーバの起動をしない。
- HOME には書かない。ワーキングツリーの中では、プロセスが終了した detached サーバの pid ファイルを削除することだけがある。
- pull が有効な clone では fetch し、remote-tracking の ref だけを更新する。

pull とサーバ:
- origin の pull は既定で無効で、`[watch] pull = true` で有効になる。このマシンのエージェントのセッションが作業している clone では、既定では pull しない（`[watch] pull_allow_roles` で、pull を許す役割を指定できる）。pull の条件は、詳しい説明の「clone グループ」にある。
- dev サーバは `[[watch.servers]]` か --start で指定する。pull の設定に関係なく扱う。

クォータのウィンドウを開ける送信:
- 既定で無効。送信は、プランのメッセージを 1 通使う。
- `[watch]` の quota_session 系のキーか、--quota-session と --quota-session-at で有効にする。
- quota_session 系のキーが 1 つでも書かれていれば、2 つのフラグは無視する。

オプション:
    --sample <秒>          画面の更新と、このマシンの状態の読み取りの間隔（既定 1）
    --panel <秒>           ターミナルでないときに画面の内容を出力する間隔（既定 600。0 で出力しない）
    --log <行>             イベントログの行数（既定はターミナルの高さに合わせる。0 で隠す）
    --access <行>          アクセスログの各ペインの行数（既定はターミナルの高さに合わせる。0 で隠す）
    --interval <秒>        clone グループが git を確認する間隔（既定 60）
    --start <script>       この npm script をサーバとして実行する（繰り返し指定できる。pull はしない）
    --build <script>       --start のサーバを再起動する前に実行し、成功を確認する script
    --dry-run              pull で起きることを表示するだけで、merge も再起動もしない
    --no-restart           pull の後の install・再起動・afterPull をしない
    --verbose              リモートと同じ状態のときも表示する
    --quota-session        閉じたクォータのウィンドウを開ける送信を、この実行に限り両方の CLI で有効にする
    --quota-session-at HH:MM,HH:MM   指定した時刻にだけウィンドウを開ける（このフラグだけで送信が有効になる）
    -h, --help             この説明を表示する

設定は `.config/agent-harness.toml` の `[watch]`。

終了コード:
    0  終了した
    2  引数か設定の誤り

詳しくはハーネスのリポジトリの {ref:docs/dashboard.md#dashboardharness-watch} を参照。"
    )
}

/// The directory of `watch.jsonl`, from `[watch] log_dir` (relative to the repository root).
fn log_dir(root: &Path) -> PathBuf {
    let values = config::section::values(SECTION, &defaults::defaults(SECTION));
    let name = match config::typed::get(&values, "LOG_DIR") {
        Some(Value::Str(name)) => name.clone(),
        _ => "log".to_string(),
    };
    root.join(name)
}

/// Runs the subcommand.
pub fn main(args: &[String]) -> i32 {
    let options = match args::parse(args) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("{message}");
            return 2;
        }
    };
    let root = config::repo_root::root();
    // The settings are read once here so that a mistyped time stops the run at the start and not at nine o'clock (the readers read them again).
    match readers::check(&options, root) {
        Ok(note) => {
            if let Some(note) = note {
                eprintln!("{note}");
            }
        }
        Err(message) => {
            eprintln!("{message}");
            return 2;
        }
    }
    let self_version = Some(env!("CARGO_PKG_VERSION").to_string());
    if options.once {
        return once::once(&options, self_version);
    }
    live::watch(&options, &log_dir(root), self_version)
}
