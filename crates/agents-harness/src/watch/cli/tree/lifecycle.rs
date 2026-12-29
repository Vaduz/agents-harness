//! The order inside a server's start and restart.
//!
//! **The order inside a restart is the point of this file**: build, then prepare, then stop, then start. Everything that can fail happens **while the old server is still serving**,
//! so a failure leaves something running rather than nothing. And **adoption is not a start**: a detached server is still running when the next watch opens, and `start` is
//! called on every server the watch owns at startup; preparing for a start that is not going to happen would rewrite the material a live server is serving from.

use crate::msg;
use crate::watch::cli::tree::report::{failure, step, step_ok};
use crate::watch::cli::tree::settings::server::ServerKind;
use crate::watch::cli::tree::{Managed, TreeRuntime};
use crate::watch::core::package_manager::run_command;
use crate::watch::core::types::{
    clone::ServerState,
    event::{Mark, Tone},
};
use crate::watch::io::built_mark;
use crate::watch::io::git;
use crate::watch::io::package_manager::package_manager_at;
use crate::watch::io::stream_command::Emit;

fn say(emit: &Emit, (mark, text, tone): (Mark, String, Option<Tone>)) {
    emit(mark, text, tone);
}

/// Runs one named script, saying so on both sides: a build takes tens of seconds, and a step that only prints when it fails leaves the screen silent for all of them.
fn run_named(rt: &TreeRuntime, id: &str, script: &str, what: &str, emit: &Emit) -> bool {
    let manager = package_manager_at(&rt.root).manager;
    say(
        emit,
        step(msg!(
            "watch.tree.script_begin",
            "{id}: {manager} run {script} ...",
            id = id,
            manager = manager,
            script = script
        )),
    );
    let (program, args) = run_command(manager, script);
    let done = rt.steps.run(&program, &args, &rt.root, emit);
    if done.ok {
        say(
            emit,
            step_ok(msg!(
                "watch.tree.script_done",
                "{id}: {script} が終わった",
                id = id,
                script = script
            )),
        );
    } else {
        say(
            emit,
            failure(msg!(
                "watch.tree.script_failed",
                "{id}: {what}（{script}）が失敗した（{detail}）。サーバは停止も起動もしていない",
                id = id,
                what = what,
                script = script,
                detail = done.detail.unwrap_or_default()
            )),
        );
    }
    done.ok
}

/// The preparation before a start: the `pre_start` script, if there is one. A failure leaves the old server running, exactly as a failed build does.
fn prepared(rt: &TreeRuntime, managed: &Managed, emit: &Emit) -> bool {
    match &managed.spec.kind {
        ServerKind::Script {
            pre_start: Some(script),
            ..
        } => run_named(rt, &managed.spec.id, script, "pre_start", emit),
        _ => true,
    }
}

/// Starts the server, unless it is up already (a server adopted from an earlier watch, or one the person pressed start on twice): then the start only says so.
pub fn start(rt: &TreeRuntime, managed: &Managed, emit: &Emit) -> bool {
    if managed.server.row().state == ServerState::Up {
        return managed.server.start(emit);
    }
    prepared(rt, managed, emit) && managed.server.start(emit)
}

pub fn stop(managed: &Managed, emit: &Emit) -> bool {
    managed.server.stop(emit)
}

/// Builds, prepares, stops, starts. Returns whether the server ended up running. The build and the preparation both run **before the stop**, so a failure of either returns
/// whether the old server is still up.
///
/// It also keeps the note of which commit the build came from (`built_mark`), because every route to a rebuild passes through here (the watch's pull, an out-of-date server found by
/// `drift`, the verb typed on the dashboard). HEAD is read **before** the build: a commit made while it runs is not in the build, and must still count as a change. The note is
/// written once the build and the preparation have both succeeded, so a failure leaves the note, and the old server, as they were; the failure is remembered against that HEAD so that
/// `drift` does not run the same build again until HEAD moves.
pub fn restart(rt: &TreeRuntime, managed: &Managed, emit: &Emit) -> bool {
    let id = &managed.spec.id;
    let head = git::head(&rt.root).ok();
    let failed = |rt: &TreeRuntime| {
        if let Some(head) = &head {
            rt.lock().failed.insert(id.clone(), head.clone());
        }
        managed.server.row().state == ServerState::Up
    };
    if let ServerKind::Script {
        build: Some(script), ..
    } = &managed.spec.kind
        && !run_named(rt, id, script, "build", emit)
    {
        return failed(rt);
    }
    if !prepared(rt, managed, emit) {
        return failed(rt);
    }
    if let Some(head) = &head {
        built_mark::write(&rt.log_dir, id, head);
        rt.lock().failed.remove(id);
    }
    managed.server.stop(emit);
    managed.server.start(emit)
}
