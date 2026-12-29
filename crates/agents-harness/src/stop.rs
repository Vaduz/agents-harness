//! `harness stop`: ends the agents of the repository's tmux session gently and closes the session, the pair of `harness start`
//! (→ docs/decisions/restart.md#harness-stop-はエージェントを穏やかに終わらせてから-tmux-のセッションを閉じる, src/agents_harness/docs/sessions.md#セッションの停止).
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
        "リポジトリの tmux セッションのエージェントを終了させてから、セッションを閉じる。`harness start` の逆の操作。

    harness stop [-L <名前> | -S <パス>] [--force] [--check]

対象:
- 実行した clone のために `harness start` が作るセッション（配置の session_name）。Organizer・Worker・watch・web のウィンドウをすべて閉じる。
- 実行できるのは、Organizer のペインか、セッションの外のターミナル。

止める条件（`--check` でも判定する）:
- エージェントが busy か waiting。状態を読めない Claude のエージェントも含む。stop を実行したペインの状態は見ない。
- clone に commit していない変更か、どの remote にも無い commit がある。git の状態を読めない clone も含む。

終了の手順:
- 各エージェントに Escape と Ctrl-C を送り、{cutoff} 秒まで待つ。
- 終了しないエージェントがあれば、何も kill せず、セッションを残す。
- 全部が終了したら、セッションを閉じる。
- Organizer のペインから実行したときは、そのペインの終了を tmux サーバに任せ、サーバがその後でセッションを閉じる。

clone は消さない。共有の Codex の daemon には触れない。会話は、次の `harness start` の後に `claude --resume` か `codex resume` で続けられる。

オプション:
    -L <名前>, -S <パス>   tmux のサーバを選ぶ。書かなければ TMUX が指すサーバか既定のサーバ
    --force                止める条件があっても終了させる。変更と commit は clone に残る
    --check                予定を表示するだけで何もしない
    -h, --help             この説明を表示する

終了コード:
    0  セッションを閉じた（Organizer のペインからは、閉じる操作を tmux サーバに渡した）。--check では止める理由が無い
    1  セッションが無い、止める理由がある、終了しないエージェントがある、tmux が失敗した
    2  引数の誤り

詳しくは {ref:src/agents_harness/docs/sessions.md#セッションの停止} を参照。",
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
            "このペインの役割は {shown} なので stop できない。{by_role} のペインか、セッションの外のターミナルで実行する",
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
            "tmux のセッション {session} が無い（{server}）ので、何もしていない。別の tmux サーバで開始したセッションは -L か -S で選ぶ",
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
                "{cutoff} 秒待っても終了しないエージェントがある。何も kill せず、セッションを残した:",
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
                "画面を tmux attach で確認してから、harness stop をもう一度実行する。終了したエージェントは対象にならない"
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
                "ほかのエージェントは終了した。このペインの {agent} の終了は tmux サーバに渡した: {first} 秒後から終了させ、{close} 秒後にセッション {session} を閉じる。clone は残る。会話は harness start の後に claude --resume か codex resume で続ける",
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
            "エージェントは終了した。セッション {session} を閉じる。clone は残る。会話は harness start の後に claude --resume か codex resume で続ける",
            session = session
        )
    );
    tmux.out(&["kill-session", "-t", &exact])
        .map_err(|err| refuse(&err.to_string()))?;
    Ok(0)
}

#[cfg(test)]
mod tests;
