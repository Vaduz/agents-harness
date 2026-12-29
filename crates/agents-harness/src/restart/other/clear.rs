//! What `--closed` does when the settings say `clear`: send `/clear` to the idle session of the Worker whose task has ended, so that the same process goes on with a new conversation, and see that the conversation id changed
//! (→ docs/decisions/restart.md#担当が終わった-worker-のペインは-clear-で会話を替え建て直しは遅れたバージョンのときに限る). A Codex pane is restarted instead. `/clear` is typed into the pane, so
//! it is sent under the lock of the target that `harness message` uses (a notice and `/clear` are never typed at once), with the same facts a notice needs (`message::core::notify::judge`) and the facts of `clear_gate`.

use std::path::Path;
use std::thread::sleep;
use std::time::{Duration, Instant};

use super::Caller;
use super::auto_choice;
use super::clear_gate::{Facts, Hold, check};
use super::plan::restart_other;
use super::target::{TargetPane, find_target};
use crate::launch::CODEX;
use crate::message::core::notify::hold_text as notice_hold_text;
use crate::message::core::target::Peer;
use crate::message::io::pane_hold;
use crate::message::io::peers::{Incomplete, Sessions};
use crate::message::io::store::Store;
use crate::message::io::type_in::{Typed, type_notice};
use crate::msg;
use crate::restart::args::Options;
use crate::restart::refuse;
use crate::session_status::Status;
use crate::tasks::core::state::Phase;

/// The line typed into the pane.
const CLEAR_LINE: &str = "/clear";

/// How long to wait for the conversation id of the session to change after `/clear` was seen to be taken (it changed about one second after in the measurement, with no further input).
const ID_WAIT: Duration = Duration::from_secs(6);

/// The sentence for a hold of `clear_gate`.
fn gate_text(hold: &Hold) -> String {
    match hold {
        Hold::TaskNotEnded(phase) => msg!(
            "restart.clear_hold_task",
            "担当が終了していない（{phase}）。担当があれば `harness tasks accept` か `harness tasks withdraw` で終了させてから実行する。担当の記録が無ければ、`harness restart --worker <番号> --new` を使う",
            phase = phase.map_or_else(|| msg!("restart.clear_no_task", "担当の記録が無い"), Phase::label)
        ),
        Hold::PendingMessages(count) => msg!(
            "restart.clear_hold_pending",
            "このセッション宛ての保留のメッセージが {count} 件ある（会話が替わると、前の会話宛てのメッセージは読めなくなる）。届いてから実行し直す",
            count = count
        ),
        Hold::Draft => msg!(
            "restart.clear_hold_draft",
            "入力欄に文字がある（/clear がその文字と一緒にモデルに送られ、会話は消去されない）。入力欄が空になってから実行し直す"
        ),
        Hold::DraftUnreadable => msg!(
            "restart.clear_hold_draft_unreadable",
            "画面から入力欄を読めないので、空と判断しない。そのペインの画面を確認する"
        ),
    }
}

/// The sentence for a hold of `clear_gate` on `pane`: an unreadable input box also says the width of the pane.
fn gate_text_at(hold: &Hold, pane: &str) -> String {
    pane_hold::with_pane_width(gate_text(hold), *hold == Hold::DraftUnreadable, pane)
}

/// The conversation id of the session with this pid now, None when it is not among the live sessions.
fn conversation_of(sessions: &mut Sessions, pid: u32) -> Option<String> {
    // The process is picked by its pid: the panes are not looked at.
    sessions
        .peers()
        .unwrap_or_else(Incomplete::without_panes)
        .into_iter()
        .find(|peer| peer.pid == pid)
        .map(|peer| peer.session_id)
}

/// Waits up to `ID_WAIT` for the conversation id of `pid` to differ from `old`. The new id, or None if it did not change.
fn changed_from(sessions: &mut Sessions, pid: u32, old: &str) -> Option<String> {
    let start = Instant::now();
    loop {
        if let Some(now) = conversation_of(sessions, pid)
            && now != old
        {
            return Some(now);
        }
        if start.elapsed() >= ID_WAIT {
            return None;
        }
        sleep(Duration::from_millis(250));
    }
}

/// What is done after `/clear` took effect: the working directories of the Worker's clone whose conversation has ended are removed (`harness tmp-clean`; the process lives on after `/clear`, so what ended is decided by the
/// conversation ids that are running now, and the id of the conversation that `/clear` ended is no longer among them; → docs/decisions/tmp-clean.md#担当が終わった-worker-の作業用のディレクトリは破棄する). It never makes `--closed` fail: what could not be
/// removed is said as a warning.
fn after_clear(clone: &Path) {
    crate::tmp_clean::cli::run::run(clone, -1, true);
}

/// The facts of `clear_gate` for `peer`, read now, and what they say.
fn gate_of(target: &TargetPane, peer: &Peer, store: &Store) -> Result<(), Hold> {
    pane_hold::gate(&target.pane, &target.root, |phase, screen| {
        check(&Facts {
            phase,
            pending: store.pending_for(&peer.ident).len(),
            screen,
        })
    })
}

/// Prints what the target is: the pane, and the conversation with its state.
fn print_target(target: &TargetPane, peer: &Peer) {
    println!(
        "{}",
        msg!(
            "restart.plan_target",
            "対象のペイン: {target}（{target_ref}・{agent} の pid {pid}・ディレクトリ {root}・役割 {role}）",
            target = target.pane,
            target_ref = target.pane_ref,
            agent = target.agent,
            pid = target.pid,
            root = target.root.display(),
            role = crate::restart::role::TARGET_ROLE
        )
    );
    println!(
        "{}",
        msg!(
            "restart.clear_session",
            "会話: {session}（状態 {status}）",
            session = peer.session_id,
            status = peer.status
        )
    );
}

/// `--closed` with `clear`, or with `auto` (`auto` true: restarts instead when the session is behind the installed CLI). `config_line` is the line that says what the settings say (printed first). Returns the exit code: 0 when `/clear` was sent and took effect (or, with `--check`, would be sent), 1 when it was not
/// sent or its effect could not be seen.
pub(in crate::restart) fn clear_or_restart(
    options: &Options,
    target_pane: &str,
    caller: &Caller,
    root: &Path,
    config_line: &str,
    auto: bool,
) -> i32 {
    let target = match find_target(target_pane, options.role_given(), caller, root) {
        Ok(target) => target,
        Err(problem) => return refuse(&problem),
    };
    println!("{config_line}");
    if target.agent == CODEX {
        println!(
            "{}",
            msg!(
                "restart.clear_codex",
                "対象は Codex のペイン。Codex には /new を送らず、--new と同じように再起動する。/new は 2 ステップの操作（ワーキングツリーの選択）で、新しいチャットで 1 ターン実行するまで会話の id が変わらず、最初の Enter が受け付けられないことがあるため"
            )
        );
        return restart_other(options, target_pane, caller, root);
    }
    let mut sessions = Sessions::new();
    let Some(peer) = sessions.peer_of(target.pid, &target.pane) else {
        return refuse(&msg!(
            "restart.clear_no_session",
            "対象のペイン {pane} の {agent} が、生きている対話セッションの一覧に無い（`harness sessions` で確認する）",
            pane = target.pane,
            agent = target.agent
        ));
    };
    print_target(&target, &peer);
    let Ok(dirs) = crate::message::io::dirs::current() else {
        return refuse(&msg!(
            "restart.clear_no_store",
            "メッセージの保存先が決まらない（保留のメッセージを数えられないので、/clear は送らない）"
        ));
    };
    let store = Store::at(&dirs.store);
    if auto {
        // `worker_on_close = "auto"`: a session behind the installed CLI is restarted (the watcher's judgment), any other is sent `/clear`. What was compared and what was chosen is said before anything is done. The restart
        // goes through the same gate as `/clear` (the task ended, the session idle, the input box empty, no message pending): the value is the same whatever the versions are, so when it may be typed must not depend on them.
        let choice = auto_choice::read(&target);
        println!("{}", auto_choice::versions_line(target.agent, &choice));
        println!("{}", auto_choice::decision_line(&choice));
        if choice.restart {
            if let Some(reason) = hold_reason(&target, &peer, &store) {
                return refuse(&msg!(
                    "restart.auto_not_restarted",
                    "ペインを再起動しない: {reason}",
                    reason = reason
                ));
            }
            return restart_other(options, target_pane, caller, root);
        }
    }
    if options.checking {
        return check_only(&target, &peer, &store);
    }
    send_clear(&target, root, &peer, &store, &mut sessions)
}

/// Sends `/clear` under the target's lock, with the facts read inside it, and sees that the conversation id changed. The exit code, after what it said.
fn send_clear(target: &TargetPane, org_root: &Path, peer: &Peer, store: &Store, sessions: &mut Sessions) -> i32 {
    let held = match pane_hold::lock_for_typing(store, &peer.ident) {
        Ok(held) => held,
        Err(problem) => return refuse(&problem),
    };
    let typed = match gate_of(target, peer, store) {
        Err(hold) => {
            drop(held);
            return refuse(&msg!(
                "restart.clear_not_sent",
                "/clear を送らない: {reason}",
                reason = gate_text_at(&hold, &target.pane)
            ));
        }
        Ok(()) => type_notice(peer, CLEAR_LINE, CLEAR_LINE, &mut || sessions_state(peer)),
    };
    drop(held);
    match settle(typed, &peer.session_id, || {
        changed_from(sessions, peer.pid, &peer.session_id)
    }) {
        Err(reason) => refuse(&reason),
        Ok(new) => {
            println!(
                "\n{}",
                msg!(
                    "restart.cleared",
                    "/clear を送った。会話の id が {old} から {new} に変わった（同じプロセスが続く）。",
                    old = peer.session_id,
                    new = new
                )
            );
            after_clear(&target.root);
            crate::workers::set::apply_after_clear(&target.pane, org_root, &target.root, peer, store)
        }
    }
}

/// What `/clear` came to, from how the typing ended: the new conversation id, or the reason it is refused. The conversation id is what decides, because the line confirmation of `type_notice` is a reading of the status and
/// its time, which fails under load while `/clear` took effect (measured at load average 66-77 on 2026-12-06: the id changed, the confirmation did not). So after `Sent` and after `Unconfirmed` `changed` is read (it waits `ID_WAIT`);
/// after `Held` and `Failed` nothing was typed or the key was refused, so it is not read.
fn settle(typed: Typed, old: &str, changed: impl FnOnce() -> Option<String>) -> Result<String, String> {
    match typed {
        Typed::Held(hold) => Err(msg!(
            "restart.clear_not_sent",
            "/clear を送らない: {reason}",
            reason = notice_hold_text(&hold)
        )),
        Typed::Failed(reason) => Err(reason),
        Typed::Sent => changed().ok_or_else(|| {
            msg!(
                "restart.clear_unchanged",
                "/clear を入力し、セッションは受け取ったが、{seconds} 秒たっても会話の id が {old} のまま。`harness sessions` で確認する",
                seconds = ID_WAIT.as_secs(),
                old = old
            )
        }),
        Typed::Unconfirmed(_) | Typed::Unknown(_) => changed().ok_or_else(|| {
            msg!(
                "restart.clear_unconfirmed",
                "/clear を入力したが、{seconds} 秒たっても、セッションが受け取ったことも会話の id の変化も確認できない（id は {old} のまま）。`harness sessions` で確認する",
                seconds = ID_WAIT.as_secs(),
                old = old
            )
        }),
    }
}

/// The state of `peer`'s session as `type_notice` reads it.
fn sessions_state(peer: &Peer) -> Option<(Status, Option<i64>)> {
    Sessions::new().state_of(peer.pid)
}

/// Why the pane is not to be acted on now (the facts of `clear_gate`, then the facts a notice needs), None when it may be. The gate `/clear` and the restart of `auto` share.
fn hold_reason(target: &TargetPane, peer: &Peer, store: &Store) -> Option<String> {
    match gate_of(target, peer, store) {
        Err(hold) => Some(gate_text_at(&hold, &target.pane)),
        Ok(()) => pane_hold::notice_hold(&target.pane, peer, || {
            msg!("restart.clear_pane_unknown", "ペインの状態を読めない")
        }),
    }
}

/// `--check`: the same decision without typing anything. Prints what would be done and returns 0, or why it would not and returns 1.
fn check_only(target: &TargetPane, peer: &Peer, store: &Store) -> i32 {
    if let Some(reason) = hold_reason(target, peer, store) {
        println!(
            "\n{}",
            msg!(
                "restart.clear_check_hold",
                "--check なので何もしていない。今実行すると、次の理由で /clear を送らない: {reason}",
                reason = reason
            )
        );
        return 1;
    }
    println!(
        "\n{}",
        msg!(
            "restart.clear_check_send",
            "--check なので何もしていない。今実行すると、ペイン {pane} に /clear を入力し、会話の id が変わるのを待つ。",
            pane = target.pane
        )
    );
    // What the clearing of the working directories would remove (nothing is removed here; the conversation that `/clear` ends is still running, so its directories are kept until it has).
    crate::tmp_clean::cli::run::run(&target.root, -1, false);
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::core::notify::Hold as NoticeHold;

    fn unconfirmed() -> Typed {
        Typed::Unconfirmed("not confirmed".to_string())
    }

    #[test]
    fn a_clear_whose_line_was_not_confirmed_is_done_when_the_conversation_id_changed_and_refused_when_it_did_not() {
        // Passing: no confirmation but the id changed (a loaded machine) → done, as after `Sent`. Failing: no confirmation and no change → refused, with the /clear text (not the notice text).
        assert_eq!(
            settle(unconfirmed(), "old", || Some("new".to_string())),
            Ok("new".to_string())
        );
        let refused = settle(unconfirmed(), "old", || None).unwrap_err();
        assert!(
            refused.contains("old") && refused.contains(&ID_WAIT.as_secs().to_string()),
            "{refused}"
        );
        assert!(!refused.contains("保留") && !refused.contains("pending"), "{refused}");
        assert_eq!(
            settle(Typed::Sent, "old", || Some("new".to_string())),
            Ok("new".to_string())
        );
        assert!(settle(Typed::Sent, "old", || None).unwrap_err().contains("受け取った"));
    }

    #[test]
    fn the_id_is_not_read_when_nothing_was_typed_or_the_key_was_refused() {
        for typed in [Typed::Held(NoticeHold::Dead), Typed::Failed("tmux refused".to_string())] {
            let result = settle(typed, "old", || panic!("the id must not be read"));
            assert!(result.is_err());
        }
    }
}
