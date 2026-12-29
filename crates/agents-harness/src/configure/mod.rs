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
        "設定ファイル（.config/agent-harness.toml）のキーを、質問に答えるか、get と set で読み書きする。

    harness config [--check]                         主なキーを 1 つずつ聞いて書く（標準入力がターミナルのときだけ）
    harness config get <節>.<キー>                   適用される値と、それが設定ファイルに書かれた値か既定値かを表示する
    harness config set <節>.<キー> <値> [--check]    1 つのキーを書く

キーは <節>.<キー> の形（例: launch.max_workers）。書けるキーは、init が置く設定ファイルのコメントの行にある。表のキー（guard.docs など）は書けない。
値は TOML の値（true・6・\"ja\"・[\".env\"]）で指定する。既定値が文字列のキーは、引用符の無い語（opus・--model sonnet --effort high）も文字列になる。

聞くキーは、言語、Worker の数、claude と codex の起動の引数、web のポート、自動のバージョンアップ、Issue を閉じた後の Worker の扱い、CI の workflow。
空の答えは現在の値のままにする。最後に変わる行を表示し、確認（Y/n）の後に 1 回だけ書く。

書くときは、指定したキーの行だけを追加・置き換え・削除し、ほかの行は変えない。

- --check: 変わる行を表示し、何も書かない。
- 現在の値と同じなら書かない。書かれていないキーに既定値を指定しても、行は追加しない。ただし language.repository は追加する
  （既定の言語が変わっても、この clone の言語を変えないため）。
- seed の config の単位を断った clone では、書かれているキーを既定値にすると行を削除する（既定値を書いた行は doctor がエラーにするため）。

終了コード:

- 0: 指定した操作が終わった（書いた・--check・書く必要が無い・確認で書かないと答えた）。
- 1: 何も書かずに止めた。知らないキー、型の合わない値、launch.min_workers と launch.max_workers の大小の誤り（min は 1 以上で max 以下）、
  行を特定できない書き方（インライン表など）、設定ファイルが無い（get は既定値を表示する）、対話なのにターミナルでない。
- 2: 引数の誤り。

詳しくは、ハーネスのリポジトリの {ref:docs/decisions/config.md#harness-config-は設定を対話と-get--set-で書き聞くキーはコードの-1-か所に置く} にある。"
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
