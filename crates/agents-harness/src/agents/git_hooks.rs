//! `git-hooks`.

use crate::{config, githooks, msg};

/// The description shown by `git-hooks --help`.
pub fn description() -> String {
    msg!(
        "git_hooks.help",
        "この clone の git のフックの場所（core.hooksPath）を、ハーネスが追跡するフックのディレクトリに向ける。

    harness git-hooks           条件を満たすときだけ向ける
    harness git-hooks --check   何も書かず、向けられるかを表示する

向ける条件（sync・init・セッションの開始時のフック・doctor の C12 も同じ）:
- git のリポジトリで、ハーネスの pre-commit フックがある。
- core.hooksPath が未設定か、ハーネスが前に使ったディレクトリを指している。
- 設定ファイルを読めて、[git.pre_commit] provider が空。
- .git/hooks にサンプル以外のフックが無い。ハーネス自身の pre-commit はあってよい。

条件を満たさなければ、何も書かず、理由と手順を表示する。

終了コード:
    0  向けた、もう向いている、または条件を満たさず向けなかった
    1  書こうとして書けなかった
    2  引数の誤り（知らないフラグ、余分な引数）

詳しくは、ハーネスのリポジトリの docs/install.md の「入れたリポジトリに置かれるファイル」を参照。"
    )
}

pub fn main(rest: &[String]) -> i32 {
    if let Some(code) = crate::args::refuse_args("git-hooks", rest) {
        return code;
    }
    let checking = rest.iter().any(|arg| arg == "--check");
    let root = config::repo_root::root();
    let place = githooks::hooks_dir(root);
    let (state, reason) = githooks::decide(root, false);
    match state {
        githooks::State::Set => {
            println!(
                "{}",
                msg!(
                    "git_hooks.already",
                    "core.hooksPath はもう {place} を指している",
                    place = place
                )
            );
            0
        }
        githooks::State::Skip => {
            println!("{}", githooks::steps_for(&reason));
            0
        }
        githooks::State::Write if checking => {
            println!(
                "{}",
                msg!(
                    "git_hooks.can_point",
                    "core.hooksPath を {place} にできる（--check なので書いていない）",
                    place = place
                )
            );
            0
        }
        githooks::State::Write => {
            if !githooks::write(root) {
                eprintln!(
                    "{}",
                    msg!(
                        "git_hooks.failed",
                        "core.hooksPath を {place} にできなかった（git config が失敗した）",
                        place = place
                    )
                );
                return 1;
            }
            println!(
                "{}",
                msg!(
                    "git_hooks.pointed",
                    "core.hooksPath を {place} にした（この clone だけ。git のフックはそこから実行される）",
                    place = place
                )
            );
            0
        }
    }
}
