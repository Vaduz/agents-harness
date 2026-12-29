//! Builds the plan to restart the pane of a Worker (the flags, the launch line, the tmux sequence with who ran the command added to the record) and carries it out.
//! Each stage stops with its own message, even with `--check`.

use std::path::Path;

use crate::launch_flags::{Basis, Build, FlagSet};
use crate::launch_line::for_clone;
use crate::msg;
use crate::watch::io::processes::proc_cmdline;

use super::Caller;
use super::conversation::target_conversation;
use super::target::{TargetPane, find_target};
use crate::process::tmux::here;
use crate::restart::args::{Mode, Options};
use crate::restart::assemble;
use crate::restart::role::{BY_ROLE, TARGET_ROLE};
use crate::restart::{Clean, Copy, Plan, carry_out, refuse};

/// The flags of the restarted agent and where they came from. --new and --closed build from [launch] of the clone of the side that ran the command (`root`). --resume reuses argv, unless `--from-config` was
/// given, which builds from [launch] the same way (with --new it changes nothing, since --new always builds from it).
fn target_flags(mode: Mode, from_config: bool, target: &TargetPane, root: &Path) -> Result<FlagSet, String> {
    assemble::flags(
        &proc_cmdline(target.pid as u32),
        &Build {
            agent: target.agent,
            role: TARGET_ROLE,
            org_root: root,
            root,
            basis: match (mode, from_config) {
                (Mode::Resume, false) => Basis::ArgvFirst,
                (Mode::Resume, true) => Basis::Requested,
                _ => Basis::ConfigOnly,
            },
            worker: crate::launch::profile::number_in(root, &target.root),
        },
    )
}

/// What to show and hand to tmux for the target pane. `flags` are the flags and where they came from, and `session` is the conversation id (empty for a new session).
fn other_plan(
    mode: Mode,
    target: &TargetPane,
    session: &str,
    flags: FlagSet,
    caller: &Caller,
    copy: Copy,
) -> Result<Plan, String> {
    // A restart that starts a new conversation (`--new`, and `--closed` when it restarts) gives the new pane the `PATH` of the clone's pin at that moment. A pin older than the handover leaves
    // an executable in it that fails on the commands the harness tells the Worker to type, even after the pin is raised. A resumed conversation is the way out for a pane that already has one, so it is not stopped.
    if mode != Mode::Resume
        && let Some(pin) = crate::pin::launch_gate::below_handover(&target.root)
    {
        return Err(crate::pin::launch_gate::refusal(&target.root, &pin));
    }
    let resumed = if mode == Mode::Resume { session } else { "" };
    // A new conversation in a Worker clone whose task is being worked starts on its own (the clone is the target's, not the caller's; `launch_line::for_clone` reads it).
    let line = for_clone(
        TARGET_ROLE,
        &flags.list,
        resumed,
        &target.role_file,
        target.agent,
        &target.root,
    );
    // The sequence handed to tmux: the record (with who ran the command added) and the launch line, aimed at the target pane. No delay (the seconds are 0).
    // Not known is not "starts no agent": a tmux that does not answer stops the restart here.
    let pane_start = here().pane_start_command(&target.pane)?;
    let command = assemble::Sequence {
        pane: &target.pane,
        root: &target.root,
        line: &line,
        mode: mode.record_name(),
        previous: session,
        pid: target.pid,
        role: TARGET_ROLE,
        delay: 0,
        requested: crate::clock::now(),
        requested_boot: crate::clock::boot_now(),
        by: Some(assemble::By {
            pane: caller.pane,
            role: BY_ROLE,
            session: caller.session,
        }),
        pane_start: pane_start.as_deref(),
    }
    .command()?;
    Ok(Plan {
        header: msg!(
            "restart.plan_target",
            "対象のペイン: {target}（{target_ref}・{agent} の pid {pid}・ディレクトリ {root}・役割 {role}）",
            target = target.pane,
            target_ref = target.pane_ref,
            agent = target.agent,
            pid = target.pid,
            root = target.root.display(),
            role = TARGET_ROLE
        ),
        source: flags.source,
        line,
        command,
        check_tmux: false,
        done: msg!(
            "restart.restarted_other",
            "対象のペイン {target} の {agent} を終了させて、上の行で再起動した。再起動した側は harness restart --status で確認できる。",
            target = target.pane,
            agent = target.agent
        ),
        copy: Some(copy),
        // A restart that starts a new conversation clears the directories of the sessions that ended; one that continues the conversation does not (its directories are in use).
        clean: (mode != Mode::Resume).then(|| Clean {
            clone: target.root.clone(),
            pid: target.pid,
        }),
        // A new session may stop at the folder trust screen of Claude or the folder or hook trust screen of Codex, so the pane is watched after the restart. A resumed one has been through them already, and the clone was trusted then.
        watch: (mode != Mode::Resume).then(|| (target.agent, target.pane.clone())),
    })
}

/// The plan to restart the pane (`target`) of a Worker. Each stage
/// stops with its own message, even with `--check`, in this order: `find_target` (the pane, the one agent, its role and `TMUX_PANE`, its location),
/// `target_conversation`, `target_flags`, and `other_plan`.
fn plan_other(options: &Options, target: &str, caller: &Caller, root: &Path) -> Result<Plan, String> {
    let found = find_target(target, options.role_given(), caller, root)?;
    let session = target_conversation(options.mode, &found)?;
    let flags = target_flags(options.mode, options.from_config, &found, root)?;
    let copy = Copy {
        org: root.to_path_buf(),
        clone: found.root.clone(),
        files: crate::workers::files::read_files()?,
    };
    other_plan(options.mode, &found, &session, flags, caller, copy)
}

/// An Organizer restarts the pane (`target`) of a Worker in the same tmux session. `options` are what the arguments asked for.
/// It makes the plan (`plan_other`) and then shows it and hands it to tmux (`carry_out`); a stage that stops is printed by `refuse`.
pub(in crate::restart) fn restart_other(options: &Options, target: &str, caller: &Caller, root: &Path) -> i32 {
    match plan_other(options, target, caller, root) {
        Ok(plan) => carry_out(&plan, options.checking),
        Err(problem) => refuse(&problem),
    }
}
