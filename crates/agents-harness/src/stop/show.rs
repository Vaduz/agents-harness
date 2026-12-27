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
        msg!("stop.forced", "--force なので、次を越えて終わらせる:")
    } else {
        msg!(
            "stop.held",
            "止める理由がある。解消してから打つか、--force を付けて越える。何もしていない:"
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
                    "エージェントなし（セッションを閉じるときに終わる）"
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
            "終わらせ方: 各エージェントに Escape と Ctrl-C を送り、{cutoff} 秒まで待つ。残ったものは kill せず、セッションを残す。全部が終わったらセッションを閉じる",
            cutoff = CUTOFF
        )
    );
    if let Some(pane) = own {
        println!(
            "{}",
            msg!(
                "stop.plan_own",
                "このペイン（{pane}）は、ほかを終わらせた後に tmux サーバへ渡して終わらせ、最後にセッションを閉じる",
                pane = pane
            )
        );
    }
}
