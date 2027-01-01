//! Resolving and installing the tools the linters and the coverage measurement run: the binary mise resolves, the tools that
//! need a reinstall, the PATH the checks run with, and the install itself (→
//! src/agents_harness/docs/languages.md#拡張子ごとの-linter).

use std::collections::BTreeSet;
use std::env;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Instant;

use regex::Regex;

use super::RUN_TIMEOUT;
use super::linters::{LINTERS, linter};
use crate::{data, msg, pin, process, pytext};

/// The time to wait for installing tools (seconds).
pub const INSTALL_TIMEOUT: u64 = 540;

/// The binary that mise resolves. Empty if absent. It does not fall back to PATH.
///
/// `mise which` does not install (if not installed, it exits non-zero. Measured: mise 2026.8.10). The decision "is a reinstall needed" looks
/// only at this. If whether it is on PATH were mixed in, a tool preinstalled on the machine would run as it is, and the declared version would not be used.
/// mise is looked up only from PATH (different from how the pin is searched for).
pub fn mise_binary(root: &Path, tool: &str) -> String {
    let Some(mise) = pin::exe::which("mise") else {
        return String::new();
    };
    match process::timed::run_with_timeout(&mise, &["which", tool], root, RUN_TIMEOUT) {
        Some(done) if done.success() => done.stdout.trim().to_string(),
        _ => String::new(),
    }
}

/// Returns the tool binary as (path, from where). (empty, empty) if absent.
///
/// mise is looked at first. If PATH were looked at first, a different version would run on each machine. It is declared in the harness's mise settings in order to pin the version,
/// so that binary takes priority.
pub fn resolve(root: &Path, tool: &str) -> (String, &'static str) {
    let found = mise_binary(root, tool);
    if !found.is_empty() {
        return (found, "mise");
    }
    match pin::exe::which(tool) {
        Some(found) => (found.to_string_lossy().to_string(), "PATH"),
        None => (String::new(), ""),
    }
}

/// The names of the tools that need to be reinstalled. Needed even if on PATH, when not in mise.
///
/// What is counted is tool names, not linter names. The linter itself, the backend binary, and the callees are looked at together (`install_targets`).
/// The purpose is to use the declared version, so the decision is made only by whether it is in mise. If being on PATH were counted as "sufficient", the version
/// preinstalled on the machine would run as it is, and findings would differ between local and CI (the measurement is in
/// docs/decisions/languages.md#linter-のツールは-mise-にあるかで判定して入れ呼び先も宣言したバージョンにする). On a machine without mise, it returns empty. Nothing can be installed, so
/// it is "nothing is needed" and it runs with the PATH version.
pub fn missing_tools(root: &Path, names: &[String]) -> Vec<String> {
    if pin::exe::which("mise").is_none() {
        return Vec::new();
    }
    install_targets(names)
        .into_iter()
        .filter(|tool| mise_binary(root, tool).is_empty())
        .collect()
}

/// Resolves the other tools that the linter calls from PATH. Returns (path of the binary, names that could not be resolved).
///
/// If the callees are not taken care of, pinning the version of each tool loses half its point. On a machine without a callee, that check silently drops out,
/// so the names that could not be resolved are returned and the caller is made to report them.
pub fn linked_tools(root: &Path, name: &str) -> (Vec<String>, Vec<String>) {
    let mut found = Vec::new();
    let mut missing = Vec::new();
    for tool in linter(name).map_or(&[][..], |spec| spec.uses) {
        let (binary, _) = resolve(root, tool);
        if binary.is_empty() {
            missing.push(tool.to_string());
        } else {
            found.push(binary);
        }
    }
    (found, missing)
}

/// A PATH with only the directories of the given binaries placed at the head.
///
/// mise's shims are not added. Adding them would make even the project's tools visible, and the environment of the checks the harness starts would
/// change with that repository's settings. What is placed in front is only the directories of the binaries resolved here.
pub fn path_with(binaries: &[String], base: &str) -> String {
    let base = if base.is_empty() {
        env::var("PATH").unwrap_or_default()
    } else {
        base.to_string()
    };
    let mut dirs: Vec<String> = Vec::new();
    for binary in binaries {
        let parent = Path::new(binary).parent().map_or_default(PathBuf::from);
        let directory = if parent.as_os_str().is_empty() {
            ".".to_string()
        } else {
            parent.to_string_lossy().to_string()
        };
        if !dirs.contains(&directory) {
            dirs.push(directory);
        }
    }
    if dirs.is_empty() {
        return base;
    }
    dirs.push(base);
    dirs.join(":")
}

/// The names of the tools to install. Returns the linter itself, the backend binary, and the callees together (sorted, with duplicates removed).
///
/// If all 3 are not installed, that linter runs but part of the check does not take effect. Without the backend binary (`requires`), the tool itself
/// is not installed, and without the callee (`uses`), only the callee's check silently drops out. Even in a clone with no `.sh` at all, if actionlint is active,
/// shellcheck is a target to install (→ src/agents_harness/docs/languages.md#linter-が呼ぶツールのバージョン). It only
/// increases the names listed and does not turn into a bare `mise install` (so that tools written in the project's settings are not installed too).
pub fn install_targets(names: &[String]) -> Vec<String> {
    let mut tools = BTreeSet::new();
    for spec in names.iter().filter_map(|name| linter(name)) {
        tools.insert(spec.tool.to_string());
        tools.extend(spec.requires.iter().map(std::string::ToString::to_string));
        tools.extend(spec.uses.iter().map(std::string::ToString::to_string));
    }
    tools.into_iter().collect()
}

/// The command that installs the tools (the one line shown in the guidance). It takes tool names. A caller that has only linter names
/// passes them through `install_targets` first (the callees and backend binary are listed together).
pub fn install_hint(tools: &[String]) -> String {
    let names: BTreeSet<&String> = tools.iter().collect();
    if names.is_empty() {
        return String::new();
    }
    format!(
        "mise install {}",
        names.into_iter().cloned().collect::<Vec<_>>().join(" ")
    )
}

/// What a tool answered when asked its version: it started, it failed (the sentence says how), or it was cut off (that is not a
/// fault of the tool).
#[derive(Debug, PartialEq, Eq)]
pub enum Answer {
    Works,
    Fails(String),
    CutOff,
}

/// The answer of `program args` started in `root` within `seconds`. `tool` names the tool in the sentences. `cannot_start` makes
/// the sentence for a program that cannot be started from `tool` and the error: it is the caller's, whose English differs.
pub fn ask_version(
    program: &Path,
    args: &[&str],
    root: &Path,
    seconds: u64,
    tool: &str,
    cannot_start: fn(&str, &std::io::Error) -> String,
) -> Answer {
    match process::timed::run(program, args, root, seconds) {
        Ok(done) if done.success() => Answer::Works,
        Ok(done) => Answer::Fails(msg!(
            "languages.probe_failed",
            "{tool} のバージョンを表示するコマンドが、終了コード {code} で終わった（ツールが壊れている）。ツールを入れ直す: {output}",
            tool = tool,
            code = done.code.map_or("signal".to_string(), |code| code.to_string()),
            output = done.stderr.trim().chars().take(200).collect::<String>()
        )),
        Err(process::Failure::Timeout) => Answer::CutOff,
        Err(process::Failure::Spawn(err)) => Answer::Fails(cannot_start(tool, &err)),
    }
}

fn ansi() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\x1b\[[0-9;]*m").unwrap())
}

/// One line giving the reason an install failed. Returns the first ERROR line, not the last line. The last line tends to be guidance such as
/// "run with --verbose", and what happened does not remain (measured: when CI failed because the pipx backend binary was missing, the reason line was swallowed by the guidance).
/// Terminal coloring (mixed into the installer's output) is dropped, because mixed into the reason line it cannot be read.
fn failure_reason(done: &process::Done) -> String {
    let text = if done.stderr.is_empty() {
        &done.stdout
    } else {
        &done.stderr
    };
    let lines: Vec<String> = pytext::splitlines(text)
        .into_iter()
        .filter(|line| !line.trim().is_empty())
        .map(|line| ansi().replace_all(line, "").trim().to_string())
        .collect();
    let Some(last) = lines.last() else {
        return format!("exit {}", done.code.map_or("None".to_string(), |code| code.to_string()));
    };
    lines
        .iter()
        .find(|line| line.contains("ERROR") || line.contains("error"))
        .unwrap_or(last)
        .clone()
}

/// The line for tools that could not be installed, with the reason and the command to run by hand. In a cloud session it names the
/// hosts to allow and no command: a plain `mise install` there asks the versions host about every tool the settings declare.
fn install_failed(why: impl std::fmt::Display, tools: &[String], cloud: bool) -> String {
    if cloud {
        return msg!(
            "languages.install_failed_cloud",
            "ツールをインストールできなかった（{why}）。クラウドのセッションでは、ネットワークの設定で {hosts} を許可して、新しいセッションを開始する（開始時にもう一度インストールする）",
            why = why,
            hosts = pin::mise::CLOUD_HOSTS.join(", ")
        );
    }
    msg!(
        "languages.install_failed",
        "ツールをインストールできなかった（{why}）。手動でインストールする: {install}",
        why = why,
        install = install_hint(tools)
    )
}

/// The line for an install that did not end in time, with the command to run by hand (in a cloud session, as `install_failed`).
fn install_timed_out(seconds: u64, tools: &[String], cloud: bool) -> String {
    if cloud {
        return msg!(
            "languages.install_timeout_cloud",
            "ツールのインストールが {seconds} 秒で終わらなかった。クラウドのセッションでは、ネットワークの設定で {hosts} を許可して、新しいセッションを開始する（開始時にもう一度インストールする）",
            seconds = seconds,
            hosts = pin::mise::CLOUD_HOSTS.join(", ")
        );
    }
    msg!(
        "languages.install_timeout",
        "ツールのインストールが {seconds} 秒で終わらなかった。手動でインストールする: {install}",
        seconds = seconds,
        install = install_hint(tools)
    )
}

/// One `mise install`: its arguments and the environment added for it.
struct Call {
    args: Vec<String>,
    env: &'static [(&'static str, &'static str)],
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
fn install_calls(root: &Path, mise: &Path, tools: &[String]) -> Vec<Call> {
    if !pin::mise::in_cloud_session() {
        let mut args = vec!["install".to_string()];
        args.extend(tools.iter().cloned());
        return vec![Call { args, env: &[] }];
    }
    // Offline: nothing is asked, so no name leaves the machine. Settings mise cannot read give no answer, and the shipped versions are used.
    let listed = process::timed::run_with_env(
        mise,
        &["ls", "--current", "--json"],
        root,
        RUN_TIMEOUT,
        &[("MISE_OFFLINE", "1")],
    )
    .ok()
    .and_then(|done| serde_json::from_str(&done.stdout).ok())
    .unwrap_or_default();
    cloud_calls(tools, &shipped_tools(), &listed)
}

/// Installs the given tools. Returns (whether installed, one line to return to people). It takes tool names.
///
/// A bare `mise install` is not used. The names are listed when installing (otherwise even the tools written in the project's `.config/mise.toml`
/// would be installed). No version is passed either. The declaration side decides the version, and attaching `@<version>` would trample the harness's declaration when the project has
/// overridden it. If mise is absent, it does nothing (the tools are on the "use if present" side, and a machine that cannot install them is not blocked).
pub fn install(root: &Path, tools: &[String], timeout: u64) -> (bool, String) {
    let tools: Vec<String> = tools.iter().cloned().collect::<BTreeSet<_>>().into_iter().collect();
    let Some(mise) = pin::exe::which("mise").filter(|_| !tools.is_empty()) else {
        return (false, String::new());
    };
    let started = Instant::now();
    let cloud = pin::mise::in_cloud_session();
    let mut failed = None;
    // A call that fails does not stop the next one. The first failure is the one reported.
    for call in install_calls(root, &mise, &tools) {
        let args: Vec<&str> = call.args.iter().map(String::as_str).collect();
        let left = timeout.saturating_sub(started.elapsed().as_secs()).max(1);
        let why = match process::timed::run_grouped_with_env(&mise, &args, root, left, call.env) {
            Err(process::Failure::Timeout) => install_timed_out(timeout, &tools, cloud),
            Err(process::Failure::Spawn(err)) => install_failed(err, &tools, cloud),
            Ok(done) if done.success() => continue,
            Ok(done) => install_failed(failure_reason(&done), &tools, cloud),
        };
        failed.get_or_insert(why);
    }
    match failed {
        Some(why) => (false, why),
        None => (
            true,
            msg!(
                "languages.installed",
                "linter のツールをインストールした: {tools}",
                tools = tools.join(" ")
            ),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn done(stdout: &str, stderr: &str, code: i32) -> process::Done {
        process::Done {
            code: Some(code),
            stdout: stdout.to_string(),
            stderr: stderr.to_string(),
        }
    }

    // Passing example: a program that exits 0 works. Failing examples: a program that exits with another code (the code and its
    // standard error are in the sentence), one that cannot be started (the caller's sentence) and one that does not end in time.
    #[test]
    fn ask_version_tells_a_tool_that_starts_from_one_that_does_not() {
        fn cannot_start(tool: &str, _: &std::io::Error) -> String {
            format!("no {tool}")
        }
        let ask = |program: &str, script: &str, seconds| {
            ask_version(
                Path::new(program),
                &["-c", script],
                Path::new("/"),
                seconds,
                "tool",
                cannot_start,
            )
        };
        assert_eq!(ask("/bin/sh", "exit 0", 30), Answer::Works);
        let Answer::Fails(sentence) = ask("/bin/sh", "echo broken >&2; exit 3", 30) else {
            panic!("a failure is a sentence")
        };
        assert!(
            sentence.contains("tool") && sentence.contains('3') && sentence.contains("broken"),
            "{sentence}"
        );
        assert_eq!(ask("/no/such/program", "", 30), Answer::Fails("no tool".to_string()));
        assert_eq!(ask("/bin/sh", "sleep 30", 1), Answer::CutOff);
    }

    fn shapes(calls: &[Call]) -> Vec<(String, bool)> {
        calls
            .iter()
            .map(|call| (call.args.join(" "), call.env == pin::mise::ASK_HOST_ENV))
            .collect()
    }

    // Passing example: outside a cloud session both lines give the command to run by hand and no host. Failing example: in a cloud
    // session they name every host to allow and give no `mise install`, which would send every declared name.
    #[test]
    fn a_failed_install_in_a_cloud_session_gives_the_hosts_and_no_command() {
        let tools = ["ruff".to_string()];
        for cloud in [true, false] {
            for line in [
                install_failed("why", &tools, cloud),
                install_timed_out(5, &tools, cloud),
            ] {
                assert_eq!(line.contains("mise install ruff"), !cloud, "{line}");
                for host in pin::mise::CLOUD_HOSTS {
                    assert_eq!(line.contains(host), cloud, "{host}: {line}");
                }
            }
        }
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

    #[test]
    fn install_targets_include_requires_and_uses() {
        let names = vec!["actionlint".to_string(), "yamllint".to_string()];
        assert_eq!(
            install_targets(&names),
            vec!["actionlint", "shellcheck", "uv", "yamllint"]
        );
        assert_eq!(
            install_hint(&["b".to_string(), "a".to_string(), "a".to_string()]),
            "mise install a b"
        );
        assert_eq!(install_hint(&[]), "");
    }

    #[test]
    fn failure_reason_prefers_the_first_error_line() {
        let out = done(
            "",
            "\x1b[31mmise ERROR\x1b[0m pipx is required\nrun with --verbose\n",
            1,
        );
        assert_eq!(failure_reason(&out), "mise ERROR pipx is required");
        assert_eq!(failure_reason(&done("one\ntwo\n", "", 1)), "two");
        assert_eq!(failure_reason(&done("", "", 3)), "exit 3");
    }

    #[test]
    fn path_with_puts_binary_dirs_first() {
        let binaries = vec!["/a/bin/x".to_string(), "/a/bin/y".to_string(), "z".to_string()];
        assert_eq!(path_with(&binaries, "/usr/bin"), "/a/bin:.:/usr/bin");
        assert_eq!(path_with(&[], "/usr/bin"), "/usr/bin");
    }

    #[test]
    fn the_install_failure_names_the_reason_and_the_command_to_run_by_hand() {
        // Passing example: the reason and the command appear in the line. Failing example: a different reason does not.
        let tools = vec!["ruff".to_string(), "taplo".to_string()];
        let text = install_failed("pipx is required", &tools, false);
        assert!(text.contains("pipx is required"), "{text}");
        assert!(text.contains(&install_hint(&tools)), "{text}");
        assert!(!text.contains("timed out"), "{text}");
    }

    #[test]
    fn the_install_timeout_names_the_limit_and_the_command_to_run_by_hand() {
        // Passing example: the limit and the command appear in the line. Failing example: it is not the line of a failed install.
        let tools = vec!["ruff".to_string()];
        let text = install_timed_out(7, &tools, false);
        assert!(text.contains('7') && text.contains(&install_hint(&tools)), "{text}");
        assert_ne!(text, install_failed("7", &tools, false));
    }
}
