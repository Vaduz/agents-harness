//! Starting mise, and looking up and installing the pinned version with it.

use std::env;
use std::path::{Path, PathBuf};

use crate::data;
use crate::msg;
use crate::process::Done;
use crate::process::timed::{run_with_env, run_with_timeout};

use super::TOOL;
use super::exe::{is_executable, place_executable, which};
use super::files::{has_conflict_mark, read_version};
use super::version::tag_form;

/// The locations searched when mise is not on PATH (the same order as the bootstrap).
const MISE_PLACES: &[&str] = &["~/.local/bin/mise", "/usr/local/bin/mise", "/usr/bin/mise"];
/// The location of the guidance on how to install mise.
pub const MISE_URL: &str = "https://mise.jdx.dev/installing-mise.html";

/// The guidance on how to install mise (in the display language).
pub fn mise_help() -> String {
    msg!("pin.mise_help", "入れ方: {url}", url = MISE_URL)
}
/// The time to wait for mise install (seconds). The fetch uses the network.
pub const INSTALL_TIMEOUT: u64 = 900;
/// The time to wait for `mise latest`, which resolves the latest Release (seconds). If exceeded, the answer is "unknown" (→ docs/decisions/sync.md#バージョンはセッションの開始時に最新の-release-へ自動でバージョンアップし届いたファイルだけを-commit-する).
pub const LATEST_TIMEOUT: u64 = 10;
/// The environment variable and value that stop queries to mise's aggregation host (mise-versions.jdx.dev) (mise's setting use_versions_host → docs/decisions/sync.md#mise-の-versions-host-への問い合わせを止めprivate-の名前を送らない).
const VERSIONS_HOST_ENV: (&str, &str) = ("MISE_USE_VERSIONS_HOST", "false");

/// Whether the value of the environment variable CLAUDE_CODE_REMOTE marks a cloud session (Claude Code on the web).
pub fn is_cloud_session(value: Option<&str>) -> bool {
    value == Some("true")
}

/// Whether this process runs in a cloud session.
pub fn in_cloud_session() -> bool {
    is_cloud_session(env::var("CLAUDE_CODE_REMOTE").ok().as_deref())
}

/// The hosts a cloud session has to allow for the harness and the linter tools to be installed; the default network settings there
/// have none of them (→ docs/distribution.md#クラウドのセッション). The bootstrap names them too, and a test holds the two equal.
pub const CLOUD_HOSTS: [&str; 5] = [
    "mise.run",
    "mise.jdx.dev",
    "mise-versions.jdx.dev",
    "tuf-repo.github.com",
    "tuf-repo-cdn.sigstore.dev",
];

/// The environment of a `mise install` that asks the versions host, for a cloud session: api.github.com answers there only for the repositories attached to the
/// session (→ docs/decisions/sync.md#クラウドのセッションではハーネスが宣言した名前だけを-versions-host-に問い合わせる). Only for a call whose every tool is a name the harness
/// declares, written with its version: no settings are read, because after an install mise resolves every tool of the settings and would send the other names too.
pub const ASK_HOST_ENV: [(&str, &str); 2] = [("MISE_USE_VERSIONS_HOST", "true"), NO_CONFIG_ENV];

/// `ASK_HOST_ENV` as it is written before a command a person runs, in a cloud session; empty outside one. Only for a command
/// that names public tools of the harness with their versions.
pub fn ask_host_prefix(cloud: bool) -> String {
    let mut prefix = String::new();
    for (name, value) in ASK_HOST_ENV.iter().filter(|_| cloud) {
        prefix.extend([*name, "=", *value, " "]);
    }
    prefix
}

/// Puts `VERSIONS_HOST_ENV` in the environment of this process and its children (including mise) (→ docs/decisions/sync.md#mise-の-versions-host-への問い合わせを止めprivate-の名前を送らない).
///
/// A newer mise (measured with 2026.9.17) asks the aggregation host for the repository name and tag (also of a private repository) before installing a github-backend tool.
/// The delivered bootstrap also exports the same variable, but init and sync --to started from the user's global CLI (mise shim)
/// do not go through the bootstrap. Instead of setting it at each place that starts mise, it is set once at the head of the process and inherited by all children (the same scope as
/// the bootstrap's export). It also overwrites a value in the user's environment. Call it only at the head of main (before creating threads).
pub fn keep_versions_host_off() {
    // SAFETY: called once at the head of main, before any other thread is created.
    unsafe { std::env::set_var(VERSIONS_HOST_ENV.0, VERSIONS_HOST_ENV.1) };
}

/// The mise executable. If not on PATH, the fixed locations are looked at in order (the same as the bootstrap). None if absent.
pub fn find_mise() -> Option<PathBuf> {
    if let Some(found) = which("mise") {
        return Some(found);
    }
    let home = env::var_os("HOME").map(PathBuf::from);
    MISE_PLACES.iter().find_map(|place| {
        let path = match place.strip_prefix("~/") {
            Some(rest) => home.as_ref()?.join(rest),
            None => PathBuf::from(place),
        };
        is_executable(&path).then_some(path)
    })
}

/// Starts mise in `root`. None if mise is absent, cannot be started, or times out.
pub fn run_mise(root: &Path, args: &[&str], timeout: u64) -> Option<Done> {
    run_with_timeout(&find_mise()?, args, root, timeout)
}

/// The reason for a mise failure (the first line of `mise ERROR` in stderr, or the last non-empty line).
pub fn last_line(done: &Done) -> String {
    let lines: Vec<&str> = crate::pytext::splitlines(&done.stderr)
        .into_iter()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    let found = lines
        .iter()
        .find(|line| line.starts_with("mise ERROR"))
        .or(lines.last());
    match found {
        Some(line) => (*line).to_string(),
        None => msg!(
            "pin.exit_code",
            "終了コード {code}",
            code = done.code.map_or("None".to_string(), |code| code.to_string())
        ),
    }
}

/// `run_mise`, with the last resort of the delivered bootstrap: when the call failed, the pin file has a conflict mark and
/// `spec` names a version, call again without reading the clone's mise settings. mise cannot parse such a conf.d and fails
/// even with a version named, and `sync --to`, which writes the file anew, asks for the location before it writes (→
/// docs/decisions/sync.md#固定のファイルに衝突の印が在っても-bootstrap-は固定したバージョンを起動しguard-は止める規則のまま動く).
/// The answer of the second call is returned, since the first one only says that the file cannot be read.
fn run_pinned(root: &Path, command: &[&str], spec: &str, timeout: u64) -> Option<Done> {
    let args: Vec<&str> = command.iter().copied().chain([spec]).collect();
    let done = run_mise(root, &args, timeout)?;
    if done.success() || !spec.contains('@') || !has_conflict_mark(root) {
        return Some(done);
    }
    run_with_env(&find_mise()?, &args, root, timeout, &[NO_CONFIG_ENV]).ok()
}

/// The environment variable and value that keep mise from reading any settings file.
const NO_CONFIG_ENV: (&str, &str) = ("MISE_NO_CONFIG", "1");

/// How to write the tool passed to mise (the conf.d version if no version is attached).
pub fn spec(version: &str) -> String {
    if version.is_empty() {
        TOOL.to_string()
    } else {
        format!("{TOOL}@{version}")
    }
}

/// How to write the tool passed to mise in the clone `root`. If `version` is empty, the pinned version of conf.d is attached.
///
/// `mise where` and `mise install` without a version resolve the versions of the whole toolset of that clone, and if the declared tool is not installed and the version is not fully
/// pinned, they go out to resolve the version (→ docs/distribution.md#bootstrap, and for the bootstrap → docs/decisions/sync.md#bootstrap-は-confd-の固定のバージョンを-mise-where-に渡す). As with the delivered bootstrap,
/// no version is attached when conf.d is absent, has no line for that tool, or the value is empty or whitespace, or contains a quote or backslash (mise resolves it
/// from the clone's settings). The bootstrap reads only the one-line form that init and sync write, but this also uses the table and array forms that `read_version` reads (they resolve to the same
/// version).
fn spec_in(root: &Path, version: &str) -> String {
    if !version.is_empty() {
        return spec(version);
    }
    let pinned = read_version(root).unwrap_or_default();
    if pinned.chars().any(|c| c.is_whitespace() || c == '"' || c == '\\') {
        return spec("");
    }
    spec(&pinned)
}

/// The location of the pinned version (the given version if `version` is passed). Returns Ok(location) or Err(reason it cannot be looked up). If no version is passed,
/// the conf.d version is specified explicitly when looking up (`spec_in`).
pub fn where_place(root: &Path, version: &str) -> Result<PathBuf, String> {
    let Some(done) = run_pinned(root, &["where"], &spec_in(root, version), 60) else {
        return Err(msg!("pin.no_mise_help", "mise が無い（{help}）", help = mise_help()));
    };
    let place = done
        .stdout
        .lines()
        .map(str::trim)
        .rfind(|line| !line.is_empty())
        .map(PathBuf::from);
    match place {
        Some(place) if done.success() => Ok(place),
        _ => Err(last_line(&done)),
    }
}

/// Installs the pinned version (the given version if `version` is passed) with mise. Returns Ok(()) or Err(reason it is not installed). If no version is passed,
/// the conf.d version is specified explicitly when installing (`spec_in`. It looks at the same version as `where_place`).
pub fn install(root: &Path, version: &str) -> Result<(), String> {
    install_with(root, version, &[])
}

/// `install` with `flags` put before the tool.
fn install_with(root: &Path, version: &str, flags: &[&str]) -> Result<(), String> {
    let spec = spec_in(root, version);
    let command: Vec<&str> = ["install"].iter().chain(flags).copied().collect();
    // In a cloud session the harness (a public name) is asked at the versions host. Without a version the host stays off: mise would need the settings to resolve one.
    let done = if in_cloud_session() && spec.contains('@') {
        let args: Vec<&str> = command.iter().copied().chain([spec.as_str()]).collect();
        find_mise().and_then(|mise| run_with_env(&mise, &args, root, INSTALL_TIMEOUT, &ASK_HOST_ENV).ok())
    } else {
        run_pinned(root, &command, &spec, INSTALL_TIMEOUT)
    };
    let Some(done) = done else {
        return Err(msg!(
            "pin.mise_unavailable",
            "mise が無いか起動できない（{help}）",
            help = mise_help()
        ));
    };
    if done.success() { Ok(()) } else { Err(last_line(&done)) }
}

/// Installs the pinned version (the given version if `version` is passed) with mise if it is not installed. Returns Ok(()) or Err(reason it is not installed).
///
/// It first checks whether it is installed (`mise where` returns a location and the harness directly under it can be started), and if installed does not
/// call mise install (→ docs/decisions/sync.md#mise-に置き場が在るときは-mise-install-を呼ばない). With the github backend, for a pin with a v, even if an installed location (named without the v)
/// exists, mise install goes to fetch, and on a machine without a network it exits with 1 (measured with mise 2026.8.10).
///
/// A location without an executable harness is installed again with `--force`, as the bootstrap does for `install`: mise counts it as installed, so a
/// plain install exits with 0 and changes nothing (measured with mise 2026.10.17).
pub fn ensure_installed(root: &Path, version: &str) -> Result<(), String> {
    match where_place(root, version) {
        Ok(place) if is_executable(&place_executable(&place)) => Ok(()),
        Ok(_) => install_with(root, version, &["--force"]),
        Err(_) => install(root, version),
    }
}

/// The version of the latest Release (`mise latest` with an upper limit of `LATEST_TIMEOUT` seconds). Returns Ok(version) or Err(reason it is unknown).
/// mise answers without the leading v, so it is returned in the tag name form via `tag_form`. A new Release hidden by the user's mise
/// minimum_release_age is not answered (the automatic upgrade does not upgrade while it is hidden).
pub fn latest(root: &Path) -> Result<String, String> {
    latest_with(root, &[])
}

/// The environment variable and value that remove mise's age filter (minimum_release_age) (measured 2026-10-04, mise 2026.8.10:
/// in a clone where 3 Releases within 24 hours of publication were hidden, `mise latest` answered 1.0.2, and with this value it answered 1.2.0 → docs/decisions/doctor.md#t13-は-minimum_release_age-で隠れたバージョンを別に問い合わせる).
const NO_RELEASE_AGE_ENV: (&str, &str) = ("MISE_MINIMUM_RELEASE_AGE", "0");

/// The latest, including new Releases hidden by minimum_release_age (starts `mise latest` with `NO_RELEASE_AGE_ENV` attached). The form of the return is the same as
/// `latest`. Only doctor's T13 uses it, to see whether a hidden version exists when the pin looks like the latest.
/// The automatic upgrade does not use it.
pub fn latest_including_hidden(root: &Path) -> Result<String, String> {
    latest_with(root, &[NO_RELEASE_AGE_ENV])
}

/// Starts `mise latest` with `env` added and returns the answer in the tag name form.
fn latest_with(root: &Path, env: &[(&str, &str)]) -> Result<String, String> {
    let Some(done) =
        find_mise().and_then(|mise| run_with_env(&mise, &["latest", TOOL], root, LATEST_TIMEOUT, env).ok())
    else {
        return Err(msg!("pin.latest_no_answer", "mise が無いか、時間内に答えなかった"));
    };
    if !done.success() {
        return Err(last_line(&done));
    }
    match done.stdout.trim().lines().last().map(str::trim) {
        Some(found) if !found.is_empty() => Ok(tag_form(found)),
        _ => Err(msg!(
            "pin.no_release",
            "Release が無いか、どれも minimum_release_age より新しくて隠れている"
        )),
    }
}

/// The bin locations of the tools in the clone that have a harness executable (Guard B). Returns Ok(list of locations) or Err(reason it cannot be looked up).
pub fn providers(root: &Path) -> Result<Vec<PathBuf>, String> {
    let Some(done) = run_mise(root, &["bin-paths"], 60) else {
        return Err(msg!("pin.no_mise", "mise が無い"));
    };
    if !done.success() {
        return Err(last_line(&done));
    }
    Ok(done
        .stdout
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(PathBuf::from)
        .filter(|path| path.join(data::EXECUTABLE).exists())
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cloud_session_is_the_value_true_only() {
        // Failing examples: unset and other values are not a cloud session.
        for value in [None, Some(""), Some("false"), Some("0"), Some("1")] {
            assert!(!is_cloud_session(value), "read {value:?} as a cloud session");
        }
        // Passing example: the value that Claude Code on the web sets.
        assert!(is_cloud_session(Some("true")));
    }

    // The bootstrap cannot read `CLOUD_HOSTS`, so its two notices hold their own copy of the list: the same names, in the same order.
    #[test]
    fn the_bootstrap_names_the_same_hosts_to_allow() {
        let bootstrap = crate::data::text("bin/bootstrap").expect("the shipped bootstrap");
        let (last, rest) = CLOUD_HOSTS.split_last().expect("hosts");
        for notice in [
            format!(
                "also has to allow {} and {last} in its network settings",
                rest.join(", ")
            ),
            format!("ネットワークの設定で {} も許可する", CLOUD_HOSTS.join("・")),
        ] {
            assert!(bootstrap.contains(&notice), "the bootstrap does not say: {notice}");
        }
    }
}
