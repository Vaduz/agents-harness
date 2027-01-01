//! The whole panel: every section in one value, and its JSON form.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::clone::{AccessPane, IncomingView, LastPull, RepoView, WatchServerRow};
use super::cloud::CloudWorkerRow;
use super::event::WatchEvent;
use super::machine::{ServiceCard, SshAgentCard, ToolVersionRow};
use super::quota::{QuotaCard, QuotaSessionModeRow, QuotaWindowView};
use super::session::AgentSessionRow;
use crate::tasks::core::state::TaskCell;
use crate::watch::core::sessions::activity::ticks::SessionActivity;
use crate::watch::core::sessions::resources::ResourceSnapshot;
use crate::watch::core::trend::{TrendSnapshot, quota::QuotaTrend};

/// Everything one panel is drawn from.
#[derive(Clone, Debug, PartialEq)]
pub struct WatchPanel {
    pub now_ms: i64,
    pub started_at_ms: i64,
    /// Set while the settings file cannot be read. None otherwise, and no row is drawn.
    pub settings_file: Option<String>,
    /// None while the clone group is off.
    pub repo: Option<RepoView>,
    pub last_pull: Option<LastPull>,
    /// Seconds until the remote is checked again. None when not watching (a single run) or the clone group is off.
    pub next_check_seconds: Option<u64>,
    pub servers: Vec<WatchServerRow>,
    /// What the remote has that HEAD does not (the commits, the diff summary, and what a pull would do). None when nothing is waiting or the clone group is off.
    pub incoming: Option<IncomingView>,
    /// Events so far, oldest first. The log pane takes them from the end.
    pub events: Vec<WatchEvent>,
    /// The tail of each server's log, keyed by server id.
    pub access: BTreeMap<String, AccessPane>,
    pub quotas: Vec<QuotaCard>,
    /// What the screen draws from the recent events log (the quota trends and the past waiting of the sessions). None when it is not read (off by the setting, or not read yet), and nothing is drawn for it.
    pub trend: Option<TrendSnapshot>,
    /// Whether the ssh-agent holds keys. None when it has not been read, and the row is omitted.
    pub ssh: Option<SshAgentCard>,
    /// The live agent sessions. None and empty are different: None means nobody is reading them and the section is not drawn at all, while empty
    /// means the reader ran and found none, which is worth a row saying so.
    pub sessions: Option<Vec<AgentSessionRow>>,
    /// The activity bar of each session in `sessions`, by pid (the row's key). It sits beside the rows and not in them: the rows are compared to make the events, and a bar changes with
    /// the clock. A session with no entry is drawn with a bar of ticks that say there is no record.
    pub session_activity: BTreeMap<u32, SessionActivity>,
    /// The CPU and memory of the machine and of each session in `sessions` (by pid). It sits beside the rows for the same reason as the bars. None when they are not read (off, or no `/proc`), and nothing is drawn for it.
    pub resources: Option<ResourceSnapshot>,
    /// The task of each session that works in a Worker clone holding one, by pid (`harness tasks`). None until read; empty where no session has a task.
    pub tasks: Option<std::collections::BTreeMap<u32, TaskCell>>,
    /// The Workers in cloud sessions recorded on this machine. They have no process here, so they are not in `sessions`, and nothing that acts on a session reaches them.
    pub cloud_workers: Vec<CloudWorkerRow>,
    pub services: Vec<ServiceCard>,
    /// How the quota-opening session is set up per CLI, drawn under the matching service row.
    pub quota_sessions: Vec<QuotaSessionModeRow>,
    /// Versions of the CLIs installed locally.
    pub versions: Vec<ToolVersionRow>,
    /// harness's own version, for the frame's title (not one of `versions`, which are other people's CLIs).
    pub self_version: Option<String>,
}

impl WatchPanel {
    /// The skeleton: every section empty, `sessions` unread. What `harness watch --once --json` prints until the readers fill the sections in.
    pub fn empty(now_ms: i64, started_at_ms: i64, self_version: Option<String>) -> WatchPanel {
        WatchPanel {
            now_ms,
            started_at_ms,
            repo: None,
            last_pull: None,
            next_check_seconds: None,
            servers: Vec::new(),
            incoming: None,
            events: Vec::new(),
            access: BTreeMap::new(),
            quotas: Vec::new(),
            trend: None,
            ssh: None,
            sessions: None,
            session_activity: BTreeMap::new(),
            resources: None,
            tasks: None,
            cloud_workers: Vec::new(),
            services: Vec::new(),
            quota_sessions: Vec::new(),
            versions: Vec::new(),
            self_version,
            settings_file: None,
        }
    }

    /// The trend of one window of a card, or None while the events log is not read.
    pub fn quota_trend(&self, card: &QuotaCard, window: &QuotaWindowView) -> Option<QuotaTrend> {
        self.trend
            .as_ref()
            .map(|trend| trend.quota_trend(&card.label.to_lowercase(), window, self.now_ms))
    }

    /// The activity bar of a session: what its record gave, with the waiting that the events log saw in the past ticks. None for a session with no bar.
    pub fn activity_of(&self, row: &AgentSessionRow) -> Option<SessionActivity> {
        let bar = self.session_activity.get(&row.pid)?;
        Some(match &self.trend {
            Some(trend) => bar.with_waits(&trend.waits_of(row.pid, &row.agent)),
            None => bar.clone(),
        })
    }

    fn quota_json(&self, card: &QuotaCard) -> Value {
        let mut json = card.to_json();
        if let Some(windows) = json.get_mut("windows").and_then(Value::as_array_mut) {
            for (entry, window) in windows.iter_mut().zip(&card.windows) {
                if let (Some(object), Some(trend)) = (entry.as_object_mut(), self.quota_trend(card, window)) {
                    object.insert("trend".to_string(), trend.to_json());
                }
            }
        }
        json
    }

    pub fn to_json(&self) -> Value {
        let access: serde_json::Map<String, Value> = self
            .access
            .iter()
            .map(|(server, pane)| (server.clone(), pane.to_json()))
            .collect();
        let mut whole = json!({
            "nowMs": self.now_ms,
            "startedAtMs": self.started_at_ms,
            "repo": self.repo.as_ref().map(RepoView::to_json),
            "lastPull": self.last_pull.map(|pull| json!({ "atMs": pull.at_ms, "commits": pull.commits })),
            "nextCheckSeconds": self.next_check_seconds,
            "servers": self.servers.iter().map(WatchServerRow::to_json).collect::<Vec<_>>(),
            "incoming": self.incoming.as_ref().map(IncomingView::to_json),
            "events": self.events.iter().map(WatchEvent::to_json).collect::<Vec<_>>(),
            "access": Value::Object(access),
            "quotas": self.quotas.iter().map(|card| self.quota_json(card)).collect::<Vec<_>>(),
            "ssh": self.ssh.as_ref().map(SshAgentCard::to_json),
            "resources": self.resources.as_ref().map(ResourceSnapshot::to_json),
            "tasks": self.tasks.as_ref().map(|cells| {
                cells
                    .iter()
                    .map(|(pid, cell)| (pid.to_string(), serde_json::json!({ "issue": cell.issue, "phase": cell.phase.as_str() })))
                    .collect::<serde_json::Map<_, _>>()
            }),
            "sessions": self.sessions.as_ref().map(|rows| {
                rows.iter()
                    .map(|row| {
                        let mut json = row.to_json();
                        // The bar's raw values: how long a tick is and what each tick says, as the record gave them. The last tick is not overruled by the row's status here.
                        if let Some(object) = json.as_object_mut() {
                            object.insert(
                                "activity".to_string(),
                                self.activity_of(row).as_ref().map_or(Value::Null, SessionActivity::to_json),
                            );
                        }
                        json
                    })
                    .collect::<Vec<_>>()
            }),
            "services": self.services.iter().map(ServiceCard::to_json).collect::<Vec<_>>(),
            "quotaSessions": self.quota_sessions.iter().map(QuotaSessionModeRow::to_json).collect::<Vec<_>>(),
            "versions": self.versions.iter().map(ToolVersionRow::to_json).collect::<Vec<_>>(),
            "selfVersion": self.self_version,
        });
        // Left out with none recorded: a machine that has no cloud Worker gets the same output as one from before them.
        if !self.cloud_workers.is_empty() {
            whole["cloudWorkers"] = self.cloud_workers.iter().map(|row| row.to_json(self.now_ms)).collect();
        }
        whole
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_empty_panel_has_every_key_and_every_section_empty() {
        let json = WatchPanel::empty(2_000, 1_000, Some("1.2.3".to_string())).to_json();
        let object = json.as_object().unwrap();
        let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "access",
                "events",
                "incoming",
                "lastPull",
                "nextCheckSeconds",
                "nowMs",
                "quotaSessions",
                "quotas",
                "repo",
                "resources",
                "selfVersion",
                "servers",
                "services",
                "sessions",
                "ssh",
                "startedAtMs",
                "tasks",
                "versions",
            ]
        );
        assert_eq!(json["nowMs"], 2_000);
        assert_eq!(json["selfVersion"], "1.2.3");
        // Not read (null) is different from read and empty ([]).
        assert!(json["sessions"].is_null());
        assert!(json["repo"].is_null() && json["incoming"].is_null() && json["resources"].is_null());
        for key in ["servers", "events", "quotas", "services", "quotaSessions", "versions"] {
            assert_eq!(json[key], json!([]), "{key}");
        }
        assert_eq!(json["access"], json!({}));
    }

    #[test]
    fn a_read_and_empty_session_list_is_not_null() {
        let mut panel = WatchPanel::empty(0, 0, None);
        panel.sessions = Some(Vec::new());
        assert_eq!(panel.to_json()["sessions"], json!([]));
    }

    #[test]
    fn the_json_carries_the_trend_of_each_window_and_the_past_waiting_only_while_the_log_is_read() {
        use crate::watch::core::trend::{Mark, TrendSnapshot, Wait};
        const NOW: i64 = 1_800_000_000_000;
        const TICK_MS: i64 = 1_200_000;
        let mut panel = WatchPanel::empty(NOW, NOW - 1_000, None);
        panel.quotas = vec![crate::test_support::typical_quota(NOW)];
        let mut row = crate::test_support::session_row();
        row.pid = 7;
        panel.sessions = Some(vec![row]);
        panel.session_activity.insert(
            7,
            SessionActivity {
                tick_seconds: 1200,
                ticks: vec![crate::watch::core::sessions::activity::ticks::Tick::Idle; 24],
                cut_ms: Some(NOW),
            },
        );
        // Not read: the keys are not there (null is "read, and nothing"; absent is "not read").
        let off = panel.to_json();
        assert!(off["quotas"][0]["windows"][0].get("trend").is_none());
        assert_eq!(off["sessions"][0]["activity"]["ticks"][23], "idle");
        let mut log = TrendSnapshot::default();
        log.lifetimes.push(crate::events::core::timeline::Lifetime {
            start_ms: NOW - 24 * 3_600_000,
            end_ms: NOW,
        });
        log.marks.insert(
            ("claude".to_string(), "5h".to_string()),
            vec![Mark {
                at_ms: NOW - 4 * 3_600_000,
                used_percent: 10.0,
                resets_at_ms: Some(NOW + 3_600_000),
            }],
        );
        log.waits.push(Wait {
            pid: 7,
            agent: "claude".to_string(),
            start_ms: NOW - TICK_MS - 1_000,
            end_ms: NOW - TICK_MS,
        });
        panel.trend = Some(log);
        let on = panel.to_json();
        let trend = &on["quotas"][0]["windows"][0]["trend"];
        assert_eq!(trend["hours"], 5);
        // A value where the log has one and null (not 0) where it has none, and the last is what the screen has now.
        let values = trend["values"].as_array().unwrap();
        assert_eq!(values.len(), 12);
        assert!(
            values[1].is_null() && values[2] == 10.0 && values[11] == 26.0,
            "{values:?}"
        );
        // The cut is at the start of the last tick, so the stretch (which ends where tick 22 begins) is in tick 21 and touches no other.
        assert_eq!(on["sessions"][0]["activity"]["ticks"][21], "waiting");
        assert_eq!(on["sessions"][0]["activity"]["ticks"][22], "idle");
        assert_eq!(on["sessions"][0]["activity"]["ticks"][20], "idle");
    }
}
