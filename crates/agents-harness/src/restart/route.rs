//! Where the restart goes: this pane itself, or another pane that an Organizer pointed at with `--pane` or `--worker`
//! (→ docs/decisions/restart.md#停止した-worker-のペインは-organizer-が-restart-で再起動する). `--closed` toward this pane is refused, and only an Organizer may restart another pane.

use std::path::Path;

use crate::msg;

use super::args::{Mode, Options};
use super::other::Caller;
use super::other::closed::restart_closed;
use super::other::plan::restart_other;
use super::other::target::resolve_target;
use super::role::check_caller_role;
use crate::own_agent::{Running, env, session_env};
use crate::process::tmux::{here, tmux_session};
use crate::tmux_server::current_role;

/// Where the restart goes: this pane itself, or another pane (`found`, with this pane's `own_ref`) that an Organizer pointed at.
pub(super) enum Route {
    Own,
    Other { found: String, own_ref: String },
}

/// Decides whether the pointed-at target is another pane or this one. `--closed` toward this pane is refused: it is run by an Organizer toward
/// a Worker's pane, and is not made a form that reads the config and restarts itself.
pub(super) fn route(options: &Options, running: &Running, root: &Path) -> Result<Route, String> {
    let Some(target) = &options.target else {
        return Ok(Route::Own);
    };
    let pane = &running.pane;
    let Some(own_ref) = here().pane_ref(pane)? else {
        return Err(msg!(
            "restart.own_pane_unknown",
            "このペイン（{pane}）の情報を tmux から取得できない",
            pane = pane
        ));
    };
    // The id of the session, as `harness workers` names it; the name of the session if tmux does not say the id.
    let session = here()
        .query(pane, "#{session_id}")?
        .unwrap_or_else(|| tmux_session(&own_ref).to_string());
    let found = resolve_target(target, &session, root)?;
    if found != *pane {
        check_caller_role(&current_role())?;
        return Ok(Route::Other { found, own_ref });
    }
    if options.mode == Mode::Closed {
        return Err(msg!(
            "restart.closed_self",
            "--closed は自分のペイン（{pane}）には使えない。Issue を担当していた Worker のペインを --worker か --pane で指定する",
            pane = pane
        ));
    }
    Ok(Route::Own)
}

/// Restarts another pane (`found`) that an Organizer pointed at: `--closed` reads the config and decides, the others restart it.
pub(super) fn restart_elsewhere(options: &Options, running: &Running, found: &str, own_ref: &str, root: &Path) -> i32 {
    let own_session = env(session_env(running.agent));
    let caller = Caller {
        pane: &running.pane,
        pane_ref: own_ref,
        session: &own_session,
    };
    if options.mode == Mode::Closed {
        return restart_closed(options, found, &caller, root);
    }
    restart_other(options, found, &caller, root)
}
