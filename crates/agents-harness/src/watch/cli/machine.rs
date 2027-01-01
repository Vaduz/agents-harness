//! The readers of the tools, services, and ssh sections: the settings that switch them, and the `ReaderSpec` of each.
//!
//! Each `read` only observes (`--version`, a GET, `ssh-add -l`), so `harness watch --once` can run it. It returns the section's whole snapshot, and returns
//! nothing while its cache is fresh: the loop keeps what it has.

use std::time::Duration;

use crate::clock::now_ms;
use crate::config::value::Value;
use crate::config::{self, defaults};
use crate::msg;
use crate::watch::core::section::{Section, Update};
use crate::watch::io::reader::ReaderSpec;
use crate::watch::io::releases_cache;
use crate::watch::io::service_status::{ServiceSpec, ServiceStatus, default_services};
use crate::watch::io::ssh_agent::SshAgent;
use crate::watch::io::tool_versions::{ToolSpec, ToolVersions, default_tools};

/// How often the loop asks a reader whether it has something new. The cache of each reader decides how often it goes outside: ten minutes, a minute,
/// a minute. Asking often is what lets an update that just ran have its versions read again within seconds.
const ASK_EVERY: Duration = Duration::from_secs(5);

/// The settings of the three sections, read from `[watch]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MachineSettings {
    /// None when the section is off.
    pub tools: Option<Vec<ToolSpec>>,
    pub github_api: String,
    pub services: Option<Vec<ServiceSpec>>,
    pub ssh_agent: bool,
    /// Whether the watch asks to add a key when the agent holds none (`Loop` decides when).
    pub ssh_agent_ask: bool,
    /// Whether the watch restarts an idle session that runs an older version of its CLI than the installed one (`watch::cli::auto_restart`).
    pub sessions_auto_restart: bool,
    /// Whether the watch tells the Organizer of a repository about a task whose session is gone or whose Worker stays idle (`watch::cli::task_alerts`), and after how many minutes idle (0: not for idle).
    pub tasks: bool,
    pub task_idle_minutes: u64,
    /// Whether the watch delivers the approved requests of `[schedule]` to the Organizer of a repository (`watch::cli::schedule_delivery`).
    pub schedule: bool,
    /// Whether the watch tells the Organizer of the repository it runs in that the free space of the disk is low (`watch::cli::disk_alert`). It needs the resources, so it is on only when `[watch] resources` is on too.
    pub disk: bool,
    /// Whether the watch tells the Organizer of a repository about new comments and reviews on GitHub (`watch::cli::github_news`).
    pub github_comments: bool,
    /// Whether the watch writes the events log (`watch::cli::event_recorder`), and how many days a month file is kept after the month ends.
    pub events: bool,
    pub events_keep_days: u64,
    /// One line for every entry of `tool_repos` that was left out. Empty while the tools section is off.
    pub tool_problems: Vec<String>,
    /// The same for `service_pages` and the services section.
    pub service_problems: Vec<String>,
}

impl MachineSettings {
    /// The lines of both keys.
    pub fn problems(&self) -> Vec<String> {
        self.tool_problems
            .iter()
            .chain(&self.service_problems)
            .cloned()
            .collect()
    }
}

/// `"<left>=<right>"` as the two parts, each trimmed and not empty. None for anything else.
fn pair(entry: &str) -> Option<(&str, &str)> {
    let (left, right) = entry.split_once('=')?;
    let (left, right) = (left.trim(), right.trim());
    (!left.is_empty() && !right.is_empty()).then_some((left, right))
}

/// The entries that are `a=b`, and one line for each that is not: the key, the entry, the form it needs, and what is used instead (`defaults` says so
/// when no entry is valid).
fn pairs<'a>(
    key: &str,
    form: &str,
    entries: &'a [String],
    defaults: impl Fn() -> String,
) -> (Vec<(&'a str, &'a str)>, Vec<String>) {
    let valid: Vec<(&str, &str)> = entries.iter().filter_map(|entry| pair(entry)).collect();
    let instead = if valid.is_empty() {
        defaults()
    } else {
        msg!("watch.settings.rest_is_used", "残りの項目を使う")
    };
    let problems = entries
        .iter()
        .filter(|entry| pair(entry).is_none())
        .map(|entry| {
            msg!(
                "watch.settings.entry_dropped",
                "[watch] {key} の項目 {entry} を除いた: {form} の形でない。{instead}",
                key = key,
                entry = format!("\"{entry}\""),
                form = form,
                instead = instead
            )
        })
        .collect();
    (valid, problems)
}

/// The settings in `values` (the `[watch]` section with the defaults filled in). An entry of `tool_repos` or `service_pages` that is not `a=b` is left out,
/// with one line that says so (`problems`): a mistyped line costs that line, not the dashboard.
pub fn settings_of(values: &[(String, Value)]) -> MachineSettings {
    let auto_update = config::typed::flag(values, "TOOLS_AUTO_UPDATE");
    let repos = config::typed::strings(values, "TOOL_REPOS");
    let mut tool_problems = Vec::new();
    let tools = config::typed::flag(values, "TOOLS").then(|| {
        let (valid, problems) = pairs("tool_repos", "<command>=<owner>/<repo>", &repos, || {
            msg!(
                "watch.settings.default_tools_are_used",
                "有効な項目が無いので、claude と codex を監視する"
            )
        });
        tool_problems = problems;
        let listed: Vec<ToolSpec> = valid
            .into_iter()
            .map(|(command, repo)| ToolSpec {
                command: command.to_string(),
                repo: repo.to_string(),
                auto_update,
            })
            .collect();
        if listed.is_empty() {
            default_tools(auto_update)
        } else {
            listed
        }
    });
    let pages = config::typed::strings(values, "SERVICE_PAGES");
    let mut service_problems = Vec::new();
    let services = config::typed::flag(values, "SERVICES").then(|| {
        let (valid, problems) = pairs("service_pages", "<name>=<page URL>", &pages, || {
            msg!(
                "watch.settings.default_pages_are_used",
                "有効な項目が無いので、Claude と OpenAI の status ページを監視する"
            )
        });
        service_problems = problems;
        let listed: Vec<ServiceSpec> = valid
            .into_iter()
            .map(|(name, page)| ServiceSpec {
                name: name.to_string(),
                page: page.to_string(),
            })
            .collect();
        if listed.is_empty() { default_services() } else { listed }
    });
    let github_api = match config::typed::get(values, "GITHUB_API") {
        Some(Value::Str(api)) if !api.trim().is_empty() => api.trim().to_string(),
        _ => crate::watch::io::tool_versions::GITHUB_API.to_string(),
    };
    MachineSettings {
        tool_problems,
        service_problems,
        tools,
        github_api,
        services,
        ssh_agent: config::typed::flag(values, "SSH_AGENT"),
        ssh_agent_ask: config::typed::flag(values, "SSH_AGENT_ASK"),
        sessions_auto_restart: config::typed::flag(values, "SESSIONS_AUTO_RESTART"),
        tasks: config::typed::flag(values, "TASKS"),
        task_idle_minutes: match config::typed::get(values, "TASK_IDLE_MINUTES") {
            Some(Value::Int(minutes)) if *minutes >= 0 => *minutes as u64,
            _ => 30,
        },
        schedule: config::typed::flag(values, "SCHEDULE"),
        disk: config::typed::flag(values, "DISK") && config::typed::flag(values, "RESOURCES"),
        github_comments: config::typed::flag(values, "GITHUB_COMMENTS"),
        events: config::typed::flag(values, "EVENTS"),
        events_keep_days: match config::typed::get(values, "EVENTS_KEEP_DAYS") {
            Some(Value::Int(days)) if *days >= 1 => *days as u64,
            _ => crate::events::core::months::KEEP_DAYS,
        },
    }
}

/// The settings of this repository.
pub fn settings() -> MachineSettings {
    settings_of(&config::section::values("watch", &defaults::defaults("watch")))
}

/// What names this watcher to the servers it asks.
fn user_agent() -> String {
    format!("agents-harness/{}", env!("CARGO_PKG_VERSION"))
}

/// The readers of the sections that are on, in the order tools, services, ssh. `write_cache` is whether the tools reader may write its cache file of GitHub's
/// answers (false for `--once`, which writes nothing: it still reads what is there).
pub fn readers(settings: &MachineSettings, write_cache: bool) -> Vec<ReaderSpec> {
    let mut specs = Vec::new();
    if let Some(tools) = &settings.tools {
        let mut versions = ToolVersions::with_api(
            tools.clone(),
            &settings.github_api,
            &user_agent(),
            crate::watch::io::tool_versions::TTL_MS,
        )
        .with_store(releases_cache::dir(), write_cache);
        specs.push(ReaderSpec {
            name: "tools",
            interval: ASK_EVERY,
            read: Box::new(move || {
                versions
                    .rows(now_ms())
                    .map_or_default(|rows| vec![Update::Section(Section::Tools(rows))])
            }),
        });
    }
    if let Some(services) = &settings.services {
        let mut status = ServiceStatus::new(services.clone());
        specs.push(ReaderSpec {
            name: "services",
            interval: ASK_EVERY,
            read: Box::new(move || {
                status
                    .cards(now_ms())
                    .map_or_default(|cards| vec![Update::Section(Section::Services(cards))])
            }),
        });
    }
    if settings.ssh_agent {
        let mut agent = SshAgent::new();
        specs.push(ReaderSpec {
            name: "ssh",
            interval: ASK_EVERY,
            read: Box::new(move || {
                agent
                    .card(now_ms())
                    .map_or_default(|card| vec![Update::Section(Section::Ssh(Some(card)))])
            }),
        });
    }
    specs
}

/// The names of the CLIs that may be updated by themselves: the tools that are on and have auto-update on.
pub fn auto_update_names(settings: &MachineSettings) -> Vec<String> {
    settings
        .tools
        .iter()
        .flatten()
        .filter(|tool| tool.auto_update)
        .map(|tool| tool.command.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::values;

    #[test]
    fn the_defaults_turn_the_three_sections_on_with_the_two_clis_and_the_two_pages() {
        let settings = settings_of(&values(&[]));
        let tools = settings.tools.unwrap();
        assert_eq!(
            tools
                .iter()
                .map(|tool| (tool.command.as_str(), tool.repo.as_str(), tool.auto_update))
                .collect::<Vec<_>>(),
            [
                ("claude", "anthropics/claude-code", true),
                ("codex", "openai/codex", true)
            ]
        );
        assert_eq!(settings.services.unwrap().len(), 2);
        // The ssh-agent is read by default, and the question about adding a key is not asked by default.
        assert!(settings.ssh_agent && !settings.ssh_agent_ask);
        assert_eq!(settings.github_api, "https://api.github.com");
    }

    #[test]
    fn the_question_about_a_key_is_asked_only_when_its_own_switch_is_on() {
        // The automatic restart of sessions is on by default and follows its key. Failing example: the key set to false.
        assert!(settings_of(&values(&[])).sessions_auto_restart);
        assert!(settings_of(&values(&[("SESSIONS_AUTO_RESTART", Value::Bool(true))])).sessions_auto_restart);
        assert!(!settings_of(&values(&[("SESSIONS_AUTO_RESTART", Value::Bool(false))])).sessions_auto_restart);
        assert!(settings_of(&values(&[("SSH_AGENT_ASK", Value::Bool(true))])).ssh_agent_ask);
        assert!(!settings_of(&values(&[("SSH_AGENT_ASK", Value::Bool(false))])).ssh_agent_ask);
    }

    #[test]
    fn each_switch_turns_its_own_section_off_and_only_that_one() {
        let off = settings_of(&values(&[("TOOLS", Value::Bool(false))]));
        assert!(off.tools.is_none() && off.services.is_some() && off.ssh_agent);
        assert_eq!(
            readers(&off, true).iter().map(|spec| spec.name).collect::<Vec<_>>(),
            ["services", "ssh"]
        );
        let off = settings_of(&values(&[("SERVICES", Value::Bool(false))]));
        assert_eq!(
            readers(&off, true).iter().map(|spec| spec.name).collect::<Vec<_>>(),
            ["tools", "ssh"]
        );
        let off = settings_of(&values(&[("SSH_AGENT", Value::Bool(false))]));
        assert_eq!(
            readers(&off, true).iter().map(|spec| spec.name).collect::<Vec<_>>(),
            ["tools", "services"]
        );
        let all = settings_of(&values(&[]));
        assert_eq!(
            readers(&all, true).iter().map(|spec| spec.name).collect::<Vec<_>>(),
            ["tools", "services", "ssh"]
        );
    }

    #[test]
    fn auto_update_follows_its_switch_and_the_tools_switch() {
        assert_eq!(auto_update_names(&settings_of(&values(&[]))), ["claude", "codex"]);
        // Failing examples: auto-update off, and the section off.
        assert!(auto_update_names(&settings_of(&values(&[("TOOLS_AUTO_UPDATE", Value::Bool(false))]))).is_empty());
        assert!(auto_update_names(&settings_of(&values(&[("TOOLS", Value::Bool(false))]))).is_empty());
        // With auto-update off the rows still exist.
        assert_eq!(
            settings_of(&values(&[("TOOLS_AUTO_UPDATE", Value::Bool(false))]))
                .tools
                .unwrap()
                .len(),
            2
        );
    }

    #[test]
    fn every_entry_that_is_left_out_gets_a_line_that_holds_it_and_the_form_it_needs() {
        // The key, the form, and the default the line names when no entry is valid.
        let keys = [
            ("TOOL_REPOS", "tool_repos", "<command>=<owner>/<repo>", "codex"),
            ("SERVICE_PAGES", "service_pages", "<name>=<page URL>", "OpenAI"),
        ];
        for (name, key, form, default_word) in keys {
            let lines = |entries: &[&str]| settings_of(&values(&[(name, Value::strs(entries))])).problems();
            // Passing examples: a valid entry, and nothing written.
            assert_eq!(lines(&["a=b"]), Vec::<String>::new(), "{key}");
            assert_eq!(lines(&[]), Vec::<String>::new(), "{key}");
            // Failing examples: each form of a wrong entry, beside a valid one.
            for wrong in ["claude", "=x/y", "z=", ""] {
                let found = lines(&["a=b", wrong]);
                assert_eq!(found.len(), 1, "{key} {wrong:?}: {found:?}");
                for part in [key, &format!("\"{wrong}\""), form] {
                    assert!(found[0].contains(part), "{}", found[0]);
                }
                assert!(!found[0].contains(default_word), "{}", found[0]);
            }
            // Only wrong entries: one line each, and each names the default.
            let found = lines(&["x", "y"]);
            assert_eq!(found.len(), 2, "{found:?}");
            assert!(found.iter().all(|line| line.contains(default_word)), "{found:?}");
        }
        // A section that is off says nothing about its key.
        let off = settings_of(&values(&[
            ("TOOLS", Value::Bool(false)),
            ("SERVICES", Value::Bool(false)),
            ("TOOL_REPOS", Value::strs(&["x"])),
            ("SERVICE_PAGES", Value::strs(&["x"])),
        ]));
        assert!(off.problems().is_empty());
    }

    #[test]
    fn listed_entries_replace_the_defaults_and_a_mistyped_entry_is_left_out() {
        let settings = settings_of(&values(&[
            (
                "TOOL_REPOS",
                Value::strs(&["gemini = google-gemini/gemini-cli", "no-equals", "=x/y", "z="]),
            ),
            (
                "SERVICE_PAGES",
                Value::strs(&["Mine=https://status.example.com", "broken"]),
            ),
            ("GITHUB_API", Value::str("https://ghe.example.com/api/v3")),
        ]));
        let tools = settings.tools.unwrap();
        assert_eq!(tools.len(), 1);
        assert_eq!(
            (tools[0].command.as_str(), tools[0].repo.as_str()),
            ("gemini", "google-gemini/gemini-cli")
        );
        let services = settings.services.unwrap();
        assert_eq!(
            services,
            [ServiceSpec {
                name: "Mine".to_string(),
                page: "https://status.example.com".to_string()
            }]
        );
        assert_eq!(settings.github_api, "https://ghe.example.com/api/v3");
        // Only mistyped entries: the defaults, not an empty section.
        let settings = settings_of(&values(&[("TOOL_REPOS", Value::strs(&["x"]))]));
        assert_eq!(settings.tools.unwrap().len(), 2);
        let blank = settings_of(&values(&[("GITHUB_API", Value::str("  "))]));
        assert_eq!(blank.github_api, "https://api.github.com");
    }
}
