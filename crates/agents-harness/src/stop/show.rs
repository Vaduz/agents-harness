//! The text `harness stop` prints before it acts: the server in words, the reasons that hold it back (or that `--force` goes past), and the plan.

use crate::msg;

use super::end::CUTOFF;
use super::members::{Member, Reason};

/// The server the arguments select, in words.
pub(super) fn server_words(socket: &[String]) -> String {
    if socket.is_empty() {
        msg!("stop.server_default", "TMUX が指すサーバか既定のサーバ")
    } else {
        socket.join(" ")
    }
}

/// Prints the reasons, and says whether the stop goes on: it does when `force` is set (the reasons are then the ones it goes past).
pub(super) fn show_reasons(reasons: &[Reason], force: bool) -> bool {
    if reasons.is_empty() {
        return true;
    }
    let head = if force {
        msg!("stop.forced", "--force なので、次の理由があっても終了させる:")
    } else {
        msg!(
            "stop.held",
            "次の理由で何もしていない。解消してから実行し直すか、--force を付けて実行する:"
        )
    };
    if force {
        println!("{head}");
    } else {
        eprintln!("{head}");
    }
    for reason in reasons {
        if force {
            println!("  {}", reason.text);
        } else {
            eprintln!("  {}", reason.text);
        }
    }
    force
}

/// Prints what will be done.
pub(super) fn show_plan(session: &str, members: &[Member], own: Option<&str>) {
    println!(
        "{}",
        msg!(
            "stop.plan_head",
            "閉じるセッション: {session}（ペイン {count} 個。clone は消さない）",
            session = session,
            count = members.len()
        )
    );
    for member in members {
        let what = member.agent.map_or_else(
            || {
                msg!(
                    "stop.plan_no_agent",
                    "エージェントなし（セッションを閉じるときに終了する）"
                )
            },
            |(pid, agent)| msg!("stop.plan_agent", "{agent}（pid {pid}）", agent = agent, pid = pid),
        );
        println!(
            "  {}",
            msg!(
                "stop.plan_pane",
                "ペイン {pane}・window {window}・{what}",
                pane = member.pane,
                window = member.window,
                what = what
            )
        );
    }
    println!(
        "{}",
        msg!(
            "stop.plan_how",
            "終了の手順: 各エージェントに Escape と Ctrl-C を送り、{cutoff} 秒まで待つ。終了しないものは kill せず、セッションを残す。全部が終了したらセッションを閉じる",
            cutoff = CUTOFF
        )
    );
    if let Some(pane) = own {
        println!(
            "{}",
            msg!(
                "stop.plan_own",
                "このペイン（{pane}）の終了は、ほかが終了した後に tmux サーバに任せ、最後にセッションを閉じる",
                pane = pane
            )
        );
    }
}
