//! `harness config`: writes the settings (`.config/agent-harness.toml`) by a dialogue, or reads and writes one key by `get` and `set`
//! (→ docs/decisions/config.md#harness-config-は設定を対話と-get--set-で書き聞くキーはコードの-1-か所に置く).
//!
//! The settings are read by `config` and only there; this command is the one place that writes them. It changes the line of the key it
//! was given and no other byte of the file, and it stops with the reason, writing nothing, for a key it does not know and a value the
//! settings would not read as written. The files, by what changes together:
//!
//! - `keys` — the keys it knows (from `config::defaults`), the keys the dialogue asks about, and what each means.
//! - `value` — reading the value given for a key, and checking its type.
//! - `edit` — editing the text of the file: one line replaced, added or removed, and the result read back.
//! - `plan` — what a new value does to the file: write, remove the line, or nothing.
//! - `diff` — the changed lines between two texts.
//! - `run` — `get` and `set`. `ask` — the dialogue. `args` — the arguments.

mod args;
mod ask;
mod diff;
mod edit;
pub(crate) mod keys;
pub(crate) mod plan;
mod run;
mod value;

use std::io::IsTerminal;

use crate::config::{load::CONFIG_REL, repo_root};
use crate::msg;

use args::{Request, read_request};

/// The text of `harness config --help`.
pub fn description() -> String {
    msg!(
        "configure.help",
        "設定（.config/agent-harness.toml）を対話と get / set で読み書きする。

    harness config [--check]                         聞くキーを 1 つずつ聞いて書く（標準入力が端末のときだけ）
    harness config get <節>.<キー>                   そのキーの効いている値と、設定に書かれた値か既定値かを出す
    harness config set <節>.<キー> <値> [--check]    1 つのキーを書く

キーは <節>.<キー> の形（launch.max_workers・harness.auto_update・git.pre_commit.enabled）。書けるキーの一覧は、init が置く設定の雛形
（.config/agent-harness.toml のコメントの行）にある。値は TOML の値（true・6・\"ja\"・[\".env\"]）で書く。既定値が文字列のキーは、引用符の無い語
（opus・--model sonnet --effort high）も文字列として取る。一覧のキーは配列で書く。表のキー（guard.docs など）は書けない。

聞くキーは、導入のときに人がよく決めるもの（言語・Worker の数・起動の引数・自動のバージョンアップ・Worker の再起動・workflow）。キーごとに、今の値・既定値・意味を出す。
空の答えは今の値のまま。答えは順に当て、変わる行を出してから、確認（Y/n）を受けて 1 度だけ書く。標準入力が端末でないときは、何も聞かず、理由を出して終了コード 1 で終わる。

書くときは、答えた・指定したキーの行だけを置き換える・足す・消し、ほかの行（コメント・値・表・並び・改行）は変えない。書く前に、変わる行を出す。--check は出すだけで書かない。
- 設定に書かれていないキーの行は、雛形のコメントの行の下に、見出し（[launch] など）と一緒に足す。見出しが書かれていれば、その表の最後のキーの後に足す。
- 値が今効いている値と同じなら書かない。書かれていないキーに既定値を書かない（雛形のコメントが既定値を見せている）。書かれているキーを既定値にするときは、その値で書く。
  ただし、seed の記録の declined に config を持つ clone では、既定値の写しを doctor が defect にするので、その行を消す（キーは既定値に戻る）。
  language.repository だけは、書かれていなくても既定値で書く（既定の言語が変わっても、clone の言語を変えないため）。
- 知らないキー・型の合わない値・launch.min_workers と launch.max_workers の順の誤り（1 以上で min ≦ max）・手で書かれた形（インライン表など）で行を決められないときは、
  ファイルを変えずに、理由を出して終了コード 1 で止まる。
- 設定のファイルが無いときは止まる（雛形は harness init が置く）。get は既定値を出す。
終了コード: 頼まれたことをした（書いた・--check・書く必要の無い値）ときは 0、理由を出して止めたときは 1、引数の誤りは 2。"
    )
}

/// The entry of `harness config`.
pub fn main(args: &[String]) -> i32 {
    let request = match read_request(args) {
        Ok(request) => request,
        Err(message) => {
            eprintln!("{message}");
            return 2;
        }
    };
    let path = repo_root::root().join(CONFIG_REL);
    let mut stdout = std::io::stdout().lock();
    match request {
        Request::Help => {
            println!("{}", description());
            0
        }
        Request::Get { spec } => run::get(&path, &spec, &mut stdout),
        Request::Set { spec, text, check } => run::set(
            &path,
            &spec,
            &text,
            check,
            plan::declined(repo_root::root()),
            &mut stdout,
        ),
        Request::Ask { check } => {
            let stdin = std::io::stdin();
            let terminal = stdin.is_terminal();
            ask::run(
                &path,
                terminal,
                check,
                plan::declined(repo_root::root()),
                &mut stdin.lock(),
                &mut stdout,
            )
        }
    }
}
