//! What installs tools with mise: the calls the harness makes itself, and the command it prints for a person to run. Both take the
//! same shape in a cloud session (→ docs/distribution.md#クラウドのセッション).

use std::collections::BTreeSet;
use std::path::Path;

use super::RUN_TIMEOUT;
use super::linters::LINTERS;
use crate::{config, data, msg, pin, process};

/// One `mise install`: its arguments and the environment added for it.
pub(super) struct Call {
    pub(super) args: Vec<String>,
    pub(super) env: &'static [(&'static str, &'static str)],
}

/// The tools of the harness's own declaration (`src/agents_harness/harness-tools.toml` bundled in the executable, not the copy in the clone, which the repository can edit): name to
/// version. These names are public, so a cloud session may ask the versions host about them.
fn shipped_tools() -> Vec<(String, String)> {
    let Some(table) = data::text("harness-tools.toml").and_then(|text| text.parse::<toml::Table>().ok()) else {
        return Vec::new();
    };
    let Some(tools) = table.get("tools").and_then(toml::Value::as_table) else {
        return Vec::new();
    };
    tools
        .iter()
        .filter_map(|(name, version)| Some((name.clone(), version.as_str()?.to_string())))
        .collect()
}

/// Whether `text` has the form of a version. Anything else a repository wrote (a path, a ref) does not go into a call that asks the versions host.
fn is_version(text: &str) -> bool {
    text == "latest"
        || (text
            .strip_prefix('v')
            .unwrap_or(text)
            .starts_with(|c: char| c.is_ascii_digit())
            && text.chars().all(|c| c.is_ascii_alphanumeric() || ".+-_".contains(c)))
}

/// The versions the clone's settings ask for, of `tool`, in the answer of `mise ls --current --json`.
fn requested(listed: &serde_json::Value, tool: &str) -> Vec<String> {
    listed
        .get(tool)
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.get("requested_version")?.as_str())
        .filter(|version| is_version(version))
        .map(str::to_string)
        .collect()
}

/// The calls for `tools` in a cloud session. `listed` is what the clone's settings ask for and `shipped` what the harness declares. The harness's tools go first, in one
/// call that asks the versions host and reads no settings (`pin::mise::ASK_HOST_ENV`), each with its version: a project's override, else the shipped one. The backend a
/// linter needs is named with it, installed or not, because that call does not see an installed one. Any other tool is installed as outside a cloud session.
fn cloud_calls(tools: &[String], shipped: &[(String, String)], listed: &serde_json::Value) -> Vec<Call> {
    let declared = |name: &str| shipped.iter().find(|(tool, _)| tool == name);
    let mut wanted: BTreeSet<&str> = tools.iter().map(String::as_str).collect();
    let backends: Vec<&str> = LINTERS
        .iter()
        .filter(|row| wanted.contains(row.tool))
        .flat_map(|row| row.requires.iter().copied())
        .collect();
    wanted.extend(backends);
    let mut asked = vec!["install".to_string()];
    let mut others = vec!["install".to_string()];
    for tool in wanted {
        let Some((_, shipped_version)) = declared(tool) else {
            others.push(tool.to_string());
            continue;
        };
        let mut versions = requested(listed, tool);
        if versions.is_empty() {
            versions.push(shipped_version.clone());
        }
        asked.extend(versions.iter().map(|version| format!("{tool}@{version}")));
    }
    [
        Call {
            args: asked,
            env: &pin::mise::ASK_HOST_ENV,
        },
        Call { args: others, env: &[] },
    ]
    .into_iter()
    .filter(|call| call.args.len() > 1)
    .collect()
}

/// The calls that install `tools` in this session.
pub(super) fn install_calls(root: &Path, mise: &Path, tools: &[String]) -> Vec<Call> {
    if !pin::mise::in_cloud_session() {
        let mut args = vec!["install".to_string()];
        args.extend(tools.iter().cloned());
        return vec![Call { args, env: &[] }];
    }
    cloud_calls(tools, &shipped_tools(), &listed_versions(root, mise))
}

/// What the clone's settings ask for (`mise ls --current --json`). Offline: nothing is asked, so no name leaves the machine.
/// Settings mise cannot read give no answer, and the shipped versions are used.
fn listed_versions(root: &Path, mise: &Path) -> serde_json::Value {
    process::timed::run_with_env(
        mise,
        &["ls", "--current", "--json"],
        root,
        RUN_TIMEOUT,
        &[("MISE_OFFLINE", "1")],
    )
    .ok()
    .and_then(|done| serde_json::from_str(&done.stdout).ok())
    .unwrap_or_default()
}

/// The command that installs the tools (the one line shown in the guidance). It takes tool names. A caller that has only linter names
/// passes them through `install_targets` first (the callees and backend binary are listed together).
pub fn install_hint(tools: &[String]) -> String {
    let (command, note) = install_command(tools);
    command + &note
}

/// `install_hint` in two parts: the command, and the note that follows it (empty but in a cloud session). A caller that joins the
/// command with others puts the note after them all.
pub fn install_command(tools: &[String]) -> (String, String) {
    command_of(tools, pin::mise::in_cloud_session(), || {
        pin::exe::which("mise").map_or_default(|mise| listed_versions(config::repo_root::root(), &mise))
    })
}

/// `install_command` for a session of the kind `cloud` says. In a cloud session the command is the one the session start itself
/// runs (`cloud_calls`), written for a shell: the tools the harness declares are asked at the versions host by name, and the
/// others are installed as the agent's shell does (the host off), which the note says may not work.
fn command_of(tools: &[String], cloud: bool, listed: impl FnOnce() -> serde_json::Value) -> (String, String) {
    let names: BTreeSet<String> = tools.iter().cloned().collect();
    if names.is_empty() {
        return (String::new(), String::new());
    }
    let names: Vec<String> = names.into_iter().collect();
    if !cloud {
        return (format!("mise install {}", names.join(" ")), String::new());
    }
    let calls = cloud_calls(&names, &shipped_tools(), &listed());
    let commands: Vec<String> = calls
        .iter()
        .map(|call| {
            let env = pin::mise::ask_host_prefix(!call.env.is_empty());
            format!("{env}mise {}", call.args.join(" "))
        })
        .collect();
    let others: Vec<&str> = calls
        .iter()
        .filter(|call| call.env.is_empty())
        .flat_map(|call| call.args.iter().skip(1).map(String::as_str))
        .collect();
    let note = if others.is_empty() {
        String::new()
    } else {
        msg!(
            "languages.install_cloud_note",
            "（クラウドのセッションでは {tools} のインストールは失敗することがある。ツールの名前を mise-versions.jdx.dev に送るかどうかはユーザが決める。https://github.com/Vaduz/agents-harness/blob/main/docs/install.md）",
            tools = others.join(" ")
        )
    };
    (commands.join(" && "), note)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::languages::tools::install_targets;

    fn shapes(calls: &[Call]) -> Vec<(String, bool)> {
        calls
            .iter()
            .map(|call| (call.args.join(" "), call.env == pin::mise::ASK_HOST_ENV))
            .collect()
    }

    // Passing examples: the harness's tools are asked at the versions host, each with a version (a project's override, else the shipped one), with the backend of a
    // linter. Failing examples: a name only the repository declares is never in a call that asks the host, and a value that is not a version does not go into one.
    #[test]
    fn a_cloud_session_asks_the_host_about_the_shipped_names_only() {
        let shipped: Vec<(String, String)> = [("ruff", "0.17"), ("uv", "0.14"), ("yamllint", "1.38")]
            .map(|(name, version)| (name.to_string(), version.to_string()))
            .to_vec();
        let listed = serde_json::json!({
            "ruff": [{"requested_version": "0.10"}],
            "uv": [{"requested_version": "path:/somewhere"}],
            "github:myorg/secret": [{"requested_version": "1"}],
        });
        let tools = ["yamllint", "ruff", "github:myorg/secret"].map(str::to_string);
        assert_eq!(
            shapes(&cloud_calls(&tools, &shipped, &listed)),
            [
                ("install ruff@0.10 uv@0.14 yamllint@1.38".to_string(), true),
                ("install github:myorg/secret".to_string(), false),
            ]
        );
        assert_eq!(
            shapes(&cloud_calls(&["github:myorg/secret".to_string()], &shipped, &listed)),
            [("install github:myorg/secret".to_string(), false)]
        );
        assert!(cloud_calls(&[], &shipped, &listed).is_empty());
    }

    // The bundled declaration has every tool a linter installs, with a version.
    #[test]
    fn every_linter_tool_is_in_the_shipped_declaration() {
        let shipped = shipped_tools();
        for name in install_targets(&LINTERS.iter().map(|row| row.name.to_string()).collect::<Vec<_>>()) {
            assert!(
                shipped
                    .iter()
                    .any(|(tool, version)| *tool == name && is_version(version)),
                "{name} has no version in src/agents_harness/harness-tools.toml"
            );
        }
    }

    // Passing example: outside a cloud session the printed command names the tools only. Failing example for a cloud session:
    // that command cannot fetch them there, so the shipped tools are asked at the versions host by name and version, with no
    // settings read, and a tool the harness does not ship is never in that call and gets the note.
    #[test]
    fn the_printed_command_fits_the_kind_of_session() {
        let tools = ["yamllint".to_string(), "secret".to_string()];
        let listed =
            || serde_json::json!({"secret": [{"requested_version": "1"}], "yamllint": [{"requested_version": "1.2"}]});
        assert_eq!(
            command_of(&tools, false, listed),
            ("mise install secret yamllint".to_string(), String::new())
        );
        let (command, note) = command_of(&tools, true, listed);
        let uv = &shipped_tools()
            .into_iter()
            .find(|(name, _)| name == "uv")
            .expect("uv")
            .1;
        assert_eq!(
            command,
            format!(
                "MISE_USE_VERSIONS_HOST=true MISE_NO_CONFIG=1 mise install uv@{uv} yamllint@1.2 && mise install secret"
            )
        );
        assert!(note.contains("secret") && !note.contains("yamllint"), "{note}");
        // Sorted, and each name once.
        let twice = ["b", "a", "a"].map(str::to_string);
        assert_eq!(command_of(&twice, false, listed).0, "mise install a b");
        // A shipped tool alone has no note, and no tools means no command.
        assert_eq!(command_of(&tools[..1], true, listed).1, "");
        assert_eq!(command_of(&[], true, listed), (String::new(), String::new()));
    }
}
