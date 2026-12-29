//! The launch: the environment passed to the layout, preparing the Worker clones, stopping if one lacks the role prompt, and handing the process over to tmuxp.
//!
//! The arguments added for each role are read from `[launch]` in the settings (organizer_flags / worker_flags), and the way they are built is in `crate::launch`.
//! The arguments added to a Codex pane (`codex update && AGENT_ROLE=<role> codex …`) use separate keys (codex_organizer_flags / codex_worker_flags) and are not mixed with the claude flags
//! (→ docs/decisions/restart.md#codex-のペインは-codex-update-を挟んで起動する). The role prompt check works whichever agent the pane is, as long as the layout names the path of the role prompt.

use std::io::Write;
use std::path::Path;
use std::process::Command;

use super::Setup;
use super::clones::{lacking_role, missing_roles, stop_without_role};
use super::layout;
use super::prepare::prepare_all;
use super::session;
use super::web;
use crate::clone_prepare::origin_url;
use crate::config::{self, defaults};
use crate::launch::{self, CLAUDE, Env, SLOTS, Slot};
use crate::launch_line::launch_line;
use crate::process::tmux::Tmux;
use crate::role;
use crate::start::tools;
use crate::tmux_server;
use crate::worker_panes::{find_workers, socket_args, tmux, window_names};
use crate::workers::files;
use crate::workers::limits::place;
use crate::workers::spawn::open_pane;
use crate::{msg, pyshlex};

/// Appends the flags that turn the advisor off to the text of the Organizer's claude flags. A value that cannot be split is left as it is.
///
/// An Organizer on Fable does not use the advisor (→ docs/decisions/restart.md#fable-の-organizer-のペインは-advisor-を使わない).
fn with_advisor_off(slot: &Slot, text: String) -> String {
    if !slot.turns_advisor_off() {
        return text;
    }
    let Ok(split) = pyshlex::split_plain(&text) else {
        return text;
    };
    let extra = launch::advisor_off_flags(&split);
    if extra.is_empty() {
        text
    } else {
        format!("{text} {}", pyshlex::join(&extra))
    }
}

/// The environment passed to the layout: the current environment, the root and the name of the clone, and the arguments of each role from `[launch]`.
///
/// `${AGENT_REPO_NAME}` in the arguments is filled in here, from the environment without the arguments themselves.
pub(super) fn launch_env(root: &Path, name: &str) -> Env {
    let base = launch::base_env(root, name);
    let flags = config::section::values("launch", &defaults::defaults("launch"));
    let mut env = base.clone();
    for slot in &SLOTS {
        env.insert(slot.env.to_string(), with_advisor_off(slot, slot.value(&flags, &base)));
    }
    env
}

/// The launch: prepares the Worker clones, stops if one lacks the role prompt, and then hands the process over to tmuxp.
///
/// The decision is after preparing. Even when origin itself lacks the role prompt, it is caught here.
/// When the layout names no Worker pane, the Workers are `[launch] min_workers` panes that the Worker manager opens after tmuxp has built the rest detached (`launch_with_workers`),
/// unless the session already exists, in which case nothing is added and tmuxp only offers to attach.
pub(super) fn launch(setup: &Setup, passthrough: &[String]) -> i32 {
    // Before anything is created: a launch that cannot reach tmux must not leave Worker clones behind.
    if tools::stop_if_missing() {
        return 1;
    }
    let origin = origin_url(setup.root);
    let clones: Vec<&std::path::PathBuf> = setup
        .workers
        .iter()
        .chain(setup.added.iter().map(|(_, clone)| clone))
        .collect();
    // Before anything is prepared, so that only the clones that existed are looked at (a clone prepared now has origin's pin, which `git pull` cannot raise) and nothing is written when this stops.
    let old_pins = super::stale_pin::old(setup);
    if !old_pins.is_empty() {
        super::stale_pin::stop_for(&old_pins);
        return 1;
    }
    let name = layout::session_name(&setup.layout, &setup.env);
    let tmux = tmux(socket_args(passthrough));
    // Before anything is prepared, copied or opened: a session that is there but was not heard of would get a second set of Workers.
    if let Err(code) = session::exists(&tmux, &name, String::from) {
        return code;
    }
    if let Err(code) = prepare_all(setup, &clones, &origin) {
        return code;
    }
    let mut without_role = missing_roles(&setup.workers, &setup.layout, &setup.role);
    let added: Vec<std::path::PathBuf> = setup.added.iter().map(|(_, clone)| clone.clone()).collect();
    without_role.extend(lacking_role(&added, &setup.role));
    if !without_role.is_empty() {
        stop_without_role(&without_role, &setup.role);
        return 1;
    }
    let without_wiring = super::wiring::lacking(setup);
    if !without_wiring.is_empty() {
        super::wiring::stop_without(&without_wiring);
        return 1;
    }
    if let Some(note) = left_behind_note() {
        eprintln!("{note}");
    }
    if let Some(note) = legacy_note(setup) {
        eprintln!("{note}");
    }
    let _ = std::io::stdout().flush();
    let _ = std::io::stderr().flush();
    // Asked again, since preparing clones can take long. Something has been done by now, so the reason does not say that nothing was.
    let exists = match session::exists(&tmux, &name, |unanswered| unanswered.to_string()) {
        Ok(exists) => exists,
        Err(code) => return code,
    };
    // `--web` is prepared before anything is built (ttyd installed, the port tried), so that a failure leaves no half-built session.
    let web = match setup.web {
        Some(_) if name.is_empty() => {
            eprintln!(
                "{}",
                msg!(
                    "start.web_no_session",
                    "配置に session_name が無いので、--web は使えない（ttyd が attach するセッションが決まらない）"
                )
            );
            return 1;
        }
        Some(port) => match web::prepare(setup.root, &tmux, &name, port, exists) {
            Ok(task) => Some((port, task)),
            Err(problem) => {
                eprintln!("{problem}");
                return 1;
            }
        },
        None => None,
    };
    // A session that does not exist yet is built detached when Workers are added after tmuxp, and also with `--web` (the window is added after tmuxp, before attaching).
    let detached = !exists && !name.is_empty() && (!setup.added.is_empty() || web.is_some());
    if !detached {
        // A layout that names the Worker panes opens them through tmuxp, so the files are copied before that. With the session already there, no pane is opened and nothing is copied.
        if setup.added.is_empty()
            && let Err(problem) = copy_files(&setup.workers, setup.root)
        {
            eprintln!("{problem}");
            return 1;
        }
        if !setup.added.is_empty() && !name.is_empty() {
            eprintln!(
                "{}",
                msg!(
                    "start.session_exists",
                    "セッション {name} がすでにあるので、Worker は追加しない（tmuxp が attach するかを聞く）",
                    name = name
                )
            );
        }
        if let Some((port, web::Task::Add(ttyd))) = &web
            && let Err(problem) = web::open(&tmux, setup.root, &name, *port, ttyd)
        {
            eprintln!("{problem}");
            return 1;
        }
        return exec_tmuxp(passthrough, &setup.env, setup.root, &setup.layout_path);
    }
    let to_copy = if setup.added.is_empty() { &setup.workers } else { &added };
    if let Err(problem) = copy_files(to_copy, setup.root) {
        eprintln!("{problem}");
        return 1;
    }
    launch_with_workers(setup, passthrough, &tmux, &name, web)
}

/// Copies the files of `[launch] worker_copy_files` from the Organizer's clone `root` into each Worker clone in `clones`
/// (→ docs/decisions/restart.md#worker-の-clone-へ-organizer-の追跡しない設定のファイルを写す). Err is the reason the list cannot be read.
pub(super) fn copy_files(clones: &[std::path::PathBuf], root: &Path) -> Result<(), String> {
    let files = files::read_files()?;
    for clone in clones {
        files::carry(root, clone, &files, true);
    }
    Ok(())
}

/// The note for a layout that names Worker panes: they are opened as written, and `min_workers` is not applied.
pub(super) fn legacy_note(setup: &Setup) -> Option<String> {
    (!setup.workers.is_empty()).then(|| {
        msg!(
            "start.legacy_workers",
            "配置が Worker のペインを {count} 個書いているので、そのとおりに起動する（[launch] の min_workers は適用しない）。配置から Worker のウィンドウを削除すると、min_workers の数で起動し、harness workers で追加と削除ができる",
            count = setup.workers.len()
        )
    })
}

/// Builds the session detached with tmuxp, opens the Workers through the Worker manager, and attaches (or only says how, when `-d` was given).
fn launch_with_workers(
    setup: &Setup,
    passthrough: &[String],
    tmux: &Tmux,
    name: &str,
    web: Option<(u16, web::Task)>,
) -> i32 {
    let detached = passthrough.iter().any(|arg| arg == "-d");
    let mut load: Vec<String> = vec!["load".to_string(), "-d".to_string()];
    load.extend(passthrough.iter().filter(|arg| *arg != "-d").cloned());
    load.push(setup.layout_path.clone());
    let status = Command::new("tmuxp")
        .args(&load)
        .env_clear()
        .envs(&setup.env)
        .current_dir(setup.root)
        .status();
    match status {
        Ok(status) if status.success() => {}
        Ok(status) => return status.code().unwrap_or(1),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            eprintln!("{}", tools::no_tmuxp());
            return 1;
        }
        Err(err) => {
            eprintln!(
                "{}",
                msg!("start.tmuxp_spawn", "tmuxp を起動できない: {err}", err = err)
            );
            return 1;
        }
    }
    if !setup.added.is_empty()
        && let Err(problem) = open_workers(setup, tmux, name)
    {
        eprintln!("start: {problem}");
        return 1;
    }
    if let Some((port, web::Task::Add(ttyd))) = &web
        && let Err(problem) = web::open(tmux, setup.root, name, *port, ttyd)
    {
        eprintln!("start: {problem}");
        return 1;
    }
    let _ = std::io::stdout().flush();
    if detached {
        println!(
            "{}",
            msg!(
                "start.detached",
                "-d なので attach しない。attach するには: tmux attach-session -t {name}",
                name = name
            )
        );
        return 0;
    }
    session::attach(tmux, name)
}

/// The launch line of the claude Worker `number` that `harness start` opens: `AGENT_WORKER_FLAGS` with the profile of that number (`[launch]` `worker_odd_*` / `worker_even_*`) applied, so that the odd-numbered
/// and the even-numbered Workers can run on different models and efforts. With no profile written it is the line the flags alone give. Err is the reason the flags or a profile value cannot be used.
pub(super) fn worker_line(setup: &Setup, number: u32) -> Result<String, String> {
    let flags = pyshlex::split_plain(setup.env.get("AGENT_WORKER_FLAGS").map_or("", String::as_str))?;
    let values = config::section::values("launch", &defaults::defaults("launch"));
    let profile = launch::profile::profile_for(&values, number)?;
    Ok(launch_line(
        role::WORKER,
        &launch::profile::apply(&flags, &profile),
        "",
        &setup.role,
        CLAUDE,
    ))
}

/// Opens the Worker panes of `setup.added` in the session `name`, with the flags of `AGENT_WORKER_FLAGS` (from the working tree's `[launch]`, not required to be committed:
/// `start` is typed by a person, and is not one of the commands that an allowed rule runs).
fn open_workers(setup: &Setup, tmux: &Tmux, name: &str) -> Result<(), String> {
    let session = tmux.out(&["display-message", "-p", "-t", &format!("={name}"), "#{session_id}"])?;
    let parent = crate::worker_clone::clones_parent(setup.root);
    let root_name = crate::worker_clone::repo_name(setup.root);
    for (number, clone) in &setup.added {
        let workers = find_workers(tmux, &session, parent, &root_name)?;
        let placement = place(&workers, &window_names(tmux, &session)?);
        let line = worker_line(setup, *number)?;
        let pane = open_pane(tmux, &session, &placement, clone, *number, &line)?;
        println!(
            "{}",
            msg!(
                "start.worker_added",
                "Worker {number} のペイン {pane} を開いた: {clone}",
                number = number,
                pane = pane,
                clone = clone.display()
            )
        );
    }
    Ok(())
}

/// The sentence for a tmux server that this launch would leave behind (the default socket is gone while a server bound to it runs), if there is one.
/// It only informs: the launch goes on (→ docs/decisions/restart.md#tmux-のサーバの食い違いは点検と-sessionstart-と-start-が知らせる).
pub(super) fn left_behind_note() -> Option<String> {
    let (path, pids) = tmux_server::left_behind();
    tmux_server::left_behind_sentence(&path, &pids)
}

/// Replaced by `tmuxp load [extra arguments] <layout>`. If it cannot be started, prints the reason and returns 1.
#[cfg(unix)]
fn exec_tmuxp(passthrough: &[String], env: &Env, root: &Path, layout_path: &str) -> i32 {
    use std::os::unix::process::CommandExt;
    let err = Command::new("tmuxp")
        .arg("load")
        .args(passthrough)
        .arg(layout_path)
        .env_clear()
        .envs(env)
        .current_dir(root)
        .exec();
    if err.kind() == std::io::ErrorKind::NotFound {
        eprintln!("{}", tools::no_tmuxp());
    } else {
        eprintln!(
            "{}",
            msg!("start.tmuxp_spawn", "tmuxp を起動できない: {err}", err = err)
        );
    }
    1
}

#[cfg(not(unix))]
fn exec_tmuxp(_passthrough: &[String], _env: &Env, _root: &Path, _layout_path: &str) -> i32 {
    eprintln!("{}", tools::no_tmuxp());
    1
}

#[cfg(test)]
mod tests {
    //! Checks that the advisor flags go only to the text of the Organizer's claude flags.
    use super::*;
    use crate::launch::{ADVISOR_OFF_SETTINGS, CLAUDE, CODEX, slot};

    #[test]
    fn the_advisor_flags_go_only_to_the_organizer_text() {
        let off = format!("--settings {}", pyshlex::join(&[ADVISOR_OFF_SETTINGS.to_string()]));
        let rows: &[(&str, &Slot, &str, String)] = &[
            (
                "failing example: the flag pair is added for a Fable Organizer",
                slot(CLAUDE, "organizer"),
                "--model fable",
                format!("--model fable {off}"),
            ),
            (
                "passing example: not added for a Worker even with the same flags",
                slot(CLAUDE, "worker"),
                "--model fable",
                "--model fable".to_string(),
            ),
            (
                "passing example: not added for a Codex Organizer",
                slot(CODEX, "organizer"),
                "--model fable",
                "--model fable".to_string(),
            ),
            (
                "passing example: not added for a non-Fable Organizer",
                slot(CLAUDE, "organizer"),
                "--model opus",
                "--model opus".to_string(),
            ),
            (
                "passing example: a value that cannot be split is passed as is",
                slot(CLAUDE, "organizer"),
                "--model fable 'unclosed",
                "--model fable 'unclosed".to_string(),
            ),
        ];
        for (label, slot, text, want) in rows {
            assert_eq!(with_advisor_off(slot, text.to_string()), *want, "{label}");
        }
    }

    #[test]
    fn the_missing_tmuxp_line_names_tmuxp() {
        // Passing example: the line names tmuxp. Failing example: it does not name another tool.
        let text = tools::no_tmuxp();
        assert!(text.contains("tmuxp"), "{text}");
        assert!(!text.contains("tmux-other"), "{text}");
    }
}
