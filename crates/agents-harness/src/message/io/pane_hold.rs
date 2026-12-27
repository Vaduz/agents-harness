//! When nothing may be typed into a pane: the steps both `harness workers set` and `harness restart --closed` (`/clear`) take before they type, once (→ docs/decisions/restart.md#呼び手の確認と計画の組み立ては-1-か所に置く).
//! The steps: take the target's lock (the same lock `harness message` types under, so a notice and the typed line never meet), read the screen and the task's phase and hand them to the caller's own check, then
//! read the facts a notice needs (`notify::judge`). What counts as a hold in the caller's own check (the task's state, pending messages, the input box) and its sentences stay with the caller.

use std::path::Path;

use crate::message::core::notify::{hold_text, judge};
use crate::message::core::target::Peer;
use crate::message::core::tune::RECENT_KEY_SECONDS;
use crate::message::io::lock::Lock;
use crate::message::io::pane::{facts, tmux};
use crate::message::io::store::Store;
use crate::tasks::core::state::Phase;
use crate::watch::core::sessions::auto_restart::draft::with_width;

/// The lock of the target `ident`, taken before anything is read. The store may not exist yet (nothing was ever sent on this machine), and the lock needs its directories. The caller holds the lock until the
/// typing is done or refused.
pub fn lock_for_typing(store: &Store, ident: &str) -> Result<Lock, String> {
    store.prepare()?;
    store.lock_target(ident)
}

/// The caller's own check, run on what the pane shows: reads the screen of `pane` (`tmux capture-pane -e -p`), then the phase of the task in `root`, then calls `check` with the phase and the screen.
/// Whatever else `check` needs is read inside it, after these two.
pub fn gate<H>(
    pane: &str,
    root: &Path,
    check: impl FnOnce(Option<Phase>, Option<&str>) -> Result<(), H>,
) -> Result<(), H> {
    // A screen that was not read, refused or unanswered, holds: the check takes it as an input box it cannot read.
    let screen = tmux(&["capture-pane", "-e", "-p", "-t", pane]).ok().flatten();
    check(crate::tasks::io::clone_task::phase_of(root), screen.as_deref())
}

/// `text`, with the width of `pane` after it when `unreadable` (the hold is that the input box cannot be read). The width is read only then.
pub fn with_pane_width(text: String, unreadable: bool, pane: &str) -> String {
    with_width(text, unreadable, || {
        tmux(&["display-message", "-p", "-t", pane, "#{pane_width}"])
            .ok()
            .flatten()
            .and_then(|out| out.trim().parse().ok())
    })
}

/// Why a notice may not be typed into `pane` now (the facts of `notify::judge`), None when it may be. `unknown` is the sentence for a pane whose state cannot be read.
pub fn notice_hold(pane: &str, peer: &Peer, unknown: impl FnOnce() -> String) -> Option<String> {
    match facts(pane, peer.pid, &peer.status) {
        Err(unanswered) => Some(unanswered.into()),
        Ok(None) => Some(unknown()),
        Ok(Some(now)) => judge(&now, RECENT_KEY_SECONDS).err().map(|hold| hold_text(&hold)),
    }
}
