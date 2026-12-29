//! Sends a typed verb to whatever kind of thing is selected.
//!
//! What can be selected and what can be typed is decided by `targets` and `verbs`, which are pure. This only runs what was decided, and always says
//! one row before and one after: a build takes tens of seconds, so the output in between does not say whether it has finished. The start is announced when the
//! verb is started and the end by `Update::Done`, so the screen loop owns both rows, the single `busy` slot, and the result on the bottom line.
//!
//! **The one mount point is `handler_for`.** It has one line per kind (sessions, tools / services / ssh, servers); a kind with no handler
//! is answered with a row saying it is not supported, and the verb stops there.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::Instant;

use crate::msg;
use crate::watch::cli::session_actions;
use crate::watch::core::section::{ActionDone, Update};
use crate::watch::core::targets::{TargetKind, WatchTarget};
use crate::watch::core::types::event::Mark;
use crate::watch::io::background_job::BackgroundJob;
use crate::watch::io::sessions::SessionsReader;
use crate::watch::io::stream_command::{Emit, emit_to};
use crate::watch::io::tmux::tmux;
use crate::watch::io::tool_actions;

/// What a handler is given.
pub struct ActionContext {
    pub emit: Emit,
}

/// The three shapes a handler can have, by where it runs and who reports the end.
#[derive(Clone, Copy)]
pub enum Handler {
    /// Runs to completion on a thread of its own and returns whether it worked. The screen loop sends `Update::Done` when it returns.
    Blocking(fn(&WatchTarget, &str, &ActionContext) -> bool),
    /// Starts work that goes on after it returns (a streamed child), and returns whether it started. That work sends `Update::Done` itself, exactly once; when it
    /// did not start, the screen loop reports the failure.
    Detached(fn(&WatchTarget, &str, &Sender<Update>) -> bool),
    /// Runs on the screen loop's own thread with the terminal handed back to the person (a child that asks a question, such as `ssh-add`). The loop releases raw
    /// mode and the key reader before it and takes them back after.
    Foreground(fn(&WatchTarget, &str, &ActionContext) -> bool),
}

/// The handler of a verb on a kind of target, or None when the kind has no handler. **The one place that maps a kind to its handler**: one line per kind.
pub fn handler_for(kind: TargetKind, _verb: &str) -> Option<Handler> {
    match kind {
        // Sessions: stop and restart.
        TargetKind::Session => Some(Handler::Blocking(session_verb)),
        // Tools: update a CLI.
        TargetKind::Tool => Some(Handler::Detached(update_tool)),
        // Services: open the status page.
        TargetKind::Service => Some(Handler::Blocking(open_service_page)),
        // Ssh: add a key (a foreground handler).
        TargetKind::Ssh => Some(Handler::Foreground(add_ssh_key)),
        // Clone: start, stop and restart a dev server.
        TargetKind::Server => Some(Handler::Blocking(super::tree::verbs::server_verb)),
        // A pane is presentation (focus), settled by the screen loop before it gets here.
        TargetKind::Pane => None,
    }
}

/// A session row is stopped or restarted. The row is read again first: the panel the person looked at may be a second old, and a pid can have been taken over since, so the action runs
/// on the session as it is now (`cli::session_actions` refuses what is no longer the session, and what the watcher itself runs under). Its steps become events.
fn session_verb(target: &WatchTarget, verb: &str, context: &ActionContext) -> bool {
    let now_ms = crate::clock::now_ms();
    let rows = SessionsReader::from_env().read(now_ms, std::process::id());
    let Some(row) = target.pid.and_then(|pid| rows.iter().find(|row| row.pid == pid)) else {
        (context.emit)(
            Mark::Warn,
            msg!(
                "sessions.action.vanished",
                "{key}: 一覧に無い（終了したか、pid が別のプロセスに割り当てられた）",
                key = target.key
            ),
            None,
        );
        return false;
    };
    let outcome = match verb {
        "restart" => session_actions::restart_session(row, &tmux(), std::env::var("TMUX_PANE").ok().as_deref()),
        "stop" => session_actions::stop_session(row),
        _ => {
            unsupported(target, verb, &context.emit);
            return false;
        }
    };
    for step in outcome.steps {
        (context.emit)(step.mark, step.text, None);
    }
    outcome.ok
}

/// A service row carries the page a person would read, so the verb opens it, and says whether it opened: otherwise pressing the key does nothing visible.
fn open_service_page(target: &WatchTarget, _verb: &str, context: &ActionContext) -> bool {
    let url = target.url.clone().unwrap_or_default();
    match tool_actions::open_url(&url) {
        Ok(opener) => {
            (context.emit)(
                Mark::Step,
                msg!(
                    "watch.verb.opened",
                    "{url} を開いた（{opener}）",
                    url = url,
                    opener = opener
                ),
                None,
            );
            true
        }
        Err(reason) => {
            (context.emit)(Mark::Warn, reason, None);
            false
        }
    }
}

/// Lets the person add a key to the ssh-agent. The terminal is the child's for the duration, which is why this is a foreground handler.
fn add_ssh_key(_target: &WatchTarget, _verb: &str, context: &ActionContext) -> bool {
    match tool_actions::ssh_add() {
        Ok(()) => {
            (context.emit)(
                Mark::Step,
                msg!("watch.verb.key_added", "ssh-add: キーを追加した"),
                None,
            );
            true
        }
        Err(detail) => {
            (context.emit)(
                Mark::Warn,
                msg!(
                    "watch.verb.key_not_added",
                    "ssh-add はキーを追加しなかった: {detail}",
                    detail = detail
                ),
                None,
            );
            false
        }
    }
}

/// A tool row is the CLI itself, so the verb installs a new release of it: `<name> update`, streamed line by line.
fn update_tool(target: &WatchTarget, _verb: &str, updates: &Sender<Update>) -> bool {
    run_streamed(
        |inner| tool_actions::update_tool_tracked(&target.id, inner, &mut BackgroundJob::new(None)),
        target,
        "update",
        updates,
    )
}

/// Runs a streamed child that reports through a channel of its own, forwards what it says to the screen loop, and sends `Update::Done` when the child is gone.
/// The child's last event is a step on success and an error on failure, which is how the end is told apart. Returns whether it started; when it did not,
/// its reason has been forwarded and the caller reports the failed end.
fn run_streamed(
    start: impl FnOnce(Sender<Update>) -> bool,
    target: &WatchTarget,
    verb: &str,
    updates: &Sender<Update>,
) -> bool {
    let (inner, reports) = mpsc::channel::<Update>();
    let started = start(inner);
    if !started {
        for update in reports.try_iter() {
            let _ = updates.send(update);
        }
        return false;
    }
    let (key, verb, updates) = (target.key.clone(), verb.to_string(), updates.clone());
    let began = Instant::now();
    let forwarded = thread::Builder::new().name("watch-stream".to_string()).spawn(move || {
        let mut last = None;
        // Ends when the child has dropped its end of the channel, which is after its last event.
        for update in reports {
            if let Update::Event(event) = &update {
                last = Some(event.mark);
            }
            if updates.send(update).is_err() {
                return;
            }
        }
        let _ = updates.send(Update::Done(ActionDone {
            target: key,
            verb,
            ok: last != Some(Mark::Error),
            elapsed_ms: elapsed_ms(began),
        }));
    });
    forwarded.is_ok()
}

/// The row saying a verb has no handler yet.
fn unsupported(target: &WatchTarget, verb: &str, emit: &Emit) {
    emit(
        Mark::Warn,
        msg!(
            "watch.dispatch.unsupported",
            "{key}: {verb} はまだ使えない（このバージョンでは未対応）",
            key = target.key,
            verb = verb
        ),
        None,
    );
}

/// How a started verb ended up being run.
pub enum Started {
    /// A thread is running it and will send `Update::Done`, or it did not start and `Update::Done` (failed) is already on the channel behind its reason.
    Running,
    /// It must run on the screen loop's thread with the terminal handed back.
    Foreground(fn(&WatchTarget, &str, &ActionContext) -> bool),
}

/// Reports a verb that never ran as finished and failed, behind whatever event gave the reason.
fn send_failed(target: &WatchTarget, verb: &str, updates: &Sender<Update>) {
    let _ = updates.send(Update::Done(ActionDone {
        target: target.key.clone(),
        verb: verb.to_string(),
        ok: false,
        elapsed_ms: 0,
    }));
}

fn elapsed_ms(since: Instant) -> u64 {
    u64::try_from(since.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// Starts one verb without waiting for it. This never throws: a handler that panics becomes a failed `Update::Done`, so the loop's `busy` is always cleared (a
/// `busy` that stayed would refuse every later command with no way back but Ctrl-C).
pub fn start(target: &WatchTarget, verb: &str, updates: &Sender<Update>, now_ms: fn() -> i64) -> Started {
    let Some(handler) = handler_for(target.kind, verb) else {
        unsupported(target, verb, &emit_to(updates, now_ms));
        send_failed(target, verb, updates);
        return Started::Running;
    };
    match handler {
        Handler::Foreground(run) => Started::Foreground(run),
        Handler::Detached(run) => {
            let started = catch_unwind(AssertUnwindSafe(|| run(target, verb, updates))).unwrap_or(false);
            if !started {
                send_failed(target, verb, updates);
            }
            Started::Running
        }
        Handler::Blocking(run) => {
            let (thread_target, thread_verb, thread_updates) = (target.clone(), verb.to_string(), updates.clone());
            let spawned = thread::Builder::new()
                .name("watch-action".to_string())
                .spawn(move || run_blocking(run, &thread_target, &thread_verb, &thread_updates, now_ms));
            if spawned.is_err() {
                // The thread could not be created: report it as a finished, failed verb.
                send_failed(target, verb, updates);
            }
            Started::Running
        }
    }
}

/// The body of a blocking handler's thread: runs it, and reports its end exactly once whatever happened.
fn run_blocking(
    run: fn(&WatchTarget, &str, &ActionContext) -> bool,
    target: &WatchTarget,
    verb: &str,
    updates: &Sender<Update>,
    now_ms: fn() -> i64,
) {
    let began = Instant::now();
    let context = ActionContext {
        emit: emit_to(updates, now_ms),
    };
    let ok = catch_unwind(AssertUnwindSafe(|| run(target, verb, &context))).unwrap_or(false);
    let _ = updates.send(Update::Done(ActionDone {
        target: target.key.clone(),
        verb: verb.to_string(),
        ok,
        elapsed_ms: elapsed_ms(began),
    }));
}

/// Runs a foreground handler on the calling thread and returns whether it worked. Never panics out.
pub fn run_foreground(
    run: fn(&WatchTarget, &str, &ActionContext) -> bool,
    target: &WatchTarget,
    verb: &str,
    updates: &Sender<Update>,
    now_ms: fn() -> i64,
) -> bool {
    let context = ActionContext {
        emit: emit_to(updates, now_ms),
    };
    catch_unwind(AssertUnwindSafe(|| run(target, verb, &context))).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch::core::types::event::WatchEvent;
    use std::sync::mpsc;

    fn target(kind: TargetKind, key: &str) -> WatchTarget {
        WatchTarget {
            key: key.to_string(),
            kind,
            id: key.to_string(),
            verbs: vec!["stop"],
            note: None,
            pid: None,
            url: None,
            pane: None,
            resume: None,
        }
    }

    fn clock() -> i64 {
        7
    }

    #[test]
    fn a_kind_whose_wave_has_not_landed_is_answered_with_an_unsupported_row_and_a_failed_end() {
        // Every kind except a pane has a handler; a pane is presentation, settled by the screen loop before it gets here, so a verb that reaches `start` for one is unsupported.
        {
            let kind = TargetKind::Pane;
            let (sender, receiver) = mpsc::channel();
            let key = format!("{kind:?}:x");
            let started = start(&target(kind, &key), "stop", &sender, clock);
            assert!(matches!(started, Started::Running), "{kind:?}");
            drop(sender);
            let updates: Vec<Update> = receiver.try_iter().collect();
            // The reason first, then the failed end behind it, so the log reads in order.
            assert_eq!(updates.len(), 2, "{kind:?}: {updates:?}");
            assert!(
                matches!(&updates[1], Update::Done(ActionDone { ok: false, verb, .. }) if verb == "stop"),
                "{updates:?}"
            );
            match &updates[0] {
                Update::Event(event) => {
                    assert_eq!((event.mark, event.at_ms), (Mark::Warn, 7));
                    assert!(event.text.contains(&key) && event.text.contains("stop"), "{event:?}");
                }
                other => panic!("{other:?}"),
            }
        }
    }

    #[test]
    fn the_sessions_tools_services_and_ssh_verbs_have_a_handler_of_the_right_shape() {
        // The session verbs run to the end on a thread of their own (a stop waits up to 20 seconds), and the screen loop reports their end.
        for verb in ["stop", "restart"] {
            assert!(
                matches!(handler_for(TargetKind::Session, verb), Some(Handler::Blocking(_))),
                "{verb}"
            );
        }
        assert!(matches!(
            handler_for(TargetKind::Tool, "update"),
            Some(Handler::Detached(_))
        ));
        assert!(matches!(
            handler_for(TargetKind::Service, "open"),
            Some(Handler::Blocking(_))
        ));
        assert!(matches!(
            handler_for(TargetKind::Ssh, "add"),
            Some(Handler::Foreground(_))
        ));
        for verb in ["start", "stop", "restart"] {
            assert!(
                matches!(handler_for(TargetKind::Server, verb), Some(Handler::Blocking(_))),
                "{verb}"
            );
        }
        assert!(handler_for(TargetKind::Pane, "focus").is_none());
    }

    fn streamed(events: &'static [(Mark, &'static str)], starts: bool) -> (bool, Vec<Update>) {
        let (sender, receiver) = mpsc::channel();
        let began = run_streamed(
            move |inner| {
                if starts {
                    thread::spawn(move || {
                        for (mark, text) in events {
                            let _ = inner.send(Update::Event(WatchEvent {
                                at_ms: 1,
                                mark: *mark,
                                text: (*text).to_string(),
                                tone: None,
                            }));
                        }
                    });
                } else {
                    for (mark, text) in events {
                        let _ = inner.send(Update::Event(WatchEvent {
                            at_ms: 1,
                            mark: *mark,
                            text: (*text).to_string(),
                            tone: None,
                        }));
                    }
                }
                starts
            },
            &target(TargetKind::Tool, "tool:claude"),
            "update",
            &sender,
        );
        // Wait for the forwarding thread to finish: the channel closes when the last sender is gone.
        let mut seen = Vec::new();
        while let Ok(update) = receiver.recv_timeout(std::time::Duration::from_millis(500)) {
            let done = matches!(update, Update::Done(ActionDone { .. }));
            seen.push(update);
            if done {
                break;
            }
        }
        (began, seen)
    }

    #[test]
    fn a_streamed_child_is_forwarded_and_its_end_is_told_from_its_last_event() {
        // Passing example: a child ending with a step is a successful verb, and every line was forwarded before the end.
        let (began, seen) = streamed(
            &[(Mark::Info, "  downloading"), (Mark::Step, "claude update が終わった")],
            true,
        );
        assert!(began);
        assert_eq!(seen.len(), 3, "{seen:?}");
        assert!(
            matches!(&seen[2], Update::Done(ActionDone { ok: true, verb, target, .. }) if verb == "update" && target == "tool:claude")
        );
        // Failing example: a child ending with an error is a failed verb.
        let (_, seen) = streamed(&[(Mark::Error, "claude update が失敗した")], true);
        assert!(
            matches!(seen.last(), Some(Update::Done(ActionDone { ok: false, .. }))),
            "{seen:?}"
        );
        // A child that did not start: its reason is forwarded, no end is sent here (the caller reports the failure).
        let (began, seen) = streamed(&[(Mark::Error, "claude update を起動できなかった")], false);
        assert!(!began);
        assert_eq!(seen.len(), 1);
        assert!(matches!(&seen[0], Update::Event(event) if event.mark == Mark::Error));
    }

    /// Everything `start` sent until the one `Update::Done`, which every started verb ends with. Gives up (and fails the test) after `EVENT_LIMIT`.
    fn until_done(receiver: &mpsc::Receiver<Update>) -> Vec<Update> {
        let mut seen = Vec::new();
        loop {
            let update = receiver
                .recv_timeout(crate::test_support::EVENT_LIMIT)
                .expect("a verb must end with Update::Done");
            let done = matches!(update, Update::Done(ActionDone { .. }));
            seen.push(update);
            if done {
                return seen;
            }
        }
    }

    #[test]
    fn a_service_row_without_a_page_says_so_and_ends_failed_instead_of_opening_anything() {
        // The service row has no URL: nothing is opened, the reason is the one event, and the verb ends failed exactly once.
        let (sender, receiver) = mpsc::channel();
        let started = start(&target(TargetKind::Service, "service:claude"), "open", &sender, clock);
        assert!(matches!(started, Started::Running));
        let seen = until_done(&receiver);
        assert_eq!(seen.len(), 2, "{seen:?}");
        assert!(
            matches!(&seen[0], Update::Event(event) if event.mark == Mark::Warn),
            "{seen:?}"
        );
        assert!(
            matches!(&seen[1], Update::Done(ActionDone { ok: false, verb, target, .. }) if verb == "open" && target == "service:claude"),
            "{seen:?}"
        );
    }

    #[test]
    fn a_tool_update_that_cannot_be_started_ends_failed_and_one_that_runs_ends_ok() {
        // The tool's id is the program that is run as `<id> update`. A program that does not exist is reported with its reason and ends failed.
        let (sender, receiver) = mpsc::channel();
        let mut missing = target(TargetKind::Tool, "tool:missing");
        missing.id = "/nonexistent-dir/no-such-tool".to_string();
        assert!(matches!(start(&missing, "update", &sender, clock), Started::Running));
        let seen = until_done(&receiver);
        assert!(
            matches!(seen.first(), Some(Update::Event(event)) if event.mark == Mark::Error),
            "{seen:?}"
        );
        assert!(
            matches!(seen.last(), Some(Update::Done(ActionDone { ok: false, verb, .. })) if verb == "update"),
            "{seen:?}"
        );
        // Passing example: a program that prints a line and exits 0 is an update that worked.
        let dir = crate::tempdir::TempDir::new("dispatch-update").expect("a directory");
        let script = dir.path.join("tool");
        crate::process::test_exec::write_exec(&script, "#!/bin/sh\necho updated\n");
        let (sender, receiver) = mpsc::channel();
        let mut working = target(TargetKind::Tool, "tool:working");
        working.id = script.display().to_string();
        assert!(matches!(start(&working, "update", &sender, clock), Started::Running));
        let seen = until_done(&receiver);
        assert!(
            matches!(seen.last(), Some(Update::Done(ActionDone { ok: true, verb, target, .. })) if verb == "update" && target == "tool:working"),
            "{seen:?}"
        );
    }

    #[test]
    fn a_foreground_verb_is_handed_back_to_the_screen_loop_unrun_and_runs_with_its_panics_contained() {
        // `ssh-add` needs the terminal: `start` only hands the handler back and runs nothing, so nothing is sent.
        let (sender, receiver) = mpsc::channel();
        let started = start(&target(TargetKind::Ssh, "ssh:agent"), "add", &sender, clock);
        assert!(matches!(started, Started::Foreground(_)));
        drop(sender);
        assert_eq!(receiver.try_iter().count(), 0);
        // The loop then runs it on its own thread through `run_foreground`: what it says is sent as events and its answer is returned.
        let (sender, receiver) = mpsc::channel();
        let ssh = target(TargetKind::Ssh, "ssh:agent");
        let said = run_foreground(
            |_, _, context| {
                (context.emit)(Mark::Step, "key added".to_string(), None);
                true
            },
            &ssh,
            "add",
            &sender,
            clock,
        );
        assert!(said);
        assert!(
            matches!(receiver.try_recv(), Ok(Update::Event(event)) if event.text == "key added" && event.at_ms == 7)
        );
        // Failing examples: a handler that returns false is false, and one that panics is false too instead of unwinding into the loop.
        assert!(!run_foreground(|_, _, _| false, &ssh, "add", &sender, clock));
        assert!(!run_foreground(|_, _, _| panic!("boom"), &ssh, "add", &sender, clock));
    }

    #[test]
    fn a_blocking_handlers_end_is_reported_once_even_when_it_panics() {
        let run_one = |handler: fn(&WatchTarget, &str, &ActionContext) -> bool| -> Vec<Update> {
            let (sender, receiver) = mpsc::channel();
            run_blocking(
                handler,
                &target(TargetKind::Server, "server:web"),
                "stop",
                &sender,
                clock,
            );
            drop(sender);
            receiver.try_iter().collect()
        };
        let good = run_one(|_, _, context| {
            (context.emit)(Mark::Step, "working".to_string(), None);
            true
        });
        assert_eq!(good.len(), 2);
        assert!(matches!(&good[0], Update::Event(event) if event.text == "working"));
        assert!(
            matches!(&good[1], Update::Done(ActionDone { ok: true, verb, target, .. }) if verb == "stop" && target == "server:web")
        );
        // Failing example: a handler that returns false, and one that panics, both end as a failed verb, once.
        let failed = run_one(|_, _, _| false);
        assert!(matches!(
            failed.as_slice(),
            [Update::Done(ActionDone { ok: false, .. })]
        ));
        let bad = run_one(|_, _, _| panic!("boom"));
        assert!(
            matches!(bad.as_slice(), [Update::Done(ActionDone { ok: false, .. })]),
            "{bad:?}"
        );
    }
}
