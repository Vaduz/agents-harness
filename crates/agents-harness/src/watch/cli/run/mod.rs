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
        "このマシンのエージェントのセッション・quota・CLI のバージョン・status・ssh-agent を 1 枚の画面で見る dashboard。

    harness watch                       端末では画面を描き直し、端末でないときはイベントを行で流す。Ctrl-C で停止する
    harness watch --once --json         panel のデータを JSON で 1 回出して終わる
    harness watch --once                画面を 1 回だけ出して終わる
    harness watch --sample <秒>         画面を描き直す・手元の状態を読む間隔（既定 1）
    harness watch --panel <秒>          端末でないとき panel を出す間隔（既定 600。0 で出さない）
    harness watch --log <行>            イベントログの行数（既定は端末の高さに合わせる。0 で隠す）
    harness watch --quota-session       閉じた quota のウィンドウを開ける送信を、この回だけ両方の CLI で on にする
    harness watch --quota-session-at HH:MM,HH:MM   その時刻にだけウィンドウを開ける（これだけで送信を頼んだことになる）
    harness watch --access <行>         各 access の pane の行数（既定は端末の高さに合わせる。0 で隠す）
    harness watch --interval <秒>       clone の群が git を確認する間隔（既定 60）
    harness watch --start <script>      この npm script をサーバとして走らせる（繰り返せる。pull はしない）
    harness watch --build <script>      --start のサーバを再起動する前に通す script
    harness watch --dry-run             pull で何が起きるかを報告するだけで、merge も再起動もしない
    harness watch --no-restart          pull の後に install・再起動・afterPull をしない
    harness watch --verbose             リモートと揃っているときも、そう言う

端末では Tab / Shift-Tab でカーソルを動かし、( ) で括った文字を押すとその操作を実行する。h でキーと操作の一覧が出る。

--once は送信も更新も merge も起動せず、作業ツリーにも HOME にも書かない（pull が on の clone では fetch を打ち、remote-tracking の ref だけが更新される）。イベントは `[watch] log_dir`（既定 log/）の watch.jsonl に残り、
次の起動で 12 時間以内の最大 200 件を戻す。節ごとの設定は `.config/agent-harness.toml` の `[watch]`。

quota のウィンドウを開ける送信（`claude -p --setting-sources user --model haiku hi`・`codex exec --skip-git-repo-check -m gpt-6-luna hi`）は、ウィンドウを開けるだけなので一番安いモデルを名指して送る。既定で off で、plan の message を 1 通使う。on にするのは
`[watch]` の quota_session 系のキーで、その系のキーが 1 つでも書いてあれば、上の 2 つのフラグは無視する。

読む節は、セッション（とマシンの資源）・quota・CLI のバージョン・status ページ・ssh-agent と、clone の群（pull と dev サーバ）。
各セッションの下の活動の棒は、会話の記録から組む（右端が「いま」。1 目盛りの長さは `[watch] session_tick_minutes`、分。既定 20）。--once と sessions は記録を読むだけで、何も書かない。
quota の各ウィンドウの行の末尾には、直近の推移を 12 桁で出す（期間はウィンドウの名前の `5h`・`7d` が言う長さで、読めなければ 1 日。値が無い区間は `·`。幅が足りない行には出さない）。セッションの棒の過去の目盛りには、イベントの記録が見た待ちを重ねる。どちらもイベントの記録を読むだけで、`[watch] trend = false` で止まる。
マシンの CPU・メモリ・負荷・ディスクの空きは SESSION の上の 1 行に、各セッションの CPU とメモリ（エージェントと、その下で動く全プロセスの合計。100% が 1 コア）は表の CPU と MEM の桁に出る。`/proc` を読み、`[watch] resources = false` で止まる。`/proc` の無い OS では出さない。--once は差を取るため 0.5 秒空けて 2 回読む。ディスクは watch を起動した clone のファイルシステム 1 つで、空きが全体の 10% 未満になると行が黄になり、watch が、動いているリポジトリの Organizer へ 1 回だけメッセージで知らせる（`[watch] disk = false` で知らせだけ止まる。何も消さない。--once は知らせない）。
origin の取り込み（pull）は既定で off で、`[watch] pull = true` で on になる。
on にしても、このマシンのエージェントのセッションが作業している clone では pull を断る。--once はその clone の fetch までで、「N commit が入る → …」と報告するだけで merge しない。
居るセッションが全部 Organizer の clone では、`[watch] pull_allow_roles = [\"organizer\"]` と書くと pull を許す（役割が読めないセッションが居れば、書いても断る）。
dev サーバ（`[[watch.servers]]` と --start）は、pull の値にもエージェントが clone で作業しているかにも依らず、probe・操作・起動時の起動の対象になる。
pull の条件・branch・blocked（`pull_blocked`）・afterPull（`[[watch.after_pull]]`）・サーバの書き方は、ハーネスの docs/dashboard.md の「clone グループ」にある。"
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
