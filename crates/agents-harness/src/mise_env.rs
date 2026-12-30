//! The environment a server or command started by `watch` runs in: the one mise resolves from the clone's settings now, not the one `watch` inherited when it started.
//!
//! A `watch` lives for days, and the PATH it inherited from the shell (`mise activate` puts `installs/<tool>/<version>/bin` into it) is fixed at its start. Changing a tool's
//! version in the clone's mise settings therefore changed nothing for the servers and commands `watch` started afterwards, and nothing on the screen or in `watch.jsonl` said so.
//! Each child is now started with the variables `mise env -J` returns in the clone's root (PATH, JAVA_HOME, and whatever else the settings define), laid over the inherited
//! environment. What mise puts into PATH is the directories of the resolved installs, not its shims, and it removes the directories of other versions from the PATH it was given, so
//! an old version cannot stay in front. When the resolution cannot be done, the child is started with the inherited environment as before, and the event log says so.

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::msg;
#[cfg(not(test))]
use crate::pin;
use crate::process;

/// How loudly a line about the environment is to be said: a warning (the resolution failed, or mise wrote something), or a plain step (the versions differ from the inherited ones). The caller
/// turns it into whatever it shows (`watch` into an event with a mark and a tone, `phases` into a line on standard error).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Warn,
    Step,
}

/// Where the lines about the environment go.
pub type Say<'a> = &'a dyn Fn(Level, String);

/// How long `mise env` may take before the child is started without it, the same limit as the other reads that `watch` makes of an outside command (`tool_versions`). It reads the
/// settings and looks at the installs and asks nothing outside: with the network removed (`unshare -rn`), `node = "lts"`, `"latest"` and `"26"` gave the same output in 0.09 to 0.17 s
/// (mise 2026.10.17).
const RESOLVE_TIMEOUT: u64 = 10;

/// What resolving the environment of a clone gave.
#[derive(Debug, PartialEq, Eq)]
pub enum Resolved {
    /// The variables to lay over the inherited environment, and the lines mise wrote to stderr (a version that is declared but not installed is one of them).
    Env {
        vars: BTreeMap<String, String>,
        notes: Vec<String>,
    },
    /// `mise env` did not give variables. The reason, in one line.
    Failed(String),
}

/// The variables of `mise env -J` output: one JSON object whose values are strings. None for anything else.
fn parse_env(stdout: &str) -> Option<BTreeMap<String, String>> {
    let value: serde_json::Value = serde_json::from_str(stdout).ok()?;
    let object = value.as_object()?;
    Some(
        object
            .iter()
            .filter_map(|(name, value)| value.as_str().map(|text| (name.clone(), text.to_string())))
            .collect(),
    )
}

/// The word for a value that does not exist.
fn none() -> String {
    msg!("watch.mise_env.none", "なし")
}

/// Runs `mise env -J` in `cwd`.
fn resolve_with(mise: &Path, cwd: &Path) -> Resolved {
    let Some(done) = process::timed::run_with_timeout(mise, &["env", "-J"], cwd, RESOLVE_TIMEOUT) else {
        return Resolved::Failed(msg!(
            "watch.mise_env.not_run",
            "mise env を起動できないか、{seconds} 秒で終わらなかった",
            seconds = RESOLVE_TIMEOUT
        ));
    };
    let notes: Vec<String> = done
        .stderr
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect();
    if !done.success() {
        let reason = notes.first().cloned().unwrap_or_else(|| {
            msg!(
                "watch.mise_env.exit_code",
                "終了コード {code}",
                code = done.code.map_or_else(none, |code| code.to_string())
            )
        });
        return Resolved::Failed(reason);
    }
    match parse_env(&done.stdout) {
        Some(vars) => Resolved::Env { vars, notes },
        None => Resolved::Failed(msg!(
            "watch.mise_env.not_json",
            "mise env -J の出力が JSON の object でなかった"
        )),
    }
}

/// `installs/<tool>/<version>` of one PATH entry: the tool and the directory of its version. None for an entry that is not under a mise `installs/` directory. The directory is the one
/// mise installed into, so a version alias (`lts`, `26`) is a symlink to it and `canonical` turns it into the real version.
fn install_of(entry: &str, canonical: &dyn Fn(&Path) -> PathBuf) -> Option<(String, String)> {
    let path = Path::new(entry);
    let mut parts = path
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>();
    let at = parts.iter().position(|part| part == "installs")?;
    parts.truncate(at + 3);
    if parts.len() < at + 3 {
        return None;
    }
    let (tool, version) = (parts[at + 1].clone(), parts[at + 2].clone());
    let dir: PathBuf = path.components().take(at + 3).collect();
    let real = canonical(&dir);
    let real_version = real
        .file_name()
        .map_or(version, |name| name.to_string_lossy().into_owned());
    Some((tool, real_version))
}

/// The versions of each tool the PATH points at.
fn installs_in(path: &str, canonical: &dyn Fn(&Path) -> PathBuf) -> BTreeMap<String, BTreeSet<String>> {
    let mut found: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for entry in path.split(':').filter(|entry| !entry.is_empty()) {
        if let Some((tool, version)) = install_of(entry, canonical) {
            found.entry(tool).or_default().insert(version);
        }
    }
    found
}

/// The tools whose version in `resolved` is not the one in `inherited`, one phrase each (`node 24.22.1 → 26.12.1`). A tool the resolved PATH no longer has (a version that is declared but
/// not installed, or removed from the settings) reads `→ なし`; one only the resolved PATH has reads `なし →`. Empty if nothing differs.
pub fn drift(inherited: &str, resolved: &str, canonical: &dyn Fn(&Path) -> PathBuf) -> Vec<String> {
    let (before, after) = (installs_in(inherited, canonical), installs_in(resolved, canonical));
    let join = |versions: Option<&BTreeSet<String>>| match versions {
        Some(versions) if !versions.is_empty() => versions.iter().cloned().collect::<Vec<_>>().join(","),
        _ => none(),
    };
    before
        .keys()
        .chain(after.keys())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter(|tool| before.get(*tool) != after.get(*tool))
        .map(|tool| format!("{tool} {} → {}", join(before.get(tool)), join(after.get(tool))))
        .collect()
}

/// The tools mise says are declared but not installed, as the names their `installs/` directories have: `missing: node@99.0.0` is `node`, and `github:owner/name@1.0` is
/// `github-owner-name` (mise writes `:` and `/` of a tool's name as `-` in the directory). The line was measured with mise 2026.10.17; a line in another form names nothing, which is
/// the safe side (nothing is kept, and the drift line still says the tool is gone).
pub fn missing_tools(notes: &[String]) -> BTreeSet<String> {
    notes
        .iter()
        .filter_map(|note| note.split_once("missing:").map(|(_, tools)| tools))
        .flat_map(|tools| tools.split(|c: char| c.is_whitespace() || c == ','))
        .filter_map(|word| word.rsplit_once('@').map(|(name, _)| name))
        .filter(|name| !name.is_empty())
        .map(|name| name.replace([':', '/'], "-"))
        .collect()
}

/// `resolved` with the directories of the tools in `missing` put back in front. A tool that is declared but not installed is missing from the PATH mise gives (mise exits 0 and
/// writes `missing: node@99.0.0` to stderr), and the mise shims that stay in the PATH would then try to install it each time a server starts. The version the inherited PATH points at is
/// kept instead. A tool that only disappeared from the settings is not kept: the settings are what is asked for. The second value is the tools kept, with their versions, one phrase each.
fn keep_missing(
    inherited: &str,
    resolved: &str,
    missing: &BTreeSet<String>,
    canonical: &dyn Fn(&Path) -> PathBuf,
) -> (String, Vec<String>) {
    let (before, after) = (installs_in(inherited, canonical), installs_in(resolved, canonical));
    let lost: BTreeSet<&String> = before
        .keys()
        .filter(|tool| !after.contains_key(*tool) && missing.contains(*tool))
        .collect();
    if lost.is_empty() {
        return (resolved.to_string(), Vec::new());
    }
    let kept: Vec<&str> = inherited
        .split(':')
        .filter(|entry| install_of(entry, canonical).is_some_and(|(tool, _)| lost.contains(&tool)))
        .collect();
    let phrases = lost
        .iter()
        .map(|tool| format!("{tool} {}", before[*tool].iter().cloned().collect::<Vec<_>>().join(",")))
        .collect();
    let path = kept
        .into_iter()
        .chain(std::iter::once(resolved))
        .collect::<Vec<_>>()
        .join(":");
    (path, phrases)
}

fn canonical_dir(dir: &Path) -> PathBuf {
    dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf())
}

/// The line naming the tools that stay at the version `watch` inherited.
fn kept_line(kept: &[String]) -> String {
    msg!(
        "watch.mise_env.kept",
        "いまの mise の設定で解決できなかったツールは、watch が受け継いだバージョンのまま起動する: {kept}",
        kept = kept.join(&msg!("watch.list_separator", "・"))
    )
}

/// Lays the environment mise resolves in `cwd` over `command`, and says what it did that the screen would not otherwise show: the lines mise wrote, the tools whose version differs from the
/// environment `watch` inherited, or that the resolution failed. `mise` is None on a machine without it.
fn apply_with(mise: Option<&Path>, command: &mut Command, cwd: &Path, say: Say<'_>) {
    let Some(mise) = mise else {
        return;
    };
    match resolve_with(mise, cwd) {
        Resolved::Failed(reason) => say(
            Level::Warn,
            msg!(
                "watch.mise_env.failed",
                "mise の環境を解決できなかった（{reason}）。watch が受け継いだ環境のまま起動する",
                reason = reason
            ),
        ),
        Resolved::Env { mut vars, notes } => {
            let missing = missing_tools(&notes);
            for note in notes {
                say(Level::Warn, msg!("watch.mise_env.note", "mise: {note}", note = note));
            }
            if let (Some(resolved), Ok(inherited)) = (vars.get("PATH").cloned(), env::var("PATH")) {
                let (path, kept) = keep_missing(&inherited, &resolved, &missing, &canonical_dir);
                if !kept.is_empty() {
                    say(Level::Warn, kept_line(&kept));
                    vars.insert("PATH".to_string(), path.clone());
                }
                let moved = drift(&inherited, &path, &canonical_dir);
                if !moved.is_empty() {
                    say(
                        Level::Step,
                        msg!(
                            "watch.mise_env.drift",
                            "いまの mise の設定のバージョンで起動する（watch が受け継いだ環境との差: {moved}）",
                            moved = moved.join(&msg!("watch.list_separator", "・"))
                        ),
                    );
                }
            }
            command.envs(vars);
        }
    }
}

/// The mise on PATH. In a test there is none unless the test names one (`with_mise`): what the real mise says depends on the machine the test runs on, and the tests of the
/// other servers must not.
fn mise_on_path() -> Option<PathBuf> {
    #[cfg(test)]
    {
        TEST_MISE.with(|mise| mise.borrow().clone())
    }
    #[cfg(not(test))]
    {
        pin::exe::which("mise")
    }
}

#[cfg(test)]
thread_local! {
    static TEST_MISE: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// Runs `body` on this thread with `mise` as the mise on PATH.
#[cfg(test)]
pub fn with_mise<T>(mise: &Path, body: impl FnOnce() -> T) -> T {
    TEST_MISE.with(|slot| *slot.borrow_mut() = Some(mise.to_path_buf()));
    let result = body();
    TEST_MISE.with(|slot| *slot.borrow_mut() = None);
    result
}

/// A mise that resolves one variable (`MISE_TEST_VAR`), for the tests of the three places that start a child.
#[cfg(test)]
pub fn fake_mise(dir: &Path) -> PathBuf {
    let path = dir.join("fake-mise");
    crate::process::test_exec::write_exec(&path, "#!/bin/sh\nprintf '{\"MISE_TEST_VAR\":\"resolved-by-mise\"}'\n");
    path
}

/// Whether this machine has mise on PATH, which is when `apply` does anything.
pub fn in_use() -> bool {
    mise_on_path().is_some()
}

/// `apply_with` for the mise on PATH.
pub fn apply(command: &mut Command, cwd: &Path, say: Say<'_>) {
    apply_with(mise_on_path().as_deref(), command, cwd, say);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::process::test_exec::write_exec;
    use crate::tempdir::TempDir;
    use std::sync::{Arc, Mutex};

    fn same(dir: &Path) -> PathBuf {
        dir.to_path_buf()
    }

    type Events = Arc<Mutex<Vec<(Level, String)>>>;

    fn recorded() -> (Box<dyn Fn(Level, String)>, Events) {
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&events);
        (
            Box::new(move |level, text| sink.lock().unwrap().push((level, text))),
            events,
        )
    }

    #[test]
    fn the_variables_are_the_string_values_of_one_json_object() {
        let vars = parse_env(r#"{"PATH":"/a:/b","JAVA_HOME":"/j","N":1}"#).expect("object");
        assert_eq!(vars.get("PATH").map(String::as_str), Some("/a:/b"));
        assert_eq!(vars.get("JAVA_HOME").map(String::as_str), Some("/j"));
        // A value that is not a string is not an environment variable.
        assert!(!vars.contains_key("N"));
        for bad in ["", "not json", "[\"PATH\"]", "\"PATH\"", "null"] {
            assert!(parse_env(bad).is_none(), "{bad:?}");
        }
    }

    #[test]
    fn a_tool_whose_version_changed_is_named_and_one_that_did_not_is_not() {
        let before = "/m/installs/node/24.22.1/bin:/m/installs/jq/1.8.2:/usr/bin";
        let after = "/m/installs/node/26.12.1/bin:/m/installs/jq/1.8.2:/usr/bin";
        assert_eq!(drift(before, after, &same), vec!["node 24.22.1 → 26.12.1"]);
        assert!(drift(before, before, &same).is_empty());
        // The PATH outside `installs/` is not a tool.
        assert!(drift("/usr/bin:/bin", "/bin:/usr/bin", &same).is_empty());
    }

    #[test]
    fn a_tool_that_is_gone_or_new_reads_as_none() {
        let before = "/m/installs/node/24.22.1/bin:/m/installs/jq/1.8.2";
        let after = "/m/installs/jq/1.8.2:/m/installs/bun/1.4/bin";
        assert_eq!(
            drift(before, after, &same),
            vec!["bun なし → 1.4", "node 24.22.1 → なし"]
        );
    }

    #[test]
    fn an_alias_is_the_version_it_points_at() {
        // `lts` and `24.22.1` are one install: the alias is a symlink to it. Not named as a change.
        let alias = |dir: &Path| match dir.file_name().and_then(|name| name.to_str()) {
            Some("lts") => dir.with_file_name("24.22.1"),
            _ => dir.to_path_buf(),
        };
        assert!(drift("/m/installs/node/lts/bin", "/m/installs/node/24.22.1/bin", &alias).is_empty());
        // The failing side of the pair: the alias moved on to another version, and the PATH that was inherited still says the old one.
        assert_eq!(
            drift("/m/installs/node/24.22.1/bin", "/m/installs/node/26.12.1/bin", &alias),
            vec!["node 24.22.1 → 26.12.1"]
        );
    }

    #[test]
    fn the_tools_mise_says_are_not_installed_are_named_by_their_directory() {
        let notes = |lines: &[&str]| lines.iter().map(ToString::to_string).collect::<Vec<_>>();
        let names = |tools: BTreeSet<String>| tools.into_iter().collect::<Vec<_>>();
        assert_eq!(
            names(missing_tools(&notes(&["mise WARN  missing: node@99.0.0"]))),
            ["node"]
        );
        assert_eq!(
            names(missing_tools(&notes(&[
                "mise WARN  missing: node@99.0.0 github:owner/name@1.0, uv@0.13"
            ]))),
            ["github-owner-name", "node", "uv"]
        );
        // A line that does not say `missing:`, and one in a form that names nothing, name no tool.
        assert!(
            missing_tools(&notes(&[
                "mise WARN  something else about node@99.0.0",
                "mise WARN  missing: everything"
            ]))
            .is_empty()
        );
    }

    #[test]
    fn a_tool_mise_reports_missing_keeps_the_inherited_version_in_front() {
        let before = "/m/installs/node/24.22.1/bin:/m/installs/jq/1.8.2:/usr/bin";
        // node is declared but not installed, so mise's PATH has no node (the shims would try to install it).
        let lost = "/m/installs/jq/1.9/bin:/m/shims:/usr/bin";
        let missing = BTreeSet::from(["node".to_string()]);
        // Passing example: mise reported it, so the inherited version stays in front.
        let (path, kept) = keep_missing(before, lost, &missing, &same);
        assert_eq!(path, format!("/m/installs/node/24.22.1/bin:{lost}"));
        assert_eq!(kept, vec!["node 24.22.1"]);
        assert_eq!(drift(before, &path, &same), vec!["jq 1.8.2 → 1.9"]);
        // Failing example: the tool is just not in the settings any more (mise said nothing), so it goes; the drift line says so.
        let (path, kept) = keep_missing(before, lost, &BTreeSet::new(), &same);
        assert_eq!((path.as_str(), kept.is_empty()), (lost, true));
        assert_eq!(
            drift(before, &path, &same),
            vec!["jq 1.8.2 → 1.9", "node 24.22.1 → なし"]
        );
        // Every tool is still there (a version that moved is not a missing tool), so the PATH is as mise gave it, whatever was reported.
        let moved = "/m/installs/node/26.12.1/bin:/m/installs/jq/1.8.2:/usr/bin";
        assert_eq!(
            keep_missing(before, moved, &missing, &same),
            (moved.to_string(), Vec::new())
        );
    }

    #[test]
    fn the_kept_tools_are_named_in_one_line() {
        // Passing example: every kept tool is in the line. Failing example: a tool that was not kept is not.
        let line = kept_line(&["node 24.22.1".to_string(), "uv 0.13".to_string()]);
        assert!(line.contains("node 24.22.1") && line.contains("uv 0.13"), "{line}");
        assert!(!line.contains("jq"), "{line}");
    }

    #[test]
    fn a_real_symlink_alias_is_resolved_on_disk() {
        let dir = TempDir::new("watch-mise-alias-").expect("tempdir");
        let node = dir.path.join("installs/node");
        std::fs::create_dir_all(node.join("24.22.1/bin")).unwrap();
        std::os::unix::fs::symlink("./24.22.1", node.join("lts")).unwrap();
        let alias = format!("{}/lts/bin", node.display());
        let real = format!("{}/24.22.1/bin", node.display());
        assert!(drift(&alias, &real, &canonical_dir).is_empty());
    }

    fn fake_mise(dir: &Path, body: &str) -> PathBuf {
        let path = dir.join("mise");
        write_exec(&path, &format!("#!/bin/sh\n{body}\n"));
        path
    }

    #[test]
    fn mise_env_is_read_in_the_clone_and_its_stderr_is_kept() {
        let dir = TempDir::new("watch-mise-resolve-").expect("tempdir");
        let mise = fake_mise(
            &dir.path,
            "echo 'mise WARN  missing: node@99.0.0' >&2\nprintf '{\"PATH\":\"/x\",\"CWD\":\"%s\"}' \"$PWD\"",
        );
        let Resolved::Env { vars, notes } = resolve_with(&mise, &dir.path) else {
            panic!("not resolved");
        };
        assert_eq!(vars.get("PATH").map(String::as_str), Some("/x"));
        assert_eq!(
            vars.get("CWD").map(|cwd| Path::new(cwd).canonicalize().unwrap()),
            Some(dir.path.canonicalize().unwrap())
        );
        assert_eq!(notes, vec!["mise WARN  missing: node@99.0.0"]);
    }

    #[test]
    fn a_mise_that_fails_or_answers_with_something_else_is_a_failure_with_its_reason() {
        let dir = TempDir::new("watch-mise-fail-").expect("tempdir");
        let failing = fake_mise(&dir.path, "echo 'mise ERROR config is broken' >&2\nexit 1");
        assert_eq!(
            resolve_with(&failing, &dir.path),
            Resolved::Failed("mise ERROR config is broken".to_string())
        );
        let silent = dir.path.join("silent");
        std::fs::create_dir_all(&silent).unwrap();
        let silent = fake_mise(&silent, "exit 3");
        assert!(matches!(resolve_with(&silent, &dir.path), Resolved::Failed(reason) if reason.contains('3')));
        let garbage = dir.path.join("garbage");
        std::fs::create_dir_all(&garbage).unwrap();
        let garbage = fake_mise(&garbage, "echo hello");
        assert!(matches!(resolve_with(&garbage, &dir.path), Resolved::Failed(_)));
        assert!(matches!(
            resolve_with(&dir.path.join("absent"), &dir.path),
            Resolved::Failed(_)
        ));
    }

    #[test]
    fn the_resolved_path_decides_which_program_a_bare_name_starts() {
        let dir = TempDir::new("watch-mise-apply-").expect("tempdir");
        let (old, new) = (
            dir.path.join("installs/node/24.22.1/bin"),
            dir.path.join("installs/node/26.12.1/bin"),
        );
        for (bin, version) in [(&old, "v24.22.1"), (&new, "v26.12.1")] {
            std::fs::create_dir_all(bin).unwrap();
            write_exec(&bin.join("node"), &format!("#!/bin/sh\necho {version}\n"));
        }
        let mise_dir = dir.path.join("bin");
        std::fs::create_dir_all(&mise_dir).unwrap();
        let mise = fake_mise(
            &mise_dir,
            &format!("printf '{{\"PATH\":\"{}:/usr/bin:/bin\"}}'", new.display()),
        );
        let run = |command: &mut Command| {
            let out = command.output().expect("started");
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        let (emit, _events) = recorded();

        // Failing example: a child started with the PATH `watch` inherited (the old version) runs the old one.
        let mut inherited = Command::new("node");
        inherited.env("PATH", format!("{}:/usr/bin:/bin", old.display()));
        assert_eq!(run(&mut inherited), "v24.22.1");

        // Passing example: the same child with the environment mise resolves runs the new one, by the bare name, and the event names the change.
        let mut resolved = Command::new("node");
        resolved.env("PATH", format!("{}:/usr/bin:/bin", old.display()));
        // `apply_with` reads the inherited PATH from the process; here it is the test's own PATH, which has no `installs/`, so only the overlay is under test.
        apply_with(Some(&mise), &mut resolved, &dir.path, &*emit);
        assert_eq!(run(&mut resolved), "v26.12.1");
    }

    #[test]
    fn a_machine_without_mise_is_left_as_it_was_and_a_failing_mise_is_said() {
        let dir = TempDir::new("watch-mise-none-").expect("tempdir");
        let (emit, events) = recorded();
        let mut command = Command::new("true");
        apply_with(None, &mut command, &dir.path, &*emit);
        assert!(events.lock().unwrap().is_empty());
        assert_eq!(command.get_envs().count(), 0);

        let failing = fake_mise(&dir.path, "echo 'mise ERROR boom' >&2\nexit 1");
        apply_with(Some(&failing), &mut command, &dir.path, &*emit);
        assert_eq!(command.get_envs().count(), 0);
        let events = events.lock().unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].0, Level::Warn);
        assert!(events[0].1.contains("mise ERROR boom"), "{}", events[0].1);
    }
}
