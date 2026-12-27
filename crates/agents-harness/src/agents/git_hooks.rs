//! `git-hooks`.

use crate::{config, githooks, msg};

/// The description shown by `git-hooks --help`.
pub fn description() -> String {
    msg!(
        "git_hooks.help",
        "この clone の git の hook の置き場（core.hooksPath）を、ハーネスが追跡する置き場へ向ける。

    harness git-hooks           向ける（条件を満たすときだけ）
    harness git-hooks --check   向けてよいかを出すだけ

向けてよいかの判定は githooks の 1 か所（sync・init・SessionStart の session-start-tools の hook・点検の C12 も
同じものを呼ぶ）。条件を満たさないときは書かず、理由と手順を出す。

向けないときも exit 0 で終わる。hook を入れる道具（provider）を使う派生リポジトリで、CI のこの工程が赤くなるのを
避けるため。向いていないことは点検の C12 が知らせる。書こうとして書けなかったときだけ exit 1。"
    )
}

pub fn main(rest: &[String]) -> i32 {
    if let Some(code) = crate::args::refuse_unknown_flag("git-hooks", rest) {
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
                    "core.hooksPath を {place} にした（この clone だけ。git の hook はそこから起きる）",
                    place = place
                )
            );
            0
        }
    }
}
