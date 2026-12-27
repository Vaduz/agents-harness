//! The servers of the clone group: how each is run (an npm script, or commands for a server the harness does not spawn), when a pull restarts it, and the steps a restart takes.

use crate::config::{self, value::Value};
use crate::msg;
use crate::watch::core::plan::{RestartRule, ServerPolicy};
use crate::watch::io::command_server::CommandSet;

use super::fields::{bool_field, list_field, read_rows, reject_unknown_keys, string_field};

/// How a server is run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerKind {
    /// An npm script: `<package manager> run <script>`. The package manager is read from the lockfile when it is needed.
    Script {
        script: String,
        /// A script to run **before anything is stopped**. A build that fails leaves the running server alone and says so.
        build: Option<String>,
        /// A script to run before **every** start, including the one inside a restart; it also runs before the stop, and a failure leaves the old server running.
        pre_start: Option<String>,
        /// Whether the server outlives the watch: its own process group, output in the log file, a pid file, and adopted by the next watch.
        detached: bool,
    },
    /// Commands (argv lists) for a server the harness does not spawn itself (under systemd, pm2, and so on).
    Commands(CommandSet),
}

/// One server of the clone group.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerSpec {
    pub id: String,
    pub label: Option<String>,
    pub rule: RestartRule,
    pub kind: ServerKind,
}

/// The step that stops the running server.
fn step_stop() -> String {
    msg!("watch.tree.step_stop", "停止する")
}

impl ServerSpec {
    pub fn policy(&self) -> ServerPolicy {
        ServerPolicy {
            id: self.id.clone(),
            rule: self.rule.clone(),
        }
    }

    /// The steps a restart will take, in order, for the dry run to print.
    pub fn restart_steps(&self) -> Vec<String> {
        match &self.kind {
            ServerKind::Script {
                script,
                build,
                pre_start,
                ..
            } => {
                let mut steps = Vec::new();
                if let Some(build) = build {
                    steps.push(msg!("watch.tree.step_build", "build（{script}）", script = build));
                }
                if let Some(pre_start) = pre_start {
                    steps.push(msg!(
                        "watch.tree.step_pre_start",
                        "pre_start（{script}）",
                        script = pre_start
                    ));
                }
                steps.push(step_stop());
                steps.push(msg!("watch.tree.step_start", "起動する（{script}）", script = script));
                steps
            }
            ServerKind::Commands(_) => vec![step_stop(), msg!("watch.tree.step_start_command", "起動する")],
        }
    }
}

/// An id becomes part of file names (`<log_dir>/<id>.txt`, `servers/<id>.pid`), so it may not move the path anywhere else.
fn valid_id(id: &str) -> bool {
    !id.starts_with('.')
        && id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '.' || ch == '_' || ch == '-')
}

fn restart_rule(row: &[(String, Value)]) -> Result<RestartRule, String> {
    let restart = list_field(row, "restart_paths")?;
    let ignore = list_field(row, "ignore_paths")?;
    match (restart, ignore) {
        (Some(_), Some(_)) => Err(msg!(
            "watch.tree.both_rules",
            "restart_paths と ignore_paths は同時に書けない"
        )),
        (Some(paths), None) => Ok(RestartRule::IfPrefixed(paths)),
        (None, Some(paths)) => Ok(RestartRule::Unless(paths)),
        // Nothing written: restart for anything except test files and root documents, the blunt default `--start` has.
        (None, None) => Ok(RestartRule::Unless(Vec::new())),
    }
}

fn server_from(row: &[(String, Value)]) -> Result<ServerSpec, String> {
    reject_unknown_keys(row, "watch.servers")?;
    let id = string_field(row, "id")?.ok_or_else(|| msg!("watch.tree.no_id", "id が無い"))?;
    if !valid_id(&id) {
        return Err(msg!(
            "watch.tree.bad_id",
            "id {id} はファイル名になるので、英数字と . _ - だけで、先頭は . にできない",
            id = id
        ));
    }
    let label = string_field(row, "label")?;
    let rule = restart_rule(row)?;
    let script = string_field(row, "script")?;
    let start = list_field(row, "start")?;
    let kind = match (script, start) {
        (Some(_), Some(_)) => {
            return Err(msg!("watch.tree.script_and_start", "script と start は同時に書けない"));
        }
        (Some(script), None) => {
            if config::typed::get(row, "stop").is_some() || config::typed::get(row, "probe").is_some() {
                return Err(msg!(
                    "watch.tree.script_with_commands",
                    "script のサーバに stop と probe は書けない"
                ));
            }
            ServerKind::Script {
                script,
                build: string_field(row, "build")?,
                pre_start: string_field(row, "pre_start")?,
                detached: bool_field(row, "detached")?.unwrap_or(false),
            }
        }
        (None, Some(start)) => {
            if ["build", "pre_start", "detached"]
                .iter()
                .any(|key| config::typed::get(row, key).is_some())
            {
                return Err(msg!(
                    "watch.tree.commands_with_script_keys",
                    "start のサーバに build・pre_start・detached は書けない"
                ));
            }
            let stop = list_field(row, "stop")?.unwrap_or_default();
            let probe = list_field(row, "probe")?.unwrap_or_default();
            if start.is_empty() || stop.is_empty() || probe.is_empty() {
                return Err(msg!(
                    "watch.tree.commands_incomplete",
                    "start・stop・probe の 3 つとも、空でない並びで書く"
                ));
            }
            ServerKind::Commands(CommandSet { start, stop, probe })
        }
        (None, None) => {
            return Err(msg!(
                "watch.tree.no_script_or_start",
                "script か start のどちらかを書く"
            ));
        }
    };
    Ok(ServerSpec { id, label, rule, kind })
}

/// The servers of `[[watch.servers]]`. An entry whose id an earlier one already has is left out like any other bad entry.
pub(super) fn servers(values: &[(String, Value)], problems: &mut Vec<String>) -> Vec<ServerSpec> {
    read_rows(
        values,
        "SERVERS",
        |fields, accepted| {
            let server = server_from(fields)?;
            if accepted.iter().any(|known: &ServerSpec| known.id == server.id) {
                Err(msg!(
                    "watch.tree.duplicate_id",
                    "id {id} が重なっている",
                    id = server.id
                ))
            } else {
                Ok(server)
            }
        },
        |number, reason| {
            msg!(
                "watch.tree.bad_server",
                "servers の {number} 番目を除いた: {reason}",
                number = number,
                reason = reason
            )
        },
        problems,
    )
}

/// A server for `--start <script>`: restarts for anything that is not a test file or a root document, with `build` when `--build` was given. It is the same thing a
/// described `[[watch.servers]]` entry with only `id` and `script` builds.
pub fn server_for_start(script: &str, build: Option<&str>) -> ServerSpec {
    ServerSpec {
        id: script.to_string(),
        label: None,
        rule: RestartRule::Unless(Vec::new()),
        kind: ServerKind::Script {
            script: script.to_string(),
            build: build.map(str::to_string),
            pre_start: None,
            detached: false,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{table, values};
    use crate::watch::cli::tree::settings::settings_of;

    #[test]
    fn a_script_server_has_its_steps_and_defaults() {
        let settings = settings_of(&values(&[(
            "SERVERS",
            Value::List(vec![table(&[
                ("id", Value::str("web")),
                ("script", Value::str("start")),
                ("build", Value::str("build")),
                ("pre_start", Value::str("migrate")),
                ("detached", Value::Bool(true)),
                ("restart_paths", Value::strs(&["web/", "package.json"])),
            ])]),
        )]));
        assert!(settings.problems.is_empty(), "{:?}", settings.problems);
        let server = &settings.servers[0];
        assert_eq!(server.id, "web");
        assert_eq!(
            server.rule,
            RestartRule::IfPrefixed(vec!["web/".to_string(), "package.json".to_string()])
        );
        assert_eq!(
            server.kind,
            ServerKind::Script {
                script: "start".to_string(),
                build: Some("build".to_string()),
                pre_start: Some("migrate".to_string()),
                detached: true
            }
        );
        // build, pre_start, stop, start: four steps in that order.
        assert_eq!(server.restart_steps().len(), 4);
        // Nothing written for the rule is the blunt default; only the id and the script are needed.
        let minimal = settings_of(&values(&[(
            "SERVERS",
            Value::List(vec![table(&[("id", Value::str("dev")), ("script", Value::str("dev"))])]),
        )]));
        assert_eq!(minimal.servers[0].rule, RestartRule::Unless(Vec::new()));
        assert_eq!(minimal.servers[0], server_for_start("dev", None));
        assert_eq!(minimal.servers[0].restart_steps().len(), 2);
    }

    #[test]
    fn a_command_server_needs_start_stop_and_probe() {
        let complete = settings_of(&values(&[(
            "SERVERS",
            Value::List(vec![table(&[
                ("id", Value::str("api")),
                ("start", Value::strs(&["systemctl", "--user", "start", "api"])),
                ("stop", Value::strs(&["systemctl", "--user", "stop", "api"])),
                ("probe", Value::strs(&["systemctl", "--user", "is-active", "api"])),
            ])]),
        )]));
        assert!(complete.problems.is_empty(), "{:?}", complete.problems);
        assert!(matches!(complete.servers[0].kind, ServerKind::Commands(_)));
        // Failing example: one of the three missing.
        let partial = settings_of(&values(&[(
            "SERVERS",
            Value::List(vec![table(&[
                ("id", Value::str("api")),
                ("start", Value::strs(&["x"])),
                ("stop", Value::strs(&["y"])),
            ])]),
        )]));
        assert!(partial.servers.is_empty());
        assert_eq!(partial.problems.len(), 1);
    }

    #[test]
    fn every_bad_server_entry_costs_only_that_entry() {
        // Failing examples, each with the reason it is refused: both rules, an unknown key, an id that moves the path, a script together with a start, neither, a duplicate id, a
        // value of the wrong type, and a row that is not a table. The one good entry survives all of them.
        let good = table(&[("id", Value::str("ok")), ("script", Value::str("dev"))]);
        let bad = vec![
            table(&[
                ("id", Value::str("a")),
                ("script", Value::str("dev")),
                ("restart_paths", Value::strs(&["x/"])),
                ("ignore_paths", Value::strs(&["y/"])),
            ]),
            table(&[
                ("id", Value::str("b")),
                ("script", Value::str("dev")),
                ("restart_pathes", Value::strs(&["x/"])),
            ]),
            table(&[("id", Value::str("../c")), ("script", Value::str("dev"))]),
            table(&[("id", Value::str(".hidden")), ("script", Value::str("dev"))]),
            table(&[
                ("id", Value::str("d")),
                ("script", Value::str("dev")),
                ("start", Value::strs(&["x"])),
            ]),
            table(&[("id", Value::str("e"))]),
            table(&[("id", Value::str("ok")), ("script", Value::str("again"))]),
            table(&[("id", Value::str("f")), ("script", Value::Bool(true))]),
            table(&[("script", Value::str("dev"))]),
            Value::Str("not a table".to_string()),
        ];
        let count = bad.len();
        let mut all = vec![good];
        all.extend(bad);
        let settings = settings_of(&values(&[("SERVERS", Value::List(all))]));
        assert_eq!(
            settings
                .servers
                .iter()
                .map(|server| server.id.as_str())
                .collect::<Vec<_>>(),
            ["ok"]
        );
        assert_eq!(settings.problems.len(), count);
    }
}
