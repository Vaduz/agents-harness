//! Turns changes in local state into events. Pure.
//!
//! The panel only says how things are now. Someone returning to the terminal after a few minutes wants to know what happened on the way there: an agent session
//! appeared or went away, a prompt started, a session was renamed, a server changed state, a CLI moved to a new version. None of that is recorded anywhere, so each
//! snapshot is compared with the last one and the difference becomes events. Because only the difference is reported, the first read of a section says nothing:
//! otherwise every session that already existed would scroll past as "started", burying whatever actually happened.

use super::ssh_agent::ssh_agent_summary;
use super::text_width::truncate_display;
use super::tools::is_behind;
use super::types::{
    clone::{ServerState, WatchServerRow},
    event::{Mark, Tone, WatchEvent},
    machine::{SshAgentCard, SshState, ToolVersionRow},
    session::AgentSessionRow,
};
use crate::msg;
use crate::session_status::Status;

/// An event without a time; the caller attaches one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingEvent {
    pub mark: Mark,
    pub text: String,
    pub tone: Option<Tone>,
}

impl PendingEvent {
    fn new(mark: Mark, text: String, tone: Option<Tone>) -> PendingEvent {
        PendingEvent { mark, text, tone }
    }

    /// Attaches a time. Recording it is the caller's job.
    pub fn stamp(self, at_ms: i64) -> WatchEvent {
        WatchEvent {
            at_ms,
            mark: self.mark,
            text: self.text,
            tone: self.tone,
        }
    }
}

/// The local state read every second: what the servers and the sessions were at one moment (nothing here reaches the network).
#[derive(Clone, Copy, Debug)]
pub struct LocalSnapshot<'a> {
    pub servers: &'a [WatchServerRow],
    pub sessions: &'a [AgentSessionRow],
}

/// How much of a name fits in a log row. A session name can hold the first hundred characters of a prompt, which would fill the row on its own (and a rename
/// prints two names). The session section is where the whole name can be read.
const NAME_WIDTH: usize = 28;

/// A server changing state. `up` is green; anything else is coloured to stand out.
fn server_events(prev: &[WatchServerRow], next: &[WatchServerRow]) -> Vec<PendingEvent> {
    let mut out = Vec::new();
    for server in next {
        let Some(was) = prev.iter().find(|candidate| candidate.server == server.server) else {
            continue;
        };
        if was.state == server.state {
            continue;
        }
        out.push(match server.state {
            ServerState::Up => PendingEvent::new(
                Mark::Session,
                msg!(
                    "watch.events.server_up",
                    "サーバ {server} が起動した: {url}{mode}",
                    server = server.server,
                    url = server.url.clone().unwrap_or_else(|| "-".to_string()),
                    mode = server.mode.as_ref().map_or_default(|mode| format!(" ({mode})"))
                ),
                Some(Tone::Ok),
            ),
            state => PendingEvent::new(
                Mark::Warn,
                msg!(
                    "watch.events.server_state",
                    "サーバ {server} は {state}",
                    server = server.server,
                    state = state.as_str()
                ),
                Some(if state == ServerState::Busy {
                    Tone::Warn
                } else {
                    Tone::Dim
                }),
            ),
        });
    }
    out
}

/// How one session is named in a log row.
fn session_label(session: &AgentSessionRow) -> String {
    format!("{} [{}]", truncate_display(&session.name, NAME_WIDTH), session.tree)
}

/// What happened within one session: a rename, or a prompt starting. Entering busy, or staying busy while the status timestamp moves, both mean the next
/// prompt has started.
fn session_changes(was: &AgentSessionRow, now: &AgentSessionRow) -> Vec<PendingEvent> {
    let mut out = Vec::new();
    if was.name != now.name {
        out.push(PendingEvent::new(
            Mark::Rename,
            msg!(
                "watch.events.session_renamed",
                "セッションの名前の変更: {was} -> {label}",
                was = truncate_display(&was.name, NAME_WIDTH),
                label = session_label(now)
            ),
            None,
        ));
    }
    let restarted = now.status == Status::Busy && (was.status != Status::Busy || was.status_at_ms != now.status_at_ms);
    if restarted {
        out.push(PendingEvent::new(
            Mark::Prompt,
            msg!(
                "watch.events.prompt_running",
                "prompt 実行中: {label}",
                label = session_label(now)
            ),
            None,
        ));
    }
    out
}

/// Sessions arriving and leaving, and what happened inside the ones that stayed.
fn session_events(prev: &[AgentSessionRow], next: &[AgentSessionRow]) -> Vec<PendingEvent> {
    let mut out = Vec::new();
    for session in next {
        match prev.iter().find(|candidate| candidate.pid == session.pid) {
            None => out.push(PendingEvent::new(
                Mark::Session,
                msg!(
                    "watch.events.session_started",
                    "セッション開始: {label}",
                    label = session_label(session)
                ),
                None,
            )),
            Some(was) => out.extend(session_changes(was, session)),
        }
    }
    for session in prev {
        if !next.iter().any(|candidate| candidate.pid == session.pid) {
            out.push(PendingEvent::new(
                Mark::Session,
                msg!(
                    "watch.events.session_ended",
                    "セッション終了: {label}",
                    label = session_label(session)
                ),
                Some(Tone::Dim),
            ));
        }
    }
    out
}

/// The difference from the previous read, as events. A None `prev` (the first read) says nothing. `limit` caps how many are emitted, and whatever was dropped
/// is announced in one line: cutting silently would read as "nothing else happened".
pub fn diff_local_snapshot(prev: Option<LocalSnapshot>, next: LocalSnapshot, limit: usize) -> Vec<PendingEvent> {
    let Some(prev) = prev else {
        return Vec::new();
    };
    let mut all = server_events(prev.servers, next.servers);
    all.extend(session_events(prev.sessions, next.sessions));
    if all.len() <= limit {
        return all;
    }
    let dropped = all.len() - limit;
    all.truncate(limit);
    all.push(PendingEvent::new(
        Mark::Info,
        msg!(
            "watch.events.more_changes",
            "... ほかに {count} 件の変化",
            count = dropped
        ),
        Some(Tone::Dim),
    ));
    all
}

/// How many events one read may emit before the rest is summarised.
pub const DIFF_LIMIT: usize = 12;

/// The installed version changing: up, down, or becoming unreadable.
fn installed_change(was: &ToolVersionRow, now: &ToolVersionRow) -> Option<PendingEvent> {
    let Some(version) = &now.version else {
        // Gone or broken. Only worth saying when it used to be readable.
        was.version.as_ref()?;
        return Some(PendingEvent::new(
            Mark::Warn,
            msg!(
                "watch.events.version_failed",
                "{name} --version が失敗した: {error}",
                name = now.name,
                error = now.error.clone().unwrap_or_else(|| "?".to_string())
            ),
            None,
        ));
    };
    if was.version.as_ref() == Some(version) {
        return None;
    }
    Some(PendingEvent::new(
        Mark::Version,
        format!("{} {} -> {version}", now.name, was.version.as_deref().unwrap_or("?")),
        None,
    ))
}

/// A new version appearing upstream. Only reported when the previous value is known: a failed fetch in between would otherwise make the value merely coming back
/// look like a release. And only when the machine is actually behind it: a machine carrying a prerelease is ahead of every release upstream makes, and telling it
/// so on each one is news about somebody else's machine. The test is `is_behind`, the same one the TOOL row uses.
fn release_change(was: &ToolVersionRow, now: &ToolVersionRow) -> Option<PendingEvent> {
    let latest = now.latest.as_ref()?;
    let before = was.latest.as_ref()?;
    if before == latest || !is_behind(now) {
        return None;
    }
    Some(PendingEvent::new(
        Mark::Version,
        msg!(
            "watch.events.release_out",
            "{name} {latest} がリリースされた（インストール済みは {installed}）",
            name = now.name,
            latest = latest,
            installed = now.version.clone().unwrap_or_else(|| "?".to_string())
        ),
        None,
    ))
}

/// Changes in the versions of the locally installed CLIs, as events. These upgrade themselves in the background and say nothing when they do. A None `prev` (the
/// first read) reports nothing, the same rule as every other difference: otherwise the current version would scroll past at every startup and a real upgrade
/// would be indistinguishable.
pub fn tool_version_events(prev: Option<&[ToolVersionRow]>, next: &[ToolVersionRow]) -> Vec<PendingEvent> {
    let Some(prev) = prev else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for now in next {
        let Some(was) = prev.iter().find(|candidate| candidate.name == now.name) else {
            continue;
        };
        out.extend(installed_change(was, now));
        out.extend(release_change(was, now));
    }
    out
}

/// One line when the ssh-agent gains or loses its keys. An agent can die, or its keys expire, while the watcher runs; without this, nobody notices until the next
/// fetch fails with `Permission denied (publickey)`. A None `prev` (the first read) reports nothing; the state at startup is what the SSH row shows.
pub fn ssh_agent_events(prev: Option<&SshAgentCard>, next: &SshAgentCard) -> Vec<PendingEvent> {
    let Some(prev) = prev else {
        return Vec::new();
    };
    if prev.state == next.state {
        return Vec::new();
    }
    let mark = if next.state == SshState::Loaded {
        Mark::Step
    } else {
        Mark::Warn
    };
    vec![PendingEvent::new(mark, ssh_agent_summary(next), None)]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(pid: u32, name: &str, status: &str, status_at_ms: i64) -> AgentSessionRow {
        let mut row = crate::test_support::session_row();
        row.pid = pid;
        row.name = name.to_string();
        row.tree = "site-2".to_string();
        row.cwd = "/w".to_string();
        row.status = Status::from_host(Some(status));
        row.status_at_ms = Some(status_at_ms);
        row
    }

    fn server(state: ServerState, uptime: u64) -> WatchServerRow {
        let mut row = crate::test_support::server_row();
        row.state = state;
        row.url = Some("http://localhost:4321".to_string());
        row.mode = Some("prod".to_string());
        row.uptime_seconds = Some(uptime);
        row
    }

    fn diff(
        prev: Option<(&[WatchServerRow], &[AgentSessionRow])>,
        next: (&[WatchServerRow], &[AgentSessionRow]),
        limit: usize,
    ) -> Vec<PendingEvent> {
        diff_local_snapshot(
            prev.map(|(servers, sessions)| LocalSnapshot { servers, sessions }),
            LocalSnapshot {
                servers: next.0,
                sessions: next.1,
            },
            limit,
        )
    }

    fn marks(events: &[PendingEvent]) -> Vec<Mark> {
        events.iter().map(|event| event.mark).collect()
    }

    #[test]
    fn a_server_changing_state_is_reported_and_its_uptime_moving_is_not() {
        let up = [server(ServerState::Up, 60)];
        let down = [server(ServerState::Down, 0)];
        let events = diff(Some((&up, &[])), (&down, &[]), 12);
        assert_eq!(events.len(), 1);
        assert!(
            events[0].text.contains("admin") && events[0].text.contains("down"),
            "{events:?}"
        );
        assert_eq!((events[0].mark, events[0].tone), (Mark::Warn, Some(Tone::Dim)));
        let events = diff(Some((&down, &[])), (&up, &[]), 12);
        assert!(events[0].text.contains("http://localhost:4321 (prod)"), "{events:?}");
        assert_eq!((events[0].mark, events[0].tone), (Mark::Session, Some(Tone::Ok)));
        let busy = [server(ServerState::Busy, 0)];
        assert_eq!(diff(Some((&up, &[])), (&busy, &[]), 12)[0].tone, Some(Tone::Warn));
        // Failing example: the state holding while uptime moves says nothing.
        assert!(diff(Some((&up, &[])), (&[server(ServerState::Up, 61)], &[]), 12).is_empty());
    }

    #[test]
    fn the_first_read_says_nothing_and_neither_does_an_unchanged_one() {
        let sessions = [session(1, "a", "idle", 1_000)];
        assert!(diff(None, (&[], &sessions), 12).is_empty());
        assert!(diff(Some((&[], &sessions)), (&[], &sessions), 12).is_empty());
    }

    #[test]
    fn a_session_starting_ending_and_being_renamed() {
        let one = [session(1, "fix the panel layout", "idle", 1_000)];
        let started = diff(Some((&[], &[])), (&[], &one), 12);
        assert_eq!(marks(&started), [Mark::Session]);
        assert!(started[0].text.contains("fix the panel layout [site-2]"), "{started:?}");
        let ended = diff(Some((&[], &one)), (&[], &[]), 12);
        assert_eq!((marks(&ended), ended[0].tone), (vec![Mark::Session], Some(Tone::Dim)));
        let renamed = diff(
            Some((&[], &[session(1, "site-2-43", "idle", 1_000)])),
            (&[], &[session(1, "fix the image import", "idle", 1_000)]),
            12,
        );
        assert_eq!(marks(&renamed), [Mark::Rename]);
        assert!(
            renamed[0].text.contains("site-2-43 -> fix the image import"),
            "{renamed:?}"
        );
    }

    #[test]
    fn idle_turning_busy_or_busy_with_a_newer_time_is_a_prompt_starting_and_busy_standing_still_is_not() {
        let idle = [session(1, "a", "idle", 1_000)];
        let busy = [session(1, "a", "busy", 2_000)];
        assert_eq!(marks(&diff(Some((&[], &idle)), (&[], &busy), 12)), [Mark::Prompt]);
        let busy_later = [session(1, "a", "busy", 5_000)];
        assert_eq!(marks(&diff(Some((&[], &busy)), (&[], &busy_later), 12)), [Mark::Prompt]);
        assert!(diff(Some((&[], &busy)), (&[], &busy), 12).is_empty());
        // A session that has only just appeared is announced once, not as a prompt too.
        assert_eq!(marks(&diff(Some((&[], &[])), (&[], &busy), 12)), [Mark::Session]);
    }

    #[test]
    fn what_was_dropped_is_announced_rather_than_cut_silently() {
        let many: Vec<AgentSessionRow> = (0..20).map(|pid| session(pid, "s", "idle", 1)).collect();
        let events = diff(Some((&[], &[])), (&[], &many), 5);
        assert_eq!(events.len(), 6);
        assert!(events[5].text.contains("15"), "{events:?}");
        assert_eq!(events[5].mark, Mark::Info);
        // Up to the limit nothing is summarised.
        assert_eq!(diff(Some((&[], &[])), (&[], &many), 20).len(), 20);
    }

    fn tool(version: Option<&str>, latest: Option<&str>) -> Vec<ToolVersionRow> {
        vec![ToolVersionRow {
            name: "claude".to_string(),
            version: version.map(str::to_string),
            error: version.is_none().then(|| "spawn claude ENOENT".to_string()),
            latest: latest.map(str::to_string),
            latest_error: None,
        }]
    }

    fn texts(events: &[PendingEvent]) -> Vec<String> {
        events.iter().map(|event| event.text.clone()).collect()
    }

    #[test]
    fn tool_versions_report_an_installed_move_a_failure_and_a_release_next_to_the_installed_one() {
        let base = tool(Some("2.1.236"), Some("2.1.236"));
        // Passing examples: no baseline and no change say nothing.
        assert!(tool_version_events(None, &base).is_empty());
        assert!(tool_version_events(Some(&base), &base).is_empty());
        let moved = tool_version_events(Some(&tool(Some("2.1.235"), Some("2.1.236"))), &base);
        assert_eq!(texts(&moved), ["claude 2.1.235 -> 2.1.236"]);
        let broken = tool(None, Some("2.1.236"));
        let failed = tool_version_events(Some(&base), &broken);
        assert_eq!(marks(&failed), [Mark::Warn]);
        assert!(failed[0].text.contains("spawn claude ENOENT"));
        assert!(
            tool_version_events(Some(&broken), &broken).is_empty(),
            "no repeat while unreadable"
        );
        assert_eq!(
            texts(&tool_version_events(Some(&broken), &base)),
            ["claude ? -> 2.1.236"]
        );
        let out = tool_version_events(Some(&base), &tool(Some("2.1.236"), Some("2.1.237")));
        assert_eq!(marks(&out), [Mark::Version]);
        assert!(
            out[0].text.contains("2.1.237") && out[0].text.contains("2.1.236"),
            "{out:?}"
        );
        // Failing examples: the first time upstream can be reached, and a failed fetch that leaves the old value, say nothing.
        assert!(
            tool_version_events(
                Some(&tool(Some("2.1.236"), None)),
                &tool(Some("2.1.236"), Some("2.1.237"))
            )
            .is_empty()
        );
        let mut unreachable = base.clone();
        unreachable[0].latest_error = Some("cannot reach GitHub".to_string());
        assert!(tool_version_events(Some(&base), &unreachable).is_empty());
        // Both move together: two events, installed first.
        let both = tool_version_events(
            Some(&tool(Some("2.1.235"), Some("2.1.236"))),
            &tool(Some("2.1.236"), Some("2.1.237")),
        );
        assert_eq!(both.len(), 2);
        assert_eq!(both[0].text, "claude 2.1.235 -> 2.1.236");
    }

    #[test]
    fn a_machine_ahead_of_a_release_is_not_told_about_it() {
        let ahead = |latest: &str| tool(Some("2.2.0-alpha.7"), Some(latest));
        assert!(tool_version_events(Some(&ahead("2.1.236")), &ahead("2.1.237")).is_empty());
        // A release the prerelease has not reached is still reported.
        let events = tool_version_events(Some(&ahead("2.1.237")), &ahead("2.2.0"));
        assert_eq!(events.len(), 1, "{events:?}");
        assert!(events[0].text.contains("2.2.0") && events[0].text.contains("2.2.0-alpha.7"));
    }

    #[test]
    fn the_ssh_agent_reports_whether_it_has_keys_not_how_many() {
        let card = |state: SshState, keys: u32| SshAgentCard {
            state,
            keys,
            error: None,
        };
        let (loaded, empty) = (card(SshState::Loaded, 1), card(SshState::Empty, 0));
        assert!(ssh_agent_events(None, &empty).is_empty());
        assert!(ssh_agent_events(Some(&loaded), &loaded).is_empty());
        assert_eq!(marks(&ssh_agent_events(Some(&loaded), &empty)), [Mark::Warn]);
        assert_eq!(marks(&ssh_agent_events(Some(&empty), &loaded)), [Mark::Step]);
        assert!(ssh_agent_events(Some(&loaded), &card(SshState::Loaded, 3)).is_empty());
    }

    #[test]
    fn stamping_attaches_a_time_and_changes_nothing_else() {
        let event = PendingEvent::new(Mark::Task, "x".to_string(), None).stamp(42);
        assert_eq!(
            (event.at_ms, event.mark, event.text.as_str(), event.tone),
            (42, Mark::Task, "x", None)
        );
    }
}
