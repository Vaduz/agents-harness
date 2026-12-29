//! The hooks of `harness message` at the end of a turn: `message-wait` for Claude (after `Stop`, and after `StopFailure` when an API error ended the turn) and `message-stop` for Codex (after `Stop`)
//! (→ docs/decisions/message.md#保留の通知は-claude-の-asyncrewake-と-codex-の-stop-の-hook-で届ける).
//!
//! Neither blocks anything (→ src/agents_harness/docs/hooks.md#操作を止めるフックは-pretooluse-の-guard-だけ). `message-wait` is wired with `asyncRewake`: it runs in the background, and its exit code 2 with a text on the standard error
//! wakes Claude with that text; every other way out is 0. In a non-interactive run (`claude -p`) it does not wait (`core::noninteractive`). `message-stop` is wired as an `async` hook: its exit code means nothing, and it ends with 0. They read the conversation id from the `session_id` of
//! the standard input, as both hosts pass it, and never from the environment, since a hook is not a command of the session and need not see its variables. Telling a non-interactive run reads two variables
//! the host sets, as a sign that may be absent: without them the hook waits.

use std::path::Path;
use std::thread::sleep;
use std::time::Instant;

use crate::hooks::util;
use crate::launch::{CLAUDE, CODEX};
use crate::message::core::ids::ident;
use crate::message::core::notify::Hold;
use crate::message::core::schema::Message;
use crate::message::core::target::{Me, Peer};
use crate::message::core::tune::{STOP_LIMIT, STOP_STEP, WAIT_LIMIT, WAIT_STEP};
use crate::message::core::wait::{HookArgs, parse_hook_args, wake_text};
use crate::message::io::deliver::{Delivery, Waiting, deliver, keep};
use crate::message::io::dirs::{self, Dirs};
use crate::message::io::log::Log;
use crate::message::io::noninteractive::is_noninteractive;
use crate::message::io::notify::{Outcome, notify_oldest};
use crate::message::io::pane::pane_sessions;
use crate::message::io::peers::Sessions;
use crate::message::io::retry::{self, AfterFailure};
use crate::message::io::settings;
use crate::message::io::store::Store;
use crate::message::io::waiter::{self, Ended, Presence};
use crate::own_agent::{Terminal, own_agent};
use crate::process::tmux::Unanswered;

/// What a hook starts with.
struct Started {
    opts: HookArgs,
    session_id: String,
    /// The working directory of the session, from the payload (empty when it has none).
    cwd: String,
    /// The payload the host gave, for what else a hook does with it.
    payload: serde_json::Value,
    dirs: Dirs,
    store: Store,
}

/// The arguments, the conversation id and the places, or None when the hook has nothing to do (it prints why when the arguments are wrong, and says nothing for the rest: a hook must not be noisy on a
/// machine where the places cannot be made).
fn start(name: &str, args: &[String], limit: std::time::Duration, step: std::time::Duration) -> Option<Started> {
    let opts = match parse_hook_args(args, limit, step) {
        Ok(opts) => opts,
        Err(why) => {
            eprintln!("{name}: {why}");
            return None;
        }
    };
    let payload = util::read_payload();
    let session_id = util::text(&payload, "session_id");
    if session_id.is_empty() {
        return None;
    }
    let dirs = dirs::current().ok()?;
    let store = Store::at(&dirs.store);
    store.prepare().ok()?;
    Some(Started {
        opts,
        session_id,
        cwd: util::text(&payload, "cwd"),
        payload,
        dirs,
        store,
    })
}

/// `harness hook message-wait`: after a turn that ended normally (`Stop`), holds the waiter lock of this Claude session, and waits for a message to it. After a turn that ended with an API error
/// (`StopFailure`), waits the delay for this many failures in a row and then takes what the session has not read (`io::retry`). Exits with 2 and the notice lines on the standard error when there is something
/// to wake it for, and with 0 in every other case (another waiter holds the lock, the limit passed, the session is gone, nothing is scheduled).
pub fn wait(args: &[String]) -> i32 {
    let Some(Started {
        opts,
        session_id,
        payload,
        store,
        ..
    }) = start("message-wait", args, WAIT_LIMIT, WAIT_STEP)
    else {
        return 0;
    };
    let me = ident(CLAUDE, &session_id);
    let failed = util::text(&payload, "hook_event_name") == "StopFailure";
    // A normal turn ends the run of failures whether or not this run becomes the waiter.
    if !failed {
        retry::forget(&store, &me);
    }
    let retention = settings::read();
    let log = Log::in_dir(store.dir());
    let pane = std::env::var("TMUX_PANE").unwrap_or_default();
    let agent = own_agent(&pane)
        .filter(|own| own.agent == CLAUDE && own.terminal == Terminal::Own)
        .map(|own| own.pid);
    // A non-interactive run ends when this hook ends. It gets one look (a message that arrived during the run still wakes it) and no wait, and nothing is scheduled after a failure
    // (→ docs/decisions/message.md#claude-の非対話の実行では待つ-hook-は保留を-1-回だけ探して終わる).
    if is_noninteractive(agent) {
        if failed {
            return 0;
        }
        return wake(&waiter::claim(&store, &log, retention.lines, &me));
    }
    let mut presence = Presence::of(agent, &session_id);
    if failed {
        let after = AfterFailure {
            store: &store,
            log: &log,
            max_lines: retention.lines,
            ident: &me,
            delays: &opts.retry,
            limit: opts.limit,
            step: opts.step,
        };
        return wake(&retry::wait_after_failure(&after, &mut presence));
    }
    let Ok(lock) = store.take_waiter(&me) else {
        return 0;
    };
    let found = match waiter::wait(&store, &log, retention.lines, &me, opts.limit, opts.step, &mut || {
        presence.here()
    }) {
        Ended::Delivered(found) => found,
        Ended::Gone => return 0,
        // A `send` that saw the lock held after the last look left its message to this hook, and it is looked for once more with the lock let go: from here a `send` types the notice itself.
        Ended::Expired => {
            drop(lock);
            waiter::claim(&store, &log, retention.lines, &me)
        }
    };
    wake(&found)
}

/// The end of `message-wait`: 2 with the notice lines on the standard error when there is something to wake Claude for, 0 when there is nothing.
fn wake(found: &[Message]) -> i32 {
    if found.is_empty() {
        return 0;
    }
    eprintln!("{}", wake_text(found));
    2
}

/// Whether a hold is one that passes: the session is not idle yet, a person is typing, or the screen is in copy mode. A pane that is gone, or one the agent is not under, does not pass.
fn passes(hold: &Hold) -> bool {
    matches!(
        hold,
        Hold::NotIdle(_) | Hold::CopyMode | Hold::RecentKey(_) | Hold::Unanswered(_)
    )
}

/// The live sessions and this one as a sender, both with their panes. Err when tmux did not answer.
fn located(sessions: &mut Sessions, ident: &str) -> Result<(Vec<Peer>, Me), Unanswered> {
    let peers = sessions.peers().map_err(|incomplete| incomplete.unanswered)?;
    let listed = peers
        .iter()
        .find(|peer| peer.ident == ident)
        .and_then(|peer| peer.tmux_session.clone());
    let tmux_session = match (listed, std::env::var("TMUX_PANE")) {
        (None, Ok(pane)) => pane_sessions()?.get(&pane).cloned(),
        (listed, _) => listed,
    };
    let me = Me {
        ident: ident.to_string(),
        tmux_session,
    };
    Ok((peers, me))
}

/// `harness hook message-stop`: at the end of a Codex turn, delivers this session's outbox, then waits for the session to be idle and types the notice for what is pending for it. Always ends with 0.
pub fn stop(args: &[String]) -> i32 {
    let Some(Started {
        opts,
        session_id,
        cwd,
        payload,
        dirs,
        store,
    }) = start("message-stop", args, STOP_LIMIT, STOP_STEP)
    else {
        return 0;
    };
    let ident = ident(CODEX, &session_id);
    let retention = settings::read();
    let log = Log::in_dir(store.dir());
    let mut sessions = Sessions::new();
    let root = crate::config::repo_root::find_root_from((!cwd.is_empty()).then(|| Path::new(&cwd)));
    let organizer_root = root
        .as_deref()
        .map(|root| crate::clone_place::here_of(Path::new(root)).organizer_root);
    // Delivering needs to know where each session is: without it a target is "not found" and its entry would be answered as refused. When tmux does not say, the entries stay for the next turn, which
    // is when delivering is tried anyway.
    let mine = match located(&mut sessions, &ident) {
        Ok((peers, me)) => {
            let mine = peers.iter().find(|peer| peer.ident == ident).cloned();
            deliver(
                &Delivery {
                    outbox: &dirs.outbox,
                    store: &store,
                    log: &log,
                    max_lines: retention.lines,
                    peers: &peers,
                    me: &me,
                    root: root.as_deref().map(Path::new),
                    organizer_root: organizer_root.as_deref(),
                },
                &mut sessions,
            );
            mine
        }
        Err(unanswered) => {
            eprintln!("message-stop: {unanswered}");
            keep(
                &Waiting {
                    outbox: &dirs.outbox,
                    store: &store,
                    log: &log,
                    max_lines: retention.lines,
                    sender: &ident,
                    root: root.as_deref().map(Path::new),
                },
                &unanswered.to_string(),
            );
            None
        }
    };
    // The records of the reports typed in the sandbox are written now that their messages are delivered (→ docs/decisions/tasks.md#worker-の担当は-clone-ごとの追記だけの記録から読み機械で見る).
    crate::tasks::io::outbox::deliver_reports(&dirs, root.as_deref().map(Path::new), &ident, &store);
    // What the session said in this turn is kept (this hook is `async`, so the end of the turn is not held up by it), after the messages are delivered, and before the wait below. It prints nothing.
    crate::recall::io::hook::on_stop(CODEX, &payload);
    // One run waits for the idle state; a run that starts while another waits has nothing more to do, since the first one types for everything pending.
    let Ok(_waiting) = store.take_waiter(&ident) else {
        return 0;
    };
    let Some(mine) = mine else {
        return 0;
    };
    let start = Instant::now();
    loop {
        if store.pending_for(&ident).is_empty() {
            return 0;
        }
        match notify_oldest(&store, &log, retention.lines, &mut sessions, &mine) {
            Ok(Outcome::Held(_, hold)) if passes(&hold) => {}
            _ => return 0,
        }
        if start.elapsed() >= opts.limit {
            return 0;
        }
        sleep(opts.step);
    }
}
