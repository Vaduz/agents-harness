//! `harness workers set --worker <number> [--model <name>] [--effort <level>]`: changes the model and the effort of a running Worker's session without rebuilding its pane, for that session only (the keys go through the
//! picker of `/model` and the slider of `/effort`; → docs/decisions/restart.md#worker-のモデルと-effort-は番号が奇数か偶数かで設定のプロファイルを選ぶ). With neither given, it applies the profile of the Worker's number
//! in `[launch]`. The keys are typed into the pane, so it is done under the lock of the target that `harness message` uses (a notice and these keys are never typed at once), with the facts a notice needs
//! (`message::core::notify::judge`) and the facts of `gate`.

mod after_clear;
pub mod drive;
pub mod gate;
mod pane;
pub mod running;
pub mod screen;
pub use after_clear::apply_after_clear;
mod user_settings;

use std::path::Path;

use super::{Ctx, refuse};
use crate::config::{self, defaults};
use crate::launch::profile::{Place, Profile, checked_profile, profile_for};
use crate::message::core::target::Peer;
use crate::message::io::pane_hold;
use crate::message::io::peers::Sessions;
use crate::message::io::store::Store;
use crate::msg;
use crate::tasks::core::state::Phase;
use crate::worker_panes::{WorkerPane, find_workers};
use drive::{Outcome, change};
use gate::{Facts, Hold, check as gate_check};

/// The sentence for a hold of `gate`.
fn gate_text(hold: &Hold) -> String {
    match hold {
        Hold::TaskActive(phase) => msg!(
            "workers.set_hold_task",
            "担当が{phase}（会話の途中でモデルを変えると、次のリクエストで履歴の全部を読み直す）。`harness tasks accept` か `harness tasks withdraw` で担当を終了させてから実行する",
            phase = Phase::label(*phase)
        ),
        Hold::Draft => msg!(
            "workers.set_hold_draft",
            "入力欄に文字がある（送るキーがその文字に続けて入力される）。入力欄が空になってから実行する"
        ),
        Hold::DraftUnreadable => msg!(
            "workers.set_hold_draft_unreadable",
            "画面から入力欄を読めないので、空と判断しない。そのペインの画面を確認する"
        ),
    }
}

/// The values written as arguments, checked. They go through the same check as the settings' (a model is one word; an effort is one of the levels), and the
/// refusal names the argument. `read_request` calls it too, so that a refused argument ends with 2.
pub(super) fn given_profile(model: Option<&str>, effort: Option<&str>) -> Result<Profile, String> {
    checked_profile(
        (Place::Argument("--model"), model.unwrap_or_default()),
        (Place::Argument("--effort"), effort.unwrap_or_default()),
    )
}

/// The values to set: the arguments, or the profile of the Worker's number when none is given. Err is the reason there is nothing to set or a value is refused.
pub fn wanted(org_root: &Path, number: u32, model: Option<String>, effort: Option<String>) -> Result<Profile, String> {
    if model.is_some() || effort.is_some() {
        return given_profile(model.as_deref(), effort.as_deref());
    }
    let profile = committed_profile(org_root, number)?;
    if profile.is_empty() {
        return Err(msg!(
            "workers.set_no_profile",
            "--model も --effort も指定が無く、設定に Worker {number} のプロファイルも無い（[launch] の {side} のキー）。どちらかを指定するか、設定に書いて commit する",
            number = number,
            side = if number % 2 == 1 {
                "worker_odd_*"
            } else {
                "worker_even_*"
            }
        ));
    }
    Ok(profile)
}

/// The profile of the Worker `number` as the Organizer's clone has it committed at this moment (the same values and the same gate as a restart: `harness workers set` without values, a restart and `--closed` never differ). Err is why
/// that cannot be established: the settings differ from `HEAD`, they cannot be read, or a written value is refused. The reason says what to fix in the settings; it is no failure to drive the screen.
pub(super) fn committed_profile(org_root: &Path, number: u32) -> Result<Profile, String> {
    if let Some(changed) = crate::config::committed::config_changed(org_root) {
        return Err(changed);
    }
    let values = config::committed::launch_values(org_root, &defaults::defaults("launch"))?;
    profile_for(&values, number)
}

/// The Worker pane to change, or the reason there is not exactly one claude session for `number`.
fn pick(workers: &[WorkerPane], number: u32) -> Result<(WorkerPane, i64), String> {
    let found: Vec<&WorkerPane> = workers.iter().filter(|worker| worker.number == number).collect();
    let [one] = found[..] else {
        return Err(msg!(
            "workers.set_no_worker",
            "Worker {number} のペインが 1 個に決まらない（`harness workers list` で確認する）",
            number = number
        ));
    };
    match one.agent {
        Some((pid, "claude")) => Ok((one.clone(), pid)),
        Some((_, other)) => Err(msg!(
            "workers.set_not_claude",
            "Worker {number} のエージェントは {agent}。モデルと effort を変えられるのは claude の Worker だけ",
            number = number,
            agent = other
        )),
        None => Err(msg!(
            "workers.set_no_agent",
            "Worker {number} のペイン {pane} にエージェントが無い",
            number = number,
            pane = one.pane.clone()
        )),
    }
}

/// Why nothing may be typed into the pane now (the facts of `gate`, then the facts a notice needs), None when it may be.
fn hold_reason(pane: &str, clone: &Path, peer: &Peer) -> Option<String> {
    let gated = pane_hold::gate(pane, clone, |phase, screen| gate_check(&Facts { phase, screen }));
    if let Err(hold) = gated {
        return Some(pane_hold::with_pane_width(
            gate_text(&hold),
            hold == Hold::DraftUnreadable,
            pane,
        ));
    }
    pane_hold::notice_hold(pane, peer, || {
        msg!("workers.set_pane_unknown", "ペインの状態を読めない")
    })
}

/// The values in words for the lines the command prints.
pub(super) fn describe(profile: &Profile) -> String {
    profile.describe()
}

/// `workers set`. Returns the exit code: 0 when the values were set (or already were, or, with `--check`, would be), 1 when they were not or could not be confirmed.
pub fn set(ctx: &Ctx, number: u32, model: Option<String>, effort: Option<String>, checking: bool) -> i32 {
    let profile = match wanted(&ctx.root, number, model, effort) {
        Ok(profile) => profile,
        Err(why) => return refuse(&why),
    };
    let workers = match find_workers(&ctx.tmux, &ctx.session, &ctx.parent, &ctx.name) {
        Ok(workers) => workers,
        Err(why) => return refuse(&why),
    };
    let (worker, pid) = match pick(&workers, number) {
        Ok(found) => found,
        Err(why) => return refuse(&why),
    };
    let mut sessions = Sessions::new();
    let Some(peer) = sessions.peer_of(pid, &worker.pane) else {
        return refuse(&msg!(
            "workers.set_no_session",
            "Worker {number} のペイン {pane} の claude が、生きている対話セッションの一覧に無い（`harness sessions` で確認する）",
            number = number,
            pane = worker.pane.clone()
        ));
    };
    println!(
        "{}",
        msg!(
            "workers.set_target",
            "対象: Worker {number}（ペイン {pane}・会話 {session}・状態 {status}）。設定する値: {profile}",
            number = number,
            pane = worker.pane.clone(),
            session = peer.session_id.clone(),
            status = peer.status.clone(),
            profile = describe(&profile)
        )
    );
    if checking {
        if let Some(reason) = hold_reason(&worker.pane, &worker.clone, &peer) {
            println!(
                "\n{}",
                msg!(
                    "workers.set_check_hold",
                    "--check なので何もしていない。今実行すると、次の理由でキーを送らない: {reason}",
                    reason = reason
                )
            );
            return 1;
        }
        println!(
            "\n{}",
            msg!(
                "workers.set_check_send",
                "--check なので何もしていない。今実行すると、ペイン {pane} の /{screen} の画面を操作して、このセッションだけに値を使う。",
                pane = worker.pane.clone(),
                screen = if profile.model.is_some() { "model" } else { "effort" }
            )
        );
        return 0;
    }
    send(&worker, &peer, &profile)
}

/// Types the keys under the target's lock, with the facts read inside it, and returns what the screen answered, or the reason nothing was changed.
pub(super) fn change_locked(
    pane: &str,
    clone: &Path,
    peer: &Peer,
    store: &Store,
    profile: &Profile,
) -> Result<Outcome, Failure> {
    let held = pane_hold::lock_for_typing(store, &peer.ident).map_err(Failure::Other)?;
    if let Some(reason) = hold_reason(pane, clone, peer) {
        drop(held);
        return Err(Failure::Other(msg!(
            "workers.set_not_sent",
            "キーを送らない: {reason}",
            reason = reason
        )));
    }
    // The user's own settings must be as they were: `/model <name>` and `/effort <level>` write them, and the picker's `s` does not (measured). A change is reported, whatever the screen said.
    let settings = user_settings::path();
    let before = settings.as_deref().map(std::fs::read);
    let outcome = change(pane, profile.model.as_deref(), profile.effort.as_deref());
    drop(held);
    let after = settings.as_deref().map(std::fs::read);
    if user_settings::changed(before.as_ref(), after.as_ref()) {
        let shown = settings.map_or_default(|path| path.display().to_string());
        return Err(Failure::Settings(msg!(
            "workers.set_settings_changed",
            "ユーザの設定 {path} が、この操作の前後で変わった。このコマンドは書き換えないはずなので、内容を確認する（操作の結果: {outcome}）",
            path = shown,
            outcome = match &outcome {
                Ok(Outcome::Set(line)) => line.clone(),
                Ok(Outcome::Already) => "-".to_string(),
                Err(stop) => stop.reason.clone(),
            }
        )));
    }
    outcome.map_err(|stop| {
        if stop.unclosed {
            Failure::Unclosed(stop.reason)
        } else {
            Failure::Other(stop.reason)
        }
    })
}

/// Why a change failed. The user's own settings having changed is told apart from the rest: it is not a failure to drive the screen but a write that must not happen, and no advice to run the command again goes with it.
pub(super) enum Failure {
    Settings(String),
    /// The screen is open, or cannot be confirmed closed.
    Unclosed(String),
    Other(String),
}

/// Types the keys and says what the screen answered. The exit code, after what it said.
fn send(worker: &WorkerPane, peer: &Peer, profile: &Profile) -> i32 {
    let Ok(dirs) = crate::message::io::dirs::current() else {
        return refuse(&msg!(
            "workers.set_no_store",
            "メッセージの保存先が決まらない（宛先の lock を取れないので、キーは送らない）"
        ));
    };
    let store = Store::at(&dirs.store);
    let changed = change_locked(&worker.pane, &worker.clone, peer, &store, profile);
    let changed = changed.map_err(|failure| match failure {
        Failure::Settings(what) | Failure::Unclosed(what) | Failure::Other(what) => what,
    });
    match changed {
        Ok(Outcome::Already) => {
            println!(
                "\n{}",
                msg!(
                    "workers.set_already",
                    "Worker {number} は、すでにその値（{profile}）で動いている。何も選ばなかった。",
                    number = worker.number,
                    profile = describe(profile)
                )
            );
            0
        }
        Ok(Outcome::Set(line)) => {
            println!(
                "\n{}",
                msg!(
                    "workers.set_done",
                    "このセッションだけ変更した（画面: {line}）。次のリクエストから適用される。ペインを作り直すまでの値で、`--resume` の再起動では、設定のプロファイル（無ければ起動のときのフラグ）に戻る。",
                    line = line
                )
            );
            0
        }
        Err(why) => refuse(&why),
    }
}
