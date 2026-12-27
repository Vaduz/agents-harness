//! `harness stop`: ends the agents of the repository's tmux session gently and closes the session, the pair of `harness start`
//! (→ docs/decisions/restart.md#harness-stop-はエージェントを穏やかに終わらせてから-tmux-のセッションを閉じる, src/agents_harness/docs/multi-agent.md#起動の形).
//!
//! The session is the one `harness start` builds for the clone the command is typed in (the `session_name` of the layout), on the server `TMUX` names or the one `-L` / `-S` select (the same arguments as `start`). It is typed from
//! a terminal or from the Organizer's pane. What stops it, even with `--check`: an agent that is `busy` or `waiting`, and a clone that has changes that are not committed or commits that are on no remote (`members`, the judgement of
//! `workers remove`); `--force` goes past them. The agents are ended with keys (`end`); what is still there after the cut-off is left, and nothing is killed. Typed in the Organizer's pane, the others are ended first and
//! this pane is handed to the tmux server (`own`). Clones are never removed, and the shared Codex daemon is never touched.

mod args;
mod end;
mod members;
mod own;
mod show;

use std::path::Path;
use std::time::Duration;

use crate::agent_process::{pane_agents, process_table};
use crate::config;
use crate::msg;
use crate::own_agent::{NoRunning, current_pane, find_running, require_in_pane};
use crate::pane_caller::{require_organizer, shown};
use crate::process::tmux::Tmux;
use crate::role::ORGANIZER;
use crate::tmux_server::{current_role, parse_tmux_env, require_same_server, require_tmux};
use crate::worker_clone::{clones_parent, repo_name};
use crate::worker_panes::{socket_args, tmux};

use args::{Request, read_request};
use end::{CUTOFF, Io, Target};
use show::{server_words, show_plan, show_reasons};

pub fn description() -> String {
    msg!(
        "stop.help",
        "リポジトリの tmux セッションのエージェントを穏やかに終わらせてから、セッションを閉じる。`harness start` の対。

    harness stop [-L <名前> | -S <パス>]   セッション全体（Organizer・Worker・watch・web の window）を終わらせて閉じる
    harness stop --force                   busy・waiting のエージェントと、commit していない変更や remote に無い commit がある clone を越えて終わらせる
    harness stop --check                   何をするかを出して何もしない
    harness stop --help                    この説明を出して何もしない

打った clone のために `harness start` が組むセッション（配置の session_name）を、端末か Organizer のペインから終わらせる。`-L` と `-S` は `start` と同じで、tmux のサーバを選ぶ（無ければ `TMUX` が指すサーバか既定のサーバ）。
エージェントが busy か waiting のとき、clone に commit していない変更かどの remote にも無い commit があるときは、ペインと理由を出して何もしない（`harness workers remove` と同じ判定。`--check` でも）。`--force` は越え、変更は clone に残る。
終わらせ方は、各エージェントに Escape と Ctrl-C を送り（Claude も Codex も同じ。会話の記録は回ごとに書かれていて、次の `harness start` の後に `claude --resume` か `codex resume` で続けられる）、{cutoff} 秒まで待つ。
その後も終わらないエージェントが居れば、何も kill せず、セッションを残して理由を出し、終了コード 1 で終わる。全部が終わったらセッションを閉じる（watch と web の window も閉じる）。Organizer のペインから打ったときは、
ほかを終わらせた後、このペインを tmux サーバへ渡して終わらせ、最後にセッションを閉じる（`harness restart` と同じ渡し方）。セッションが無いときは、何もせずに理由を出して 1 で終わる。clone は消さず、共有の Codex の daemon には触れない
（→ {ref:src/agents_harness/docs/multi-agent.md#起動の形}）。",
        cutoff = CUTOFF
    )
}

fn refuse(message: &str) -> i32 {
    eprintln!("stop: {message}");
    1
}

/// The pane that ran the command when it is in a tmux pane on the server `tmux` reaches (None outside tmux, and when the pane is on another server: a pane id is only unique per server, so with `-L` / `-S` the pane counts only if
/// the server pid in `TMUX` is the one reached). The reason to stop if the agent above it is not an Organizer: a Worker does not close the session.
fn own_pane(tmux: &Tmux, socket: &[String]) -> Result<Option<(String, Option<&'static str>)>, String> {
    let Ok(pane) = current_pane() else {
        return Ok(None);
    };
    if socket.is_empty() {
        require_same_server()?;
    } else {
        let tmux_env = std::env::var("TMUX").unwrap_or_default();
        let started = parse_tmux_env(&tmux_env).map(|(_, pid)| pid.to_string());
        if started.is_none() || started != tmux.server_pid()? {
            return Ok(None);
        }
    }
    let running = match find_running(pane.clone()) {
        Ok(running) => running,
        // A pane with no agent above the command is a person's shell. A tmux that did not answer is not that.
        Err(NoRunning::Agent(_)) => return Ok(Some((pane, None))),
        Err(why) => return Err(why.into()),
    };
    require_in_pane(&running)?;
    let role = current_role();
    require_organizer(&role, || {
        msg!(
            "stop.only_by_role",
            "stop を打てるのは {by_role} のペインか、セッションの外の端末だけ（このペインの役割は {shown}）",
            by_role = ORGANIZER,
            shown = shown(&role)
        )
    })?;
    Ok(Some((pane, Some(running.agent))))
}

/// Ends `targets` with keys sent through `tmux`, and gives the ones still there after the cut-off.
fn end_with_keys(tmux: &Tmux, targets: &[Target]) -> Vec<Target> {
    let send = |pane: &str, key: &str| {
        tmux.out(&["send-keys", "-t", pane, key])
            .map(|_| ())
            .map_err(|err| err.to_string())
    };
    let alive = |target: &Target| {
        let table = process_table();
        !pane_agents(target.shell, &table).is_empty()
    };
    let wait = |duration: Duration| std::thread::sleep(duration);
    end::end_all(
        &Io {
            send: &send,
            alive: &alive,
            wait: &wait,
        },
        targets,
        CUTOFF,
    )
}

/// Hands the ending of this pane to the tmux server (`own::sequence`). Err is the reason the server refused.
fn hand_over_own(tmux: &Tmux, pane: &str, agent: &str, session: &str) -> Result<(), String> {
    for queued in own::sequence(pane, agent, session) {
        tmux.send(&own::hand_over(pane, &queued))
            .map_err(|err| err.to_string())?;
    }
    Ok(())
}

/// The entry of `harness stop`.
pub fn main(args: &[String]) -> i32 {
    let (check, force, socket) = match read_request(args) {
        Ok(Request::Help) => {
            println!("{}", description());
            return 0;
        }
        Ok(Request::Run { check, force, socket }) => (check, force, socket),
        Err(message) => {
            eprintln!("{message}");
            return 2;
        }
    };
    let root = config::repo_root::root();
    match run(root, check, force, &socket) {
        Ok(code) | Err(code) => code,
    }
}

/// The steps in the order they can stop: the session (`start::session_of`, tmux, the session exists), the caller (`own_pane`), the panes and the reasons, the plan, and the ending.
fn run(root: &Path, check: bool, force: bool, socket: &[String]) -> Result<i32, i32> {
    let session = crate::start::session_of(root).map_err(|problem| refuse(&problem))?;
    require_tmux().map_err(|problem| refuse(&problem))?;
    let tmux = tmux(socket_args(socket));
    let own = own_pane(&tmux, socket).map_err(|problem| refuse(&problem))?;
    if !tmux
        .has_session(&session)
        .map_err(|unanswered| refuse(&String::from(unanswered)))?
    {
        return Err(refuse(&msg!(
            "stop.no_session",
            "tmux のセッション {session} が無い（{server}）。何もしていない",
            session = session,
            server = server_words(socket)
        )));
    }
    let exact = format!("={session}");
    let own_in = own.as_ref().map(|(pane, _)| pane.as_str());
    let members = members::read(&tmux, &exact, root, clones_parent(root), &repo_name(root), own_in)
        .map_err(|problem| refuse(&problem))?;
    // The caller's pane is in the session or it is not: a pane outside it is not ended by the hand-over.
    let own_member = members.iter().find(|member| member.own);
    let deferred = own_member.and_then(|member| {
        own.as_ref()
            .and_then(|(_, agent)| agent.map(|agent| (member.pane.clone(), agent)))
    });
    if !show_reasons(&members::reasons_now(&members, root), force) {
        return Err(1);
    }
    show_plan(&session, &members, deferred.as_ref().map(|(pane, _)| pane.as_str()));
    if check {
        println!("\n{}", msg!("stop.checked", "--check なので何もしていない。"));
        return Ok(0);
    }
    let targets: Vec<Target> = members
        .iter()
        .filter(|member| deferred.as_ref().is_none_or(|(pane, _)| *pane != member.pane))
        .filter_map(|member| {
            member.agent.map(|(_, agent)| Target {
                pane: member.pane.clone(),
                agent,
                shell: member.shell,
            })
        })
        .collect();
    let left = end_with_keys(&tmux, &targets);
    if !left.is_empty() {
        eprintln!(
            "{}",
            msg!(
                "stop.left",
                "{cutoff} 秒の後も終わらないエージェントが居る。セッションは閉じずに残している（何も kill していない）:",
                cutoff = CUTOFF
            )
        );
        for target in &left {
            eprintln!(
                "  {}",
                msg!(
                    "stop.left_pane",
                    "ペイン {pane}（{agent}）",
                    pane = target.pane,
                    agent = target.agent
                )
            );
        }
        eprintln!(
            "{}",
            msg!(
                "stop.left_next",
                "もう一度 harness stop を打つと、終わったものを除いて続ける。画面は tmux attach で確かめる"
            )
        );
        return Err(1);
    }
    if let Some((pane, agent)) = deferred {
        hand_over_own(&tmux, &pane, agent, &session).map_err(|problem| refuse(&problem))?;
        println!(
            "\n{}",
            msg!(
                "stop.own_handed",
                "ほかのエージェントは終わった。このペインの {agent} は、tmux サーバへ渡した: {first} 秒後から終わらせ、{close} 秒後にセッション {session} を閉じる。clone は残っている。続きは harness start の後に claude --resume か codex resume",
                agent = agent,
                first = own::FIRST,
                close = own::CLOSE,
                session = session
            )
        );
        return Ok(0);
    }
    println!(
        "\n{}",
        msg!(
            "stop.closed",
            "エージェントは終わった。セッション {session} を閉じる。clone は残っている。続きは harness start の後に claude --resume か codex resume",
            session = session
        )
    );
    tmux.out(&["kill-session", "-t", &exact])
        .map_err(|err| refuse(&err.to_string()))?;
    Ok(0)
}

#[cfg(test)]
mod tests;
