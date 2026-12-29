//! `harness message send`: decide the sender and the target, write the message, and notify the target when it can be reached.
//!
//! The steps in the order they can stop: the body (read, then checked), the places on disk, the sender, then one of two ways. Outside the sandbox the name in `--to` is resolved against the live sessions, the
//! message is written (pending) and logged, and the target's oldest pending message is notified if the target is idle. Inside Codex's sandbox the name cannot be resolved (no process is visible) and nothing
//! outside the temporary directory can be written, so an entry is left in the outbox with the name as typed. `--check` goes through the same decisions and writes nothing, not even the directories.

use super::args::Send;
use super::body::read_body;
use crate::launch::CLAUDE;
use crate::message::core::body::check_body;
use crate::message::core::notify::{Hold, hold_text, judge};
use crate::message::core::schema::Message;
use crate::message::core::target::{Peer, parse_query};
use crate::message::core::tune::{BODY_MAX_BYTES, RECENT_KEY_SECONDS};
use crate::message::io::dirs::{self, Dirs};
use crate::message::io::me::{Sender, sender};
use crate::message::io::notify::Outcome;
use crate::message::io::outbox;
use crate::message::io::pane::facts;
use crate::message::io::peers::{Sessions, resolve_to};
use crate::message::io::relay::relay;
use crate::message::io::salt::salt;
use crate::message::io::store::Store;
use crate::msg;
use crate::session_status::Status;

/// Prints the reason and gives the exit code of a stop.
fn stop(reason: &str) -> i32 {
    eprintln!("message: {reason}");
    1
}

/// A stop before anything was written: the reason, and that nothing was sent.
fn refused(reason: &str) -> i32 {
    stop(reason);
    eprintln!("{}", msg!("message.nothing_sent", "何も送っていない。"));
    1
}

/// What a send would do or did, as the lines printed.
fn say(lines: &[String]) {
    for line in lines {
        println!("{line}");
    }
}

fn run_outbox(request: &Send, body: String, dirs: &Dirs, from: &Sender) -> i32 {
    if let Err(why) = parse_query(&request.to) {
        return refused(&why);
    }
    let now = crate::clock::now_ms();
    let entry = Message::pending(
        now,
        salt(),
        from.ident.clone(),
        request.to.clone(),
        body,
        request.reply_to.clone(),
    );
    let place = outbox::sender_dir(&dirs.outbox, &from.ident);
    if request.check {
        say(&[
            msg!("message.check_sender", "送り手: {from}", from = from.ident),
            msg!(
                "message.check_outbox",
                "Codex の sandbox の中なので、名前を解決も通知もしない。送り箱 {place} に 1 件残す（宛先は書かれたまま: {to}）",
                place = place.display(),
                to = request.to
            ),
            msg!("message.checked", "--check なので何も書いていない。"),
        ]);
        return 0;
    }
    match outbox::write(&dirs.outbox, &from.ident, &entry) {
        Ok(path) => {
            say(&[
                msg!(
                    "message.sent_id",
                    "送った: {id}（{from} → {to}）",
                    id = entry.id,
                    from = from.ident,
                    to = request.to
                ),
                msg!(
                    "message.outboxed",
                    "Codex の sandbox の中なので、送り箱 {path} に残した。宛先の解決と通知は、sandbox の外から行われる",
                    path = path.display()
                ),
            ]);
            0
        }
        Err(why) => refused(&why),
    }
}

/// The plan of `--check` outside the sandbox: who, and whether a notice would be typed now.
fn run_check(from: &Sender, target: &Peer, sessions: &mut Sessions, waiting: bool) -> i32 {
    let status = sessions
        .state_of(target.pid)
        .map_or(Status::Unreadable, |(status, _)| status);
    let verdict = match target.pane.as_deref().map(|pane| facts(pane, target.pid, &status)) {
        Some(Ok(Some(now))) => judge(&now, RECENT_KEY_SECONDS),
        Some(Err(unanswered)) => Err(Hold::Unanswered(unanswered.to_string())),
        Some(Ok(None)) | None => Err(Hold::Dead),
    };
    let action = match verdict {
        _ if waiting => msg!(
            "message.check_waiting",
            "書くが、通知は入力しない（宛先には待っているフックがあり、そのフックが宛先に通知を渡す）"
        ),
        Ok(()) => msg!(
            "message.check_notify",
            "宛先は idle なので、書いた後に通知の 1 行をペインに入力する"
        ),
        Err(hold) => msg!(
            "message.check_hold",
            "書くが、通知は入力せずに保留する（{why}）",
            why = hold_text(&hold)
        ),
    };
    say(&[
        msg!("message.check_sender", "送り手: {from}", from = from.ident),
        msg!(
            "message.check_target",
            "宛先: {to}（ペイン {pane}、状態 {status}）",
            to = target.ident,
            pane = target.pane.clone().unwrap_or_default(),
            status = status
        ),
        action,
        msg!("message.checked", "--check なので何も書いていない。"),
    ]);
    0
}

pub fn report(outcome: &Outcome, message: &Message) {
    let sent = msg!(
        "message.sent_id",
        "送った: {id}（{from} → {to}）",
        id = message.id,
        from = message.from,
        to = message.to
    );
    println!("{sent}");
    match outcome {
        Outcome::Notified(id) if *id == message.id => {
            println!(
                "{}",
                msg!("message.notified", "通知した（宛先のペインに通知の 1 行を入力した）")
            );
        }
        Outcome::Notified(id) => println!(
            "{}",
            msg!(
                "message.notified_older",
                "通知した（宛先のペインに入力した通知は、先に保留していた {id} のもの。宛先は読んでいないメッセージを全部読める）",
                id = id
            )
        ),
        Outcome::Waiting(_) => println!(
            "{}",
            msg!(
                "message.waiting",
                "保留した（宛先には待っているフックがある。そのフックが宛先に通知を渡す）"
            )
        ),
        Outcome::Held(_, hold) => println!("{}", msg!("message.held", "保留した: {why}", why = hold_text(hold))),
        Outcome::Failed(_, why) => eprintln!(
            "{}",
            msg!(
                "message.not_notified",
                "保留した（通知を入力できなかった）: {why}",
                why = why
            )
        ),
        Outcome::Unknown(id, why) if *id == message.id => {
            eprintln!("{}", msg!("message.keys_lost", "書いた: {why}", why = why));
        }
        // The one tried was an older one: this message is still pending.
        Outcome::Unknown(id, why) => eprintln!(
            "{}",
            msg!(
                "message.keys_lost_older",
                "保留した（通知を入力しようとしたのは、先に保留していた {id} のもの）: {why}",
                id = id,
                why = why
            )
        ),
        Outcome::Nothing => {}
    }
}

fn run_inside(
    request: &Send,
    body: String,
    dirs: &Dirs,
    from: &Sender,
    peers: &[Peer],
    sessions: &mut Sessions,
) -> i32 {
    let me = match from.me() {
        Ok(me) => me,
        Err(unanswered) => return refused(&String::from(unanswered)),
    };
    let target = match resolve_to(&request.to, peers, &me, Some(crate::config::repo_root::root())) {
        Ok(target) => target.clone(),
        Err(why) => return refused(&why),
    };
    if request.check {
        let waiting = target.agent == CLAUDE && Store::at(&dirs.store).waiter_held(&target.ident);
        return run_check(from, &target, sessions, waiting);
    }
    match relay(dirs, &from.ident, &target, body, request.reply_to.clone(), sessions) {
        Ok((message, outcome)) => {
            report(&outcome, &message);
            0
        }
        // The message may already be in the store when the notice step fails.
        Err(why) => {
            stop(&why);
            eprintln!(
                "{}",
                msg!(
                    "message.send_failed",
                    "harness message list でメッセージが残っているかを確認する。残っていれば、もう一度送らない（宛先のフックが知らせる）。無ければ、もう一度送る。"
                )
            );
            1
        }
    }
}

/// Runs `harness message send`.
pub fn run(request: &Send) -> i32 {
    let body = match read_body(&request.body) {
        Ok(body) => body,
        Err(why) => return refused(&why),
    };
    if let Err(why) = check_body(&body, BODY_MAX_BYTES) {
        return refused(&why);
    }
    let dirs = match dirs::current() {
        Ok(dirs) => dirs,
        Err(why) => return refused(&why),
    };
    let mut sessions = Sessions::new();
    // Who is sending does not need the panes; finding the target does.
    let (peers, unanswered) = match sessions.peers() {
        Ok(peers) => (peers, None),
        Err(incomplete) => {
            let unanswered = incomplete.unanswered.clone();
            (incomplete.without_panes(), Some(unanswered))
        }
    };
    let from = match sender(&peers) {
        Ok(from) => from,
        Err(why) => return refused(&why),
    };
    if from.sandboxed {
        return run_outbox(request, body, &dirs, &from);
    }
    if !std::path::Path::new("/proc/self/cmdline").is_file() {
        return refused(&msg!(
            "message.no_proc",
            "/proc の無い OS では、送り手と宛先が動いているかを決められないので、送らない（read と list は使える）"
        ));
    }
    if let Some(unanswered) = unanswered {
        return refused(&String::from(unanswered));
    }
    run_inside(request, body, &dirs, &from, &peers, &mut sessions)
}
