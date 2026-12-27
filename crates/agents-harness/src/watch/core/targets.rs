//! What can be selected among the rows on screen: the targets per kind, their order, and cursor movement. Pure.
//!
//! The operable rows on the screen are flattened into one sequence. Tab moves forward through it and Shift-Tab back. The order is the order things appear on
//! screen (ssh, servers, sessions, services, CLIs, log panes) so the eye and the hand move the same way. A key (`server:admin`) is built from identity, not
//! from position: sessions are re-read every second and move within their lists, so remembering a position would quietly move the selection to another row.
//! What can be typed at a target is `verbs`; which verbs a target actually has is decided here, because that depends on its state.

use super::ssh_agent::ssh_agent_needs_key;
use super::target_key::TargetKey;
use super::types::{
    clone::{ServerState, WatchServerRow},
    machine::{ServiceCard, SshAgentCard, SshState, ToolVersionRow},
    panel::WatchPanel,
    session::AgentSessionRow,
};
use super::view::pane_names_of;
use crate::msg;

/// The kind of thing a target stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetKind {
    Ssh,
    Server,
    Session,
    Service,
    Tool,
    Pane,
}

/// One selectable thing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WatchTarget {
    /// Of the form `server:admin`. Built from identity, not row position, so it keeps pointing at the same thing across a re-read.
    pub key: String,
    pub kind: TargetKind,
    /// The identifier within that kind (server name, pid, service name, CLI name, pane name).
    pub id: String,
    /// The verbs that can be typed. Only the ones that actually apply; an empty list means the row can be selected but nothing can be done to it.
    pub verbs: Vec<&'static str>,
    /// Why nothing can be done. The command line shows this when there are no verbs.
    pub note: Option<String>,
    /// Where a signal would go (session).
    pub pid: Option<u32>,
    /// What `open` would open (service).
    pub url: Option<String>,
    /// The tmux pane to restart into (session).
    pub pane: Option<String>,
    /// The line typed into that pane to restart it (session).
    pub resume: Option<String>,
}

impl WatchTarget {
    fn new(key: String, kind: TargetKind, id: String, verbs: Vec<&'static str>) -> WatchTarget {
        WatchTarget {
            key,
            kind,
            id,
            verbs,
            note: None,
            pid: None,
            url: None,
            pane: None,
            resume: None,
        }
    }
}

/// A server offers only what its current state allows. A stopped server does not offer `stop`: it would do nothing, and whoever typed it would go looking
/// for their own mistake. `busy` means something else holds the port; stopping and then starting has to be possible, so all three are offered.
fn server_target(server: &WatchServerRow) -> WatchTarget {
    let verbs = match server.state {
        ServerState::Up => vec!["restart", "stop"],
        ServerState::Down => vec!["start"],
        ServerState::Busy => vec!["restart", "stop", "start"],
    };
    let mut target = WatchTarget::new(
        TargetKey::Server(&server.server).to_key(),
        TargetKind::Server,
        server.server.clone(),
        verbs,
    );
    if server.state == ServerState::Busy {
        target.note = Some(msg!("watch.targets.port_held", "別のプロセスがこのポートを握っている"));
    }
    target
}

/// A session is stopped with SIGTERM. One running in a tmux pane that can be brought back also offers `restart`: its resume command is typed back into that pane, or, for a pane the
/// launcher or `restart` started (it has `AGENT_ROLE`), the running argv is reused. The watcher's own session is never offered a stop: killing it takes the watcher with it.
fn session_target(session: &AgentSessionRow) -> WatchTarget {
    // Verbs that cannot work are not offered. No pane to restart in (outside tmux, or a pane that closes with the session) means nowhere to type; with neither a resume command nor a role there is no way to bring it back after stopping it (a pane the launcher
    // started is rebuilt from its argv, so it needs no resume line).
    let can_restart =
        !session.is_self && session.restart_pane().is_some() && (session.resume.is_some() || session.role.is_some());
    let verbs = if session.is_self {
        Vec::new()
    } else if can_restart {
        vec!["restart", "stop"]
    } else {
        vec!["stop"]
    };
    let mut target = WatchTarget::new(
        TargetKey::Session(session.pid).to_key(),
        TargetKind::Session,
        session.pid.to_string(),
        verbs,
    );
    if session.is_self {
        target.note = Some(msg!(
            "watch.targets.self_session",
            "watcher を動かしているセッション自身"
        ));
    }
    target.pid = Some(session.pid);
    target.pane.clone_from(&session.pane);
    target.resume.clone_from(&session.resume);
    target
}

fn service_target(service: &ServiceCard) -> WatchTarget {
    let mut target = WatchTarget::new(
        TargetKey::Service(&service.name).to_key(),
        TargetKind::Service,
        service.name.clone(),
        vec!["open"],
    );
    target.url = Some(service.page_url.clone());
    target
}

/// A CLI that is not installed cannot be updated: there is no `<command> update` to run.
fn tool_target(row: &ToolVersionRow) -> WatchTarget {
    let mut target = WatchTarget::new(
        TargetKey::Tool(&row.name).to_key(),
        TargetKind::Tool,
        row.name.clone(),
        if row.version.is_none() {
            Vec::new()
        } else {
            vec!["update"]
        },
    );
    if row.version.is_none() {
        target.note = Some(
            row.error
                .clone()
                .unwrap_or_else(|| msg!("watch.targets.not_installed", "入っていない")),
        );
    }
    target
}

/// The ssh-agent. `add` appears only while there is no key: with one loaded there is nothing to do, and with no agent there is nowhere to add it. This target
/// must never also carry `start`: both shortcut to `a`, and two verbs sharing an initial on one target make the keypress ambiguous.
fn ssh_target(card: &SshAgentCard) -> WatchTarget {
    let mut target = WatchTarget::new(
        TargetKey::Ssh.to_key(),
        TargetKind::Ssh,
        "agent".to_string(),
        if ssh_agent_needs_key(card) {
            vec!["add"]
        } else {
            Vec::new()
        },
    );
    target.note = match card.state {
        SshState::Loaded => Some(msg!(
            "watch.targets.keys_loaded",
            "鍵 {keys} 個を載せている",
            keys = card.keys
        )),
        SshState::Empty => None,
        _ => Some(
            card.error
                .clone()
                .unwrap_or_else(|| msg!("watch.targets.ssh_add_failed", "ssh-add を起動できなかった")),
        ),
    };
    target
}

/// A pane scrolls with the arrow keys and fills the frame with `focus` (again to go back).
fn pane_target(name: &str) -> WatchTarget {
    WatchTarget::new(
        TargetKey::Pane(name).to_key(),
        TargetKind::Pane,
        name.to_string(),
        vec!["focus"],
    )
}

/// What the cursor can currently reach. While a pane fills the frame, only the panes are reachable: otherwise the cursor could land on a server that is not on
/// screen, and `stop` could be typed at something nobody can see.
pub fn tab_targets(targets: &[WatchTarget], focus: Option<&str>) -> Vec<WatchTarget> {
    match focus {
        None => targets.to_vec(),
        Some(_) => targets
            .iter()
            .filter(|target| target.kind == TargetKind::Pane)
            .cloned()
            .collect(),
    }
}

/// Everything selectable, in the order it appears on screen.
pub fn watch_targets(panel: &WatchPanel) -> Vec<WatchTarget> {
    let mut targets = Vec::new();
    targets.extend(panel.ssh.as_ref().map(ssh_target));
    targets.extend(panel.servers.iter().map(server_target));
    targets.extend(panel.sessions.iter().flatten().map(session_target));
    targets.extend(panel.services.iter().map(service_target));
    targets.extend(panel.versions.iter().map(tool_target));
    targets.extend(pane_names_of(panel).iter().map(|name| pane_target(name)));
    targets
}

/// Resolves the selection so it survives the list changing under it. If the key is still there, that is the answer. If it has gone (a session died) the cursor
/// moves to whatever is at the same position; it does not jump back to the top, which would mean pressing Tab again every time anything finishes.
pub fn resolve_selection(targets: &[WatchTarget], selected: Option<&str>, index: usize) -> (Option<String>, usize) {
    if targets.is_empty() {
        return (None, 0);
    }
    let Some(selected) = selected else {
        return (None, index.min(targets.len() - 1));
    };
    if let Some(at) = targets.iter().position(|target| target.key == selected) {
        return (Some(targets[at].key.clone()), at);
    }
    let near = index.min(targets.len() - 1);
    (Some(targets[near].key.clone()), near)
}

/// Moves one step with Tab / Shift-Tab. The ends wrap: stopping at the end makes a held key do nothing at all.
pub fn step_selection(
    targets: &[WatchTarget],
    selected: Option<&str>,
    index: usize,
    step: i32,
) -> (Option<String>, usize) {
    if targets.is_empty() {
        return (None, 0);
    }
    // With nothing selected yet, enter from whichever end matches the direction.
    if selected.is_none() {
        let first = if step >= 0 { 0 } else { targets.len() - 1 };
        return (Some(targets[first].key.clone()), first);
    }
    let here = resolve_selection(targets, selected, index).1 as i64;
    let next = (here + i64::from(step)).rem_euclid(targets.len() as i64) as usize;
    (Some(targets[next].key.clone()), next)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch::core::types::clone::AccessPane;
    use crate::watch::core::verbs::shortcut_verb;
    use std::collections::BTreeMap;

    fn session(pid: u32, name: &str) -> AgentSessionRow {
        let mut row = crate::test_support::session_row();
        row.pid = pid;
        row.name = name.to_string();
        row.tree = "site-2".to_string();
        row.cwd = "/w".to_string();
        row.session_id = Some("id".to_string());
        row.status = crate::session_status::Status::Busy;
        row.pane = Some("%3".to_string());
        row.restartable = true;
        row.resume = Some("claude --resume 50b3c80e".to_string());
        row
    }

    fn server(name: &str, state: ServerState) -> WatchServerRow {
        let mut row = crate::test_support::server_row();
        row.server = name.to_string();
        row.state = state;
        row
    }

    fn empty_pane() -> AccessPane {
        AccessPane {
            file: None,
            rows: Vec::new(),
        }
    }

    fn panel() -> WatchPanel {
        let mut panel = WatchPanel::empty(0, 0, None);
        panel.servers = vec![server("web", ServerState::Up), server("admin", ServerState::Down)];
        panel.access = BTreeMap::from([("admin".to_string(), empty_pane()), ("web".to_string(), empty_pane())]);
        let mut mine = session(222, "mine");
        mine.is_self = true;
        mine.pane = None;
        panel.sessions = Some(vec![session(111, "other"), mine]);
        panel.services = vec![crate::test_support::service_card()];
        panel.versions = vec![
            ToolVersionRow {
                name: "claude".to_string(),
                version: Some("2.1.236".to_string()),
                error: None,
                latest: None,
                latest_error: None,
            },
            ToolVersionRow {
                name: "codex".to_string(),
                version: None,
                error: Some("not found".to_string()),
                latest: None,
                latest_error: None,
            },
        ];
        panel
    }

    fn keys(targets: &[WatchTarget]) -> Vec<&str> {
        targets.iter().map(|target| target.key.as_str()).collect()
    }

    fn find<'a>(targets: &'a [WatchTarget], key: &str) -> &'a WatchTarget {
        targets
            .iter()
            .find(|target| target.key == key)
            .unwrap_or_else(|| panic!("no target {key}"))
    }

    fn ssh(state: SshState, keys: u32, error: Option<&str>) -> SshAgentCard {
        SshAgentCard {
            state,
            keys,
            error: error.map(str::to_string),
        }
    }

    #[test]
    fn the_targets_are_ordered_the_way_the_screen_is() {
        let mut with_ssh = panel();
        with_ssh.ssh = Some(ssh(SshState::Empty, 0, None));
        assert_eq!(
            keys(&watch_targets(&with_ssh)),
            [
                "ssh:agent",
                "server:web",
                "server:admin",
                "session:111",
                "session:222",
                "service:Claude",
                "tool:claude",
                "tool:codex",
                "pane:event",
                "pane:web",
                "pane:admin"
            ]
        );
        // No ssh row until the agent has been read.
        assert!(!keys(&watch_targets(&panel())).contains(&"ssh:agent"));
    }

    #[test]
    fn there_is_one_pane_per_server_plus_the_event_log() {
        let mut one = panel();
        one.access = BTreeMap::from([("web".to_string(), empty_pane())]);
        let ids = |panel: &WatchPanel| {
            watch_targets(panel)
                .into_iter()
                .filter(|target| target.kind == TargetKind::Pane)
                .map(|target| target.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(&one), ["event", "web"]);
        let mut none = panel();
        none.access.clear();
        assert_eq!(ids(&none), ["event"]);
        // Panes follow the servers' order, and an access pane of an unknown server comes after them.
        let mut extra = panel();
        extra.access.insert("docs".to_string(), empty_pane());
        assert_eq!(ids(&extra), ["event", "web", "admin", "docs"]);
    }

    #[test]
    fn ssh_add_is_offered_only_while_the_agent_has_no_key_and_never_start() {
        let target = |card: SshAgentCard| {
            let mut panel = panel();
            panel.ssh = Some(card);
            find(&watch_targets(&panel), "ssh:agent").clone()
        };
        assert_eq!(target(ssh(SshState::Empty, 0, None)).verbs, ["add"]);
        // With a key loaded there is nothing to do; with no agent there is nowhere to add one.
        assert!(target(ssh(SshState::Loaded, 2, None)).verbs.is_empty());
        assert!(target(ssh(SshState::Loaded, 2, None)).note.unwrap().contains('2'));
        let no_agent = target(ssh(SshState::NoAgent, 0, Some("no agent")));
        assert!(no_agent.verbs.is_empty());
        assert_eq!(no_agent.note.as_deref(), Some("no agent"));
        let empty = target(ssh(SshState::Empty, 0, None));
        assert!(!empty.verbs.contains(&"start"));
        assert_eq!(shortcut_verb(Some(&empty), 'a'), Some("add"));
    }

    #[test]
    fn a_server_offers_only_what_its_state_allows() {
        let targets = watch_targets(&panel());
        assert_eq!(find(&targets, "server:web").verbs, ["restart", "stop"]);
        assert_eq!(find(&targets, "server:admin").verbs, ["start"]);
        let mut busy = panel();
        busy.servers = vec![server("web", ServerState::Busy)];
        let target = find(&watch_targets(&busy), "server:web").clone();
        assert_eq!(target.verbs, ["restart", "stop", "start"]);
        assert!(target.note.is_some());
    }

    #[test]
    fn a_session_offers_restart_only_with_a_pane_and_a_resume_line_and_never_stops_the_watchers_own() {
        let targets = watch_targets(&panel());
        assert_eq!(find(&targets, "session:111").verbs, ["restart", "stop"]);
        assert!(find(&targets, "session:222").verbs.is_empty());
        assert!(find(&targets, "session:222").note.is_some());
        let derived = |change: &dyn Fn(&mut AgentSessionRow)| {
            let mut panel = panel();
            change(&mut panel.sessions.as_mut().unwrap()[0]);
            find(&watch_targets(&panel), "session:111").verbs.clone()
        };
        // Outside tmux there is nowhere to type; with no resume line it could not come back.
        assert_eq!(derived(&|s| s.pane = None), ["stop"]);
        assert_eq!(derived(&|s| s.resume = None), ["stop"]);
        // In a pane that stopping the session would close: the pane is known, and restart is not offered.
        assert_eq!(derived(&|s| s.restartable = false), ["stop"]);
        // A pane the launcher started has no resume line yet can be rebuilt from its argv, so it offers restart with a role alone; one with a role but no pane still cannot.
        assert_eq!(
            derived(&|s| {
                s.resume = None;
                s.role = Some("worker".to_string());
            }),
            ["restart", "stop"]
        );
        assert_eq!(
            derived(&|s| {
                s.pane = None;
                s.resume = None;
                s.role = Some("worker".to_string());
            }),
            ["stop"]
        );
        let target = find(&targets, "session:111");
        assert_eq!(target.resume.as_deref(), Some("claude --resume 50b3c80e"));
        assert_eq!((target.pid, target.pane.as_deref()), (Some(111), Some("%3")));
        assert_eq!(shortcut_verb(Some(target), 'r'), Some("restart"));
    }

    #[test]
    fn a_tool_that_is_not_installed_cannot_be_updated_and_a_service_points_at_its_page() {
        let targets = watch_targets(&panel());
        assert_eq!(find(&targets, "tool:claude").verbs, ["update"]);
        assert!(find(&targets, "tool:codex").verbs.is_empty());
        assert_eq!(find(&targets, "tool:codex").note.as_deref(), Some("not found"));
        assert_eq!(
            find(&targets, "service:Claude").url.as_deref(),
            Some("https://status.claude.com")
        );
    }

    #[test]
    fn step_selection_enters_from_the_matching_end_moves_and_wraps() {
        let targets = watch_targets(&panel());
        assert_eq!(step_selection(&targets, None, 0, 1).0.as_deref(), Some("server:web"));
        assert_eq!(step_selection(&targets, None, 0, -1).0.as_deref(), Some("pane:admin"));
        assert_eq!(
            step_selection(&targets, Some("server:web"), 0, 1).0.as_deref(),
            Some("server:admin")
        );
        assert_eq!(
            step_selection(&targets, Some("server:admin"), 1, -1).0.as_deref(),
            Some("server:web")
        );
        let last = targets.len() - 1;
        assert_eq!(
            step_selection(&targets, Some("pane:admin"), last, 1).0.as_deref(),
            Some("server:web")
        );
        assert_eq!(
            step_selection(&targets, Some("server:web"), 0, -1).0.as_deref(),
            Some("pane:admin")
        );
        assert_eq!(step_selection(&[], None, 0, 1), (None, 0));
    }

    #[test]
    fn resolve_selection_survives_the_list_changing() {
        let targets = watch_targets(&panel());
        assert_eq!(
            resolve_selection(&targets, Some("session:111"), 0).0.as_deref(),
            Some("session:111")
        );
        // The selection disappears: the cursor moves to whatever is at the same position, not back to the top.
        let mut gone = panel();
        gone.sessions = Some(Vec::new());
        assert_eq!(
            resolve_selection(&watch_targets(&gone), Some("session:111"), 2)
                .0
                .as_deref(),
            Some("service:Claude")
        );
        assert_eq!(
            resolve_selection(&targets, Some("session:gone"), 999).0.as_deref(),
            Some("pane:admin")
        );
        assert_eq!(resolve_selection(&targets, None, 999), (None, targets.len() - 1));
        assert_eq!(resolve_selection(&[], Some("x"), 3), (None, 0));
    }

    #[test]
    fn while_a_pane_fills_the_frame_only_the_panes_are_reachable() {
        let all = watch_targets(&panel());
        assert_eq!(tab_targets(&all, None).len(), all.len());
        assert_eq!(
            keys(&tab_targets(&all, Some("web"))),
            ["pane:event", "pane:web", "pane:admin"]
        );
    }
}
