//! `workers add`: prepares the next Worker's clone, opens its pane, and starts the agent in it (→ docs/decisions/restart.md#worker-の数は設定の最小と最大の範囲で-harness-workers-が足し引きする).
//!
//! The launch line is built from `[launch]` of the Organizer's committed config (`worker_flags`, or `codex_worker_flags` for `--agent codex`), the same as `restart --new`, so the layout file is not
//! read for it and an allowed `workers add` cannot run a command that a config names. It stops, even with `--check`, when the limits cannot be read, when the maximum is reached,
//! or when the flags cannot be built (the config differs from HEAD, or a value cannot be split).

use std::path::PathBuf;

use crate::clone_prepare::{origin_url, prepare};
use crate::launch::{CLAUDE, CODEX, role_rel};
use crate::launch_line::launch_line;
use crate::msg;
use crate::role::WORKER;

use super::files::read_files;
use super::limits::{Placement, check_add, check_number, next_number, place, read_limits};
use super::pane_steps::{checked, finish, open_in, plan_tail, require_pin, require_role, worker_flags};
use super::{Ctx, refuse};
use crate::worker_panes::{find_workers, window_names};

/// The agents a Worker pane can run.
pub const AGENTS: [&str; 2] = [CLAUDE, CODEX];

/// `workers add`. `agent` is the agent to start, and `checking` is `--check`.
pub fn add(ctx: &Ctx, agent: &str, checking: bool) -> i32 {
    match plan(ctx, agent) {
        Ok(plan) => carry_out(ctx, &plan, checking),
        Err(problem) => refuse(&problem),
    }
}

/// What `workers add` will do.
struct Plan {
    /// The agent to start.
    agent: String,
    number: u32,
    clone: PathBuf,
    exists: bool,
    placement: Placement,
    source: String,
    line: String,
    role_file: String,
    /// The names of `[launch] worker_copy_files`.
    copy: Vec<String>,
}

/// The plan, or the reason to stop. The stages run in this order: the limits, the Workers now, the flags, the role prompt, the pin of an existing clone.
fn plan(ctx: &Ctx, agent: &str) -> Result<Plan, String> {
    let limits = read_limits()?;
    let copy = read_files()?;
    let workers = find_workers(&ctx.tmux, &ctx.session, &ctx.parent, &ctx.name)?;
    check_add(workers.len(), limits)?;
    let used: Vec<u32> = workers.iter().map(|worker| worker.number).collect();
    let number = next_number(&used);
    check_number(number, limits.max, &used)?;
    let flags = worker_flags(ctx, agent, number)?;
    let role_file = role_rel(WORKER, &ctx.root);
    let line = launch_line(WORKER, &flags.list, "", &role_file, agent);
    let clone = crate::worker_clone::clone_path(&ctx.parent, &ctx.name, number);
    if clone.is_dir() {
        require_role(&clone, &role_file)?;
        require_pin(&clone)?;
    }
    let placement = place(&workers, &window_names(&ctx.tmux, &ctx.session)?);
    Ok(Plan {
        agent: agent.to_string(),
        number,
        exists: clone.is_dir(),
        clone,
        placement,
        source: flags.source,
        line,
        role_file,
        copy,
    })
}

/// Shows the plan, and unless `checking`, prepares the clone, opens the pane, and says so.
fn carry_out(ctx: &Ctx, plan: &Plan, checking: bool) -> i32 {
    let state = if plan.exists {
        msg!("workers.clone_exists", "すでにある。変更しない")
    } else {
        msg!("workers.clone_prepare", "無いので origin から用意する")
    };
    println!(
        "{}",
        msg!(
            "workers.plan_add",
            "追加する Worker: 番号 {number}（clone {clone}。{state}）",
            number = plan.number,
            clone = plan.clone.display(),
            state = state
        )
    );
    println!(
        "{}",
        msg!(
            "workers.plan_assign",
            "担当の割り当て: この番号は harness tasks assign --worker {number} で指定できる",
            number = plan.number
        )
    );
    for line in plan_tail(&plan.placement, &plan.source, &plan.line) {
        println!("{line}");
    }
    if checking {
        return checked(ctx, &plan.clone, &plan.copy, plan.number);
    }
    finish(ctx, &plan.agent, run(ctx, plan), |pane| {
        msg!(
            "workers.added",
            "Worker {number} を追加した（ペイン {pane}）。起動した Worker は、harness sessions --json に役割 worker で表示される。",
            number = plan.number,
            pane = pane
        )
    })
}

/// Prepares the clone, checks it holds the role prompt, and opens the pane. Returns the pane id.
fn run(ctx: &Ctx, plan: &Plan) -> Result<String, String> {
    prepare(&plan.clone, &origin_url(&ctx.root), &ctx.root)?;
    require_role(&plan.clone, &plan.role_file)?;
    open_in(ctx, &plan.clone, plan.number, &plan.copy, &plan.placement, &plan.line)
}
