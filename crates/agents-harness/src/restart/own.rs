//! Restarting this pane itself, and `--status`: the plan for this pane (the role, the role prompt, the conversation to continue, the flags reused from the running agent, the launch line and the
//! record) and the check of whether this pane was restarted by `harness restart`
//! (→ docs/decisions/restart.md#restart-は-tmux-に渡して自分を再起動しフラグは動いている-argv-を使い回す).

use std::path::Path;

use crate::agent_process::process_started_boot;
use crate::msg;
use crate::own_agent::{
    Running, Terminal, check_codex, env, own_agent, require_in_pane, sandbox_hint, session_env, with_hint,
};
use crate::process::tmux::here;
use crate::tmux_server::{current_role, require_same_server, require_tmux};
use crate::watch::io::processes::proc_cmdline;

use super::args::{Mode, Options};
use super::assemble;
use super::record;
use super::role::{TARGET_ROLE, decide_role};
use super::{Plan, refuse};
use crate::launch::{CLAUDE, role_rel};
use crate::launch_flags::{Basis, Build, organizer_root};
use crate::launch_line::for_clone;

/// Seconds until the restart. The time until the result of this tool remains in the conversation record.
const DELAY: i64 = 2;

/// `--status`. Shows whether this pane's agent was restarted by harness restart. 0 if it can claim so, 1 if it cannot.
pub(super) fn status() -> i32 {
    let pane = env("TMUX_PANE");
    if pane.is_empty() || env("TMUX").is_empty() {
        return refuse(&msg!(
            "restart.status_not_in_pane",
            "tmux のペインの中ではない（TMUX_PANE が無い）。記録はペインに付くので、ペインの中から実行する"
        ));
    }
    if let Err(problem) = require_tmux().and_then(|()| require_same_server()) {
        return refuse(&problem);
    }
    let own = own_agent(&pane);
    if let Some(own) = &own {
        let running = Running {
            pane: pane.clone(),
            pid: own.pid,
            agent: own.agent,
            daemon: match &own.terminal {
                Terminal::Own => false,
                Terminal::SharedDaemon => true,
                Terminal::Unasked(unanswered) => return refuse(&String::from(unanswered.clone())),
            },
        };
        if let Err(problem) = require_in_pane(&running) {
            return refuse(&problem);
        }
    }
    let found = own.map(|own| (own.pid, own.agent));
    let read = match record::read_record(&here(), &pane) {
        Ok(read) => read,
        Err(unanswered) => return refuse(&String::from(unanswered)),
    };
    let session = env(session_env(found.map_or(CLAUDE, |(_, agent)| agent)));
    let started = found.and_then(|(pid, _)| process_started_boot(pid));
    let (ok, text) = record::verdict(read.as_ref(), started, &session, &pane);
    let hint = if found.is_none() { sandbox_hint() } else { None };
    println!("{}", with_hint(text, hint));
    i32::from(!ok)
}

/// The role prompt file of `role` relative to `root`. The reason to stop if it does not exist.
fn require_role_file(role: &str, root: &Path) -> Result<String, String> {
    let role_file = role_rel(role, root);
    if !root.join(&role_file).is_file() {
        return Err(msg!(
            "restart.no_role_file",
            "役割プロンプトが無い: {path}",
            path = root.join(&role_file).display()
        ));
    }
    Ok(role_file)
}

/// The conversation id to continue: `previous` for `resume`, empty (start a new one) otherwise. The reason to stop if `resume` has none.
/// `variable` is the name of the environment variable `previous` was read from.
fn continued_session(mode: Mode, previous: &str, variable: &str) -> Result<String, String> {
    if mode != Mode::Resume {
        return Ok(String::new());
    }
    if previous.is_empty() {
        return Err(msg!(
            "restart.no_session",
            "{variable} が無いので、続ける会話が決まらない。--new で再起動するか、ユーザが手動で起動する",
            variable = variable
        ));
    }
    Ok(previous.to_string())
}

/// The first line of the plan for this pane.
fn own_header(running: &Running, role: &str, root: &Path) -> String {
    msg!(
        "restart.plan_pane",
        "ペイン: {pane}（{agent} の pid {pid}、ディレクトリ {root}、役割 {role}）",
        pane = running.pane,
        agent = running.agent,
        pid = running.pid,
        root = root.display(),
        role = role
    )
}

/// The sentence printed once tmux has accepted the sequence for this pane.
fn own_done(agent: &str) -> String {
    msg!(
        "restart.scheduled",
        "{seconds} 秒後に、このペインの {agent} を終了させて上の行で再起動する。バックグラウンドで実行中の処理も停止する。この後の応答は会話の記録に残らないことがある。再起動後に、harness restart --status で確認できる。",
        seconds = DELAY,
        agent = agent
    )
}

/// The reason to stop when a Worker restarts its own pane with `--from-config`. The flags would be built from the config of the Worker's own clone, which the Worker can write, and the restart
/// passes without a confirmation, so it is the form the reuse of the argv was chosen to stop; an Organizer restarts the Worker's pane (`--worker <number> --from-config`), reading its own committed config. Nothing
/// stops it when `--from-config` is not given, or when the role is the Organizer's.
fn check_from_config(options: &Options, role: &str) -> Result<(), String> {
    if options.from_config && role == TARGET_ROLE {
        return Err(msg!(
            "restart.from_config_worker_self",
            "Worker は自分のペインに --from-config を使えない（自分の clone の設定に書いたフラグで、確認なしに自分を再起動できるため）。Organizer が `harness restart --worker <番号> --resume --from-config` を実行する"
        ));
    }
    Ok(())
}

/// Builds the plan to restart this pane. Each step that can stop returns the reason, so the first one that does is the one shown.
/// The flags are the argv of the running agent even with `--new` (this stops the form of restarting oneself with a flag written in the config); only `--from-config` builds them from the committed `[launch]` (`check_from_config`).
pub(super) fn own_plan(options: &Options, running: &Running, root: &Path) -> Result<Plan, String> {
    let role = decide_role(
        options.role_given(),
        &current_role(),
        &msg!(
            "restart.role_hint_self",
            "手動で起動したペインなら、--role で役割を指定するか、harness start で起動したペインから実行する"
        ),
    )?;
    check_from_config(options, &role)?;
    check_codex(running)?;
    let role_file = require_role_file(&role, root)?;
    let variable = session_env(running.agent);
    let previous = env(variable);
    let session = continued_session(options.mode, &previous, variable)?;
    let org_root = organizer_root(&role, root);
    let flags = assemble::flags(
        &proc_cmdline(running.pid as u32),
        &Build {
            agent: running.agent,
            role: &role,
            org_root: &org_root,
            root,
            basis: if options.from_config {
                Basis::Requested
            } else {
                Basis::ArgvFirst
            },
            // A Worker restarting its own pane keeps reusing its argv and never reads the settings for a profile: only the Organizer side (and the watcher) puts a profile on a Worker
            // (→ docs/decisions/restart.md#worker-のモデルと-effort-は番号が奇数か偶数かで設定のプロファイルを選ぶ).
            worker: None,
        },
    )?;
    // A new conversation in a clone whose task is being worked starts on its own, with the sentence made from the record of the task (`launch_line::for_clone` reads it).
    let line = for_clone(&role, &flags.list, &session, &role_file, running.agent, root);
    // Not known is not "starts no agent": a tmux that does not answer stops the restart here.
    let pane_start = here().pane_start_command(&running.pane)?;
    let command = assemble::Sequence {
        pane: &running.pane,
        root,
        line: &line,
        mode: options.mode.record_name(),
        previous: &previous,
        pid: running.pid,
        role: &role,
        delay: DELAY,
        requested: crate::clock::now(),
        requested_boot: crate::clock::boot_now(),
        by: None,
        pane_start: pane_start.as_deref(),
    }
    .command()?;
    Ok(Plan {
        watch: None,
        header: own_header(running, &role, root),
        source: flags.source,
        line,
        command,
        check_tmux: true,
        done: own_done(running.agent),
        // A Worker restarting its own pane does not copy: it cannot tell the Organizer's clone from its own name (a name may end in a digit),
        // and the Organizer's restart of the pane copies (→ docs/decisions/restart.md#worker-の-clone-へ-organizer-の追跡しない設定のファイルを写す).
        copy: None,
        clean: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_config_is_refused_only_for_a_worker_restarting_itself() {
        // (--from-config, the role of the pane, whether it stops)
        let rows = [
            (true, "worker", true),
            (true, "organizer", false),
            (false, "worker", false),
            (false, "organizer", false),
        ];
        for (from_config, role, stops) in rows {
            let options = Options {
                mode: Mode::Resume,
                checking: true,
                target: None,
                given: None,
                from_config,
            };
            let got = check_from_config(&options, role);
            assert_eq!(got.is_err(), stops, "--from-config {from_config}, role {role}");
            if stops {
                // The reason names the flag and who restarts a Worker's pane instead.
                let text = got.unwrap_err();
                assert!(text.contains("--from-config") && text.contains("Organizer"), "{text}");
            }
        }
    }

    #[test]
    fn continued_session_needs_one_only_for_resume() {
        // (mode, previous, the id to continue, or None if it stops)
        type Row<'a> = (Mode, &'a str, Option<&'a str>);
        let rows: &[Row] = &[
            (Mode::Resume, "abc", Some("abc")),
            (Mode::Resume, "", None),
            (Mode::New, "abc", Some("")),
            (Mode::New, "", Some("")),
        ];
        for (mode, previous, want) in rows {
            let got = continued_session(*mode, previous, "CLAUDE_CODE_SESSION_ID");
            assert_eq!(got.as_deref().ok(), *want, "{mode:?} {previous:?}");
        }
    }
}
