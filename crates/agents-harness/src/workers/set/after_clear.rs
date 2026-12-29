//! What `restart --worker <number> --closed` does after `/clear` took effect (→ docs/decisions/restart.md#worker-のモデルと-effort-は番号が奇数か偶数かで設定のプロファイルを選ぶ): puts the session on the profile that the Organizer's clone has committed.

use std::path::Path;

use super::drive::Outcome;
use super::{Failure, change_locked, committed_profile, describe};
use crate::message::core::target::Peer;
use crate::message::io::store::Store;
use crate::msg;

/// What `restart --worker <number> --closed` does after `/clear` took effect, when the settings write a profile for the Worker's number: puts the session on that profile (nothing is done when no profile is written, and
/// nothing is chosen when the session already runs on it). The conversation is empty then, so there is no confirmation of a history that gets read again, and nothing of a cache is thrown away. A failure is said as a warning and does not
/// fail `--closed`, because `/clear` took effect: the session goes on with the values it had, and `harness workers set --worker <number>` applies the profile again. It does fail (exit code 1) when the screen is not confirmed closed, or when the
/// user's settings changed.
pub fn apply_after_clear(pane: &str, org_root: &Path, clone: &Path, peer: &Peer, store: &Store) -> i32 {
    let Some(number) = crate::launch::profile::number_in(org_root, clone) else {
        return 0;
    };
    // The profile is the one committed in the Organizer's clone now, as at every restart and for `harness workers set` without values. When that cannot be established the warning says what to fix in the settings
    // (and says nothing of running `workers set`, which would be refused for the same reason).
    let profile = match committed_profile(org_root, number) {
        Ok(profile) if profile.is_empty() => return 0,
        Ok(profile) => profile,
        Err(why) => {
            println!("{}", unsettled(number, &why));
            return 0;
        }
    };
    match change_locked(pane, clone, peer, store, &profile) {
        Ok(Outcome::Already) => println!(
            "{}",
            msg!(
                "workers.set_after_clear_already",
                "Worker {number} は、すでに設定のプロファイル（{profile}）で動いている。",
                number = number,
                profile = describe(&profile)
            )
        ),
        Ok(Outcome::Set(line)) => println!(
            "{}",
            msg!(
                "workers.set_after_clear_done",
                "Worker {number} に設定のプロファイル（{profile}）を適用した（画面: {line}）。",
                number = number,
                profile = describe(&profile),
                line = line
            )
        ),
        // The user's settings were written: not a warning. `/clear` took effect, but the exit code is 1, and the sentence says what happened and nothing about applying again.
        Err(Failure::Settings(what)) => {
            eprintln!("workers: {what}");
            return 1;
        }
        // A pane with a screen that may be open reads the next line typed into it as keys: not a warning, the exit code is 1.
        Err(Failure::Unclosed(why)) => {
            eprintln!("{}", unclosed(number, &why));
            return 1;
        }
        Err(Failure::Other(why)) => println!("{}", skipped(number, &why)),
    }
    0
}

/// The failure that leaves a screen that may be open.
fn unclosed(number: u32, why: &str) -> String {
    msg!(
        "workers.set_after_clear_unclosed",
        "workers: `/clear` は実行されたが、Worker {number} のペインの画面が閉じたと確認できない（{why}）。何も入力する前に、そのペインの画面を見て閉じる。閉じた後に `harness workers set --worker {number}` でもう一度適用する",
        number = number,
        why = why
    )
}

/// The warning that the profile was not applied.
fn skipped(number: u32, why: &str) -> String {
    msg!(
        "workers.set_after_clear_skipped",
        "警告: Worker {number} に設定のプロファイルを適用できなかった（{why}）。`harness workers set --worker {number}` でもう一度適用する",
        number = number,
        why = why
    )
}

/// The warning that the profile was not applied because the settings of the Organizer's clone do not say it (not committed, unreadable, or a refused value): what to fix is the settings.
fn unsettled(number: u32, why: &str) -> String {
    msg!(
        "workers.set_after_clear_unsettled",
        "警告: Worker {number} に設定のプロファイルを適用しなかった（{why}）。直すのは Organizer の clone の設定（commit していること・値が正しいこと）",
        number = number,
        why = why
    )
}
