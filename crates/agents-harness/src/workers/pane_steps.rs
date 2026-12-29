//! The steps `workers add` and `workers open` share: the flags, the checks of a clone that is there, the lines of the plan, the end of `--check`, and what is done from the copied files to the open pane
//! (→ docs/decisions/restart.md#全部のセッションが終わった後に担当の途中の-worker-を前の会話のまま開き直す). Each of the two decides the order of its refusals by itself.

use std::path::Path;

use crate::launch_flags::{Basis, Build, FlagSet, flags_for};
use crate::msg;
use crate::phases::cli::execute::Flow;
use crate::phases::cli::real::run_phase;
use crate::role::WORKER;

use super::limits::Placement;
use super::phase::{Moment, phase_context};
use super::spawn::open_pane;
use super::{Ctx, files, refuse, trust};

/// The flags of the Worker of this number, from the committed config only.
pub(super) fn worker_flags(ctx: &Ctx, agent: &str, number: u32) -> Result<FlagSet, String> {
    flags_for(
        &[],
        &Build {
            agent,
            role: WORKER,
            org_root: &ctx.root,
            root: &ctx.root,
            basis: Basis::ConfigOnly,
            worker: Some(number),
        },
    )
}

/// The reason to stop when the clone lacks the role prompt (with how to fix it).
pub(super) fn require_role(clone: &Path, role_file: &str) -> Result<(), String> {
    if clone.join(role_file).is_file() {
        return Ok(());
    }
    Err(msg!(
        "workers.without_role",
        "clone {clone} に役割プロンプト（{role}）が無いので、ペインを開かない。その clone のセッションか人が、その clone で git pull --ff-only を実行する（このコマンドは他の clone のワーキングツリーを変更しない）",
        clone = clone.display(),
        role = role_file
    ))
}

/// The reason to stop when the pin of the clone is older than the handover.
pub(super) fn require_pin(clone: &Path) -> Result<(), String> {
    match crate::pin::launch_gate::below_handover(clone) {
        Some(pin) => Err(crate::pin::launch_gate::refusal(clone, &pin)),
        None => Ok(()),
    }
}

/// A sentence for a placement.
fn placement_text(placement: &Placement) -> String {
    match placement {
        Placement::Split { window, after } => msg!(
            "workers.place_split",
            "ウィンドウ {window} の {after} の後ろに分割する",
            window = window,
            after = after
        ),
        Placement::NewWindow { name } => msg!("workers.place_window", "新しいウィンドウ {name} を開く", name = name),
    }
}

/// The last lines of both plans: the placement, where the flags come from, and the launch line.
pub(super) fn plan_tail(placement: &Placement, source: &str, line: &str) -> [String; 3] {
    [
        msg!(
            "workers.plan_place",
            "ペインの位置: {place}",
            place = placement_text(placement)
        ),
        msg!("workers.plan_flags", "フラグ: {source}", source = source),
        msg!("workers.plan_line", "起動の行: {line}", line = line),
    ]
}

/// The end of `--check`: what the copy and the phase would do, and that nothing was done. The exit code.
pub(super) fn checked(ctx: &Ctx, clone: &Path, copy: &[String], number: u32) -> i32 {
    files::carry(&ctx.root, clone, copy, false);
    run_phase(&phase_context(Moment::Add, ctx, clone, number), true);
    println!("\n{}", msg!("workers.checked", "--check なので何もしていない。"));
    0
}

/// Copies the files into the clone, runs the phase, and opens the pane. Returns the pane id.
pub(super) fn open_in(
    ctx: &Ctx,
    clone: &Path,
    number: u32,
    copy: &[String],
    placement: &Placement,
    line: &str,
) -> Result<String, String> {
    files::carry(&ctx.root, clone, copy, true);
    if run_phase(&phase_context(Moment::Add, ctx, clone, number), false) == Flow::Stop {
        return Err(msg!(
            "workers.phase_stopped",
            "worker_add の required の行が失敗したので、ペインを開かない（clone {clone} は残る）。失敗の出力を直してから実行し直す",
            clone = clone.display()
        ));
    }
    open_pane(&ctx.tmux, &ctx.session, placement, clone, number, line)
}

/// Says that the pane is open (`said` gives the sentence for its id) and watches the trust screen, or says why it is not. The exit code.
pub(super) fn finish(ctx: &Ctx, agent: &str, opened: Result<String, String>, said: impl FnOnce(&str) -> String) -> i32 {
    match opened {
        Ok(pane) => {
            println!("\n{}", said(&pane));
            trust::watch_and_print(&ctx.tmux, agent, &pane, None);
            0
        }
        Err(problem) => refuse(&problem),
    }
}
