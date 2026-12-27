//! Asking tmux about panes: which tmux session each pane is in, and the facts about one pane that decide whether a notice may be typed into it.
//!
//! Every question goes to the server `TMUX` names (or the default one), as the rest of the harness does, so a command typed in a pane of a throwaway server in a decision table talks to that server.
//! A pane the server does not know gives `None` and not a guess.

use crate::agent_process::descends;
use crate::message::core::notify::PaneFacts;
use crate::pane_listing;
use crate::process::tmux::{COMMAND_SECONDS, Tmux, Unanswered};
use crate::session_status::Status;
use std::collections::BTreeMap;

/// The standard output of `tmux <args>`, or None when tmux is absent or refuses. Err when it did not answer, which is neither.
pub fn tmux(args: &[&str]) -> Result<Option<String>, Unanswered> {
    Tmux::new(COMMAND_SECONDS).ask(args)
}

/// Pane id → the name of the tmux session it is in, for every pane of the server.
pub fn pane_sessions() -> Result<BTreeMap<String, String>, Unanswered> {
    let Some(text) = tmux(&["list-panes", "-a", "-F", &pane_listing::format()])? else {
        return Ok(BTreeMap::new());
    };
    Ok(pane_listing::parse(&text)
        .into_iter()
        .map(|row| (row.pane, row.session))
        .collect())
}

/// Whether there is a server this process can reach. A slow one counts: Codex's sandbox refuses the socket at once, so being cut off does not tell of a sandbox.
pub fn reachable() -> bool {
    matches!(
        tmux(&["display-message", "-p", "#{pid}"]),
        Ok(Some(_)) | Err(Unanswered::Late { .. })
    )
}

/// The seconds since the last key in a client that shows `pane`, from the lines of `list-clients -F '#{client_activity} #{pane_id}'` (the youngest, when several show it). Pure.
pub fn key_age(clients: &str, pane: &str, now_secs: u64) -> Option<u64> {
    clients
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let (activity, shown) = (fields.next()?, fields.next()?);
            (shown == pane && fields.next().is_none()).then_some(activity.parse::<u64>().ok()?)
        })
        .map(|activity| now_secs.saturating_sub(activity))
        .min()
}

/// The facts about a pane at this moment. None when tmux does not know the pane. `status` is the session's state as read just now, and `pid` the target's pid.
pub fn facts(pane: &str, pid: u32, status: &Status) -> Result<Option<PaneFacts>, Unanswered> {
    let Some(line) = tmux(&[
        "display-message",
        "-p",
        "-t",
        pane,
        "#{pane_id} #{pane_in_mode} #{pane_dead} #{pane_pid}",
    ])?
    else {
        return Ok(None);
    };
    let fields: Vec<&str> = line.split_whitespace().collect();
    let [id, in_mode, dead, shell] = fields[..] else {
        return Ok(None);
    };
    if id != pane {
        return Ok(None);
    }
    let Ok(shell) = shell.parse::<i64>() else {
        return Ok(None);
    };
    // Not knowing when a key was last pressed is not "long ago": a slow answer here stops the typing.
    let clients = tmux(&["list-clients", "-F", "#{client_activity} #{pane_id}"])?.unwrap_or_default();
    Ok(Some(PaneFacts {
        status: status.clone(),
        in_mode: in_mode != "0",
        dead: dead != "0",
        agent_below: i64::from(pid) == shell || descends(i64::from(pid), shell),
        key_age_secs: key_age(&clients, pane, u64::try_from(crate::clock::now()).unwrap_or(0)),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_age_is_the_youngest_client_showing_the_pane() {
        let clients = "1000 %1\n990 %2\n995 %2\nnonsense\n 980  %3 \nabc %2\n";
        // (pane, now, age) — the pane no client shows has none.
        for (pane, now, want) in [
            ("%2", 1_000, Some(5)),
            ("%1", 1_000, Some(0)),
            ("%3", 1_000, Some(20)),
            ("%9", 1_000, None),
            // A client clock ahead of ours does not make a negative age.
            ("%1", 900, Some(0)),
        ] {
            assert_eq!(key_age(clients, pane, now), want, "{pane} {now}");
        }
        assert_eq!(key_age("", "%1", 10), None);
    }
}
