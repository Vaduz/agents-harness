//! `harness cloud-check run`, typed in the cloud session: checks out the commit, runs the commands and writes the result file. It detaches the checkout, so it runs only in a cloud session.

use std::path::{Path, PathBuf};

use crate::cloud_check::core::lines::out_path;
use crate::cloud_check::core::result::{RunResult, render};
use crate::cloud_check::io::run::{Root, check_out, step, tree};
use crate::msg;

pub fn run(pr: u64, commit: &str, nonce: &str, commands: &[String]) -> i32 {
    if !crate::pin::mise::in_cloud_session() {
        eprintln!(
            "{}",
            msg!(
                "cloud_check.run_only_cloud",
                "harness cloud-check run は、クラウドのセッション（CLAUDE_CODE_REMOTE=true）でだけ実行する。checkout を別の commit に切り替えるためである"
            )
        );
        return 1;
    }
    let root = crate::config::repo_root::root().to_path_buf();
    let out = out_path(nonce);
    let _ = std::fs::remove_file(&out);
    // Read before the checkout: a build of the commit replaces the file, and the name of a replaced executable cannot be read any more.
    let own: Option<PathBuf> = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    let as_root = Root::detect();
    check_out(&root, pr, commit);
    let before = tree(&root);
    let scratch = Path::new(&out).with_extension("step");
    let steps = if before.head == commit && before.clean {
        commands
            .iter()
            .map(|command| {
                println!("{command}");
                let done = step(&root, command, as_root, own.as_ref(), &scratch);
                println!("→ {}", done.exit);
                done
            })
            .collect()
    } else {
        Vec::new()
    };
    let result = RunResult {
        nonce: nonce.to_string(),
        commit: commit.to_string(),
        before,
        after: tree(&root),
        root: as_root.word().to_string(),
        steps,
    };
    if let Err(err) = std::fs::write(&out, render(&result)) {
        eprintln!(
            "{}",
            msg!(
                "cloud_check.write_failed",
                "結果のファイル {path} を書けない: {err}",
                path = out,
                err = err
            )
        );
        return 1;
    }
    println!("{out}");
    let passed = !result.steps.is_empty() && result.steps.iter().all(|step| step.exit == 0);
    i32::from(!passed)
}
