//! What arrives at the screen loop, and how a section's snapshot replaces its part of the panel. Pure.
//!
//! Every reader thread owns one section (or one group of them) and sends **the whole snapshot of it**, not a diff: the screen loop replaces
//! that part of the panel and draws. So a reader that is slow or fails changes only its own part of the screen, and two readers never write the
//! same field. The variants of `Section` are named after the readers that fill them in.

use std::collections::BTreeMap;

use super::cleaned;
use super::keys::Key;
use super::sessions::activity::ticks::SessionActivity;
use super::sessions::resources::ResourceSnapshot;
use super::trend::TrendSnapshot;
use super::types::{
    clone::{AccessPane, IncomingView, LastPull, RepoView, WatchServerRow},
    cloud::CloudWorkerRow,
    event::WatchEvent,
    machine::{ServiceCard, SshAgentCard, ToolVersionRow},
    panel::WatchPanel,
    quota::{QuotaCard, QuotaSessionModeRow},
    session::AgentSessionRow,
};
use crate::tasks::core::state::TaskCell;

/// The snapshot of the clone group (the repository, the dev servers, and what they log). A clone whose group is off never sends one.
#[derive(Clone, Debug, PartialEq)]
pub struct TreeSnapshot {
    pub repo: Option<RepoView>,
    pub last_pull: Option<LastPull>,
    pub next_check_seconds: Option<u64>,
    pub servers: Vec<WatchServerRow>,
    pub access: BTreeMap<String, AccessPane>,
    /// What is waiting on the remote. None when nothing is.
    pub incoming: Option<IncomingView>,
}

/// One section's whole snapshot.
#[derive(Clone, Debug, PartialEq)]
pub enum Section {
    /// Sessions: the live agent sessions. An empty list is "read, and none found".
    Sessions(Vec<AgentSessionRow>),
    /// Sessions: the activity bar of each session, by pid. It is a section of its own and not a field of the rows, because the rows are compared to make the events and a bar
    /// that changes with the clock would make one every tick.
    SessionActivity(BTreeMap<u32, SessionActivity>),
    /// Sessions: the CPU and memory of the machine and of each session, by pid. None when they are not read: off by the setting, or no `/proc` (macOS). A section of its own, like the bars, because the values change every look.
    Resources(Option<ResourceSnapshot>),
    /// Sessions: the task of each session that works in a Worker clone holding one, by pid (`harness tasks`). None when the setting is off.
    Tasks(Option<BTreeMap<u32, TaskCell>>),
    /// Cloud: the Workers in cloud sessions recorded on this machine, each with its task. Empty where none is recorded.
    CloudWorkers(Vec<CloudWorkerRow>),
    /// Quota: the usage windows, and how the quota-opening session is set up per CLI.
    Quota {
        cards: Vec<QuotaCard>,
        sessions: Vec<QuotaSessionModeRow>,
    },
    /// Trend: the recent events log cut down to what the screen draws. None when it is not read (the setting is off).
    Trend(Option<TrendSnapshot>),
    /// Tools: the versions of the CLIs.
    Tools(Vec<ToolVersionRow>),
    /// Services: the status pages.
    Services(Vec<ServiceCard>),
    /// Ssh: the ssh-agent (None when it was not read).
    Ssh(Option<SshAgentCard>),
    /// The line that says the settings file cannot be read, so the watch runs on the defaults. Sent once: the file is read once per process.
    SettingsFile(String),
    /// Clone.
    Tree(Box<TreeSnapshot>),
}

/// What the screen loop receives, from the reader threads, the key reader, and the timer.
#[derive(Clone, Debug, PartialEq)]
pub enum Update {
    /// The sample interval passed: redraw.
    Tick,
    Key(Key),
    Section(Section),
    /// One event to add to the log pane (and to `watch.jsonl`).
    Event(WatchEvent),
    /// A verb started from the screen (or by a reader on its own) has finished. **Exactly one per verb that was started**, sent by whatever thread ran it, and
    /// only by it: the screen loop clears its one `busy` slot on this, writes the closing row (`<verb> <key> done|failed X.Xs`) and puts the result on the bottom
    /// line for a few seconds. A reader never sends it.
    Done(ActionDone),
}

/// How a verb ended: the key of the target, the verb, whether it worked, and how long it took.
#[derive(Clone, Debug, PartialEq)]
pub struct ActionDone {
    /// The key of the target (`tool:claude`).
    pub target: String,
    pub verb: String,
    pub ok: bool,
    pub elapsed_ms: u64,
}

/// How many events the panel keeps. The watcher runs for days, so this cannot be unbounded, and the pane only ever uses the last few dozen.
const EVENT_LIMIT: usize = 200;

impl WatchPanel {
    /// Replaces the part of the panel the snapshot owns.
    pub fn apply(&mut self, mut section: Section) {
        cleaned::section(&mut section);
        match section {
            Section::Sessions(rows) => self.sessions = Some(rows),
            Section::SessionActivity(bars) => self.session_activity = bars,
            Section::Resources(resources) => self.resources = resources,
            Section::Tasks(cells) => self.tasks = cells,
            Section::CloudWorkers(rows) => self.cloud_workers = rows,
            Section::Quota { cards, sessions } => {
                self.quotas = cards;
                self.quota_sessions = sessions;
            }
            Section::Trend(trend) => self.trend = trend,
            Section::Tools(rows) => self.versions = rows,
            Section::Services(cards) => self.services = cards,
            Section::Ssh(card) => self.ssh = card,
            Section::SettingsFile(line) => self.settings_file = Some(line),
            Section::Tree(tree) => {
                let tree = *tree;
                self.repo = tree.repo;
                self.last_pull = tree.last_pull;
                self.next_check_seconds = tree.next_check_seconds;
                self.servers = tree.servers;
                self.access = tree.access;
                self.incoming = tree.incoming;
            }
        }
    }

    /// Adds one event at the end, and drops the oldest ones past `EVENT_LIMIT`.
    pub fn push_event(&mut self, mut event: WatchEvent) {
        cleaned::event(&mut event);
        self.events.push(event);
        let excess = self.events.len().saturating_sub(EVENT_LIMIT);
        self.events.drain(..excess);
    }
}

#[cfg(test)]
mod tests {
    use super::super::types::{
        event::Mark,
        machine::{ServiceIndicator, SshState},
    };
    use super::*;

    fn event(at_ms: i64) -> WatchEvent {
        WatchEvent {
            at_ms,
            mark: Mark::Info,
            text: at_ms.to_string(),
            tone: None,
        }
    }

    #[test]
    fn a_snapshot_replaces_only_its_own_part() {
        let mut panel = WatchPanel::empty(1, 0, None);
        panel.apply(Section::Sessions(Vec::new()));
        assert_eq!(panel.sessions, Some(Vec::new()), "read, and none found");
        panel.apply(Section::Ssh(Some(SshAgentCard {
            state: SshState::Empty,
            keys: 0,
            error: None,
        })));
        panel.apply(Section::Services(vec![ServiceCard {
            name: "Claude".to_string(),
            page_url: "https://status.example".to_string(),
            indicator: ServiceIndicator::None,
            description: String::new(),
            degraded: Vec::new(),
            error: None,
        }]));
        // A later snapshot of another section leaves these alone, and a later snapshot of the same section replaces them whole.
        panel.apply(Section::Tools(Vec::new()));
        assert!(panel.ssh.is_some() && panel.services.len() == 1 && panel.sessions.is_some());
        panel.apply(Section::Services(Vec::new()));
        assert!(panel.services.is_empty() && panel.ssh.is_some());
        panel.apply(Section::Ssh(None));
        assert!(panel.ssh.is_none());
    }

    #[test]
    fn the_tree_snapshot_owns_the_repository_servers_and_access() {
        let mut panel = WatchPanel::empty(1, 0, None);
        panel.apply(Section::Tree(Box::new(TreeSnapshot {
            repo: Some(RepoView {
                root: "/r".to_string(),
                branch: "main".to_string(),
                head: "abc".to_string(),
                remote: "origin/main".to_string(),
                behind: 2,
            }),
            last_pull: Some(LastPull { at_ms: 5, commits: 1 }),
            next_check_seconds: Some(30),
            servers: Vec::new(),
            access: BTreeMap::new(),
            incoming: Some(IncomingView {
                now_ms: 1,
                from_sha: "a".to_string(),
                to_sha: "b".to_string(),
                commits: Vec::new(),
                total_commits: 2,
                files: Vec::new(),
                total_files: 0,
                insertions: 0,
                deletions: 0,
                plan: String::new(),
            }),
        })));
        assert_eq!(panel.incoming.as_ref().map(|view| view.total_commits), Some(2));
        assert_eq!(panel.repo.as_ref().map(|repo| repo.behind), Some(2));
        assert_eq!(panel.next_check_seconds, Some(30));
        assert!(
            panel.sessions.is_none(),
            "the clone snapshot does not touch the machine group"
        );
    }

    #[test]
    fn push_event_keeps_the_newest_events_only() {
        let mut panel = WatchPanel::empty(1, 0, None);
        for at in 0..(EVENT_LIMIT as i64 + 5) {
            panel.push_event(event(at));
        }
        assert_eq!(panel.events.len(), EVENT_LIMIT);
        assert_eq!(panel.events.first().map(|event| event.at_ms), Some(5));
        assert_eq!(
            panel.events.last().map(|event| event.at_ms),
            Some(EVENT_LIMIT as i64 + 4)
        );
    }
}
