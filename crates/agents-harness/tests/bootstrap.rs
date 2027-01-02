//! Decision table for bootstrap (src/agents_harness/bin/bootstrap; in a derived repository,
//! .agents/harness/bin/bootstrap). It holds failing and passing
//! examples in pairs (→ src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ).
//!
//! bootstrap is an sh that only fetches the pinned version of harness (the mise tool name is
//! github:Vaduz/agents-harness) from mise's location and execs it (→ docs/distribution.md#bootstrap). The table checks the
//! following.
//!
//! - Size and style. The line count is at or below the limit, the first line is `#!/bin/sh`, the file is executable,
//!   and shellcheck reports nothing (on a machine without shellcheck, it reports that the case did not run).
//! - Paths distinguished by a fake mise. If the version is installed, it passes arguments and stdin unchanged to
//!   `harness` directly under the location given by `mise where github:Vaduz/agents-harness`. `mise where` and `mise
//!   install` run in the clone where bootstrap lives, and the target is launched with the cwd it was called with. If
//!   conf.d has the single pin line (the form init and sync write), both `mise where` and `mise install` get that
//!   version appended as `@<version>`; for unreadable forms (a table, a value containing spaces or quotes, an empty
//!   value, a line for another tool only) and for a clone without conf.d, no version is appended
//!   (→ docs/decisions/sync.md#bootstrap-は-confd-の固定のバージョンを-mise-where-に渡す).
//!   It removes PYTHONPATH. It sets `MISE_USE_VERSIONS_HOST` to false in the environment of both mise and the target,
//!   regardless of the caller's value (this stops mise's queries to its aggregation host). If the
//!   version is not installed, it runs `mise install` and then passes the call on, except for guard, which only looks
//!   the version up (a hook that is cut off by its timeout lets the call through). `install` reinstalls with `--force` a
//!   location that has no executable. When installation fails or mise is absent (or, for guard, when the version is not
//!   installed), it returns deny to guard (only the 3 forms of the install command and a leading `AGENT_GUARD_OK=1` are
//!   allowed through), 0 to other hooks, and 1 to the CLI. If mise is not on PATH, it uses `~/.local/bin/mise`.
//!   `install` is passed on like the other subcommands (if the version is installed, it passes the call on without
//!   running mise install; it used to end with 0 without passing the call on when the version was
//!   installed). If mise is nowhere to be found, only the CLI and `hook session-start-tools` install it with the
//!   official installer (a fake curl) and continue; guard and the other short hooks do not install it.
//! - Shape of the harness repository (a crates/agents-harness/Cargo.toml whose name is agents-harness exists). It passes the call to `target/debug/harness` built by cargo
//!   (→ docs/decisions/devtools.md#開発用の分岐は-build-済みの-targetdebugharness-を起動する). The CLI
//!   and `hook session-start-tools`, if the build inputs (regular files in crates/, src/agents_harness/, Cargo.toml,
//!   and Cargo.lock; `__pycache__` excluded) are newer than the executable or the executable is absent, run `mise exec
//!   -- cargo build --quiet` in the clone with `GIT_*` removed and then pass the call on. The other hooks do not build
//!   and pass the call to the current executable even if it is stale. If the build fails, the CLI prints how to fix it
//!   and returns 1; `hook session-start-tools` reports it and continues with the current executable; a hook with no
//!   executable fails closed (guard returns deny, and only the 2 forms of the build command and a leading
//!   `AGENT_GUARD_OK=1` are allowed through).
//! - The real mise. In a clone where the built binary is placed in the github location of a closed mise (`ClosedMise` in
//!   common), and conf.d holds the single line `"github:Vaduz/agents-harness" = "v0.0.0"` plus bootstrap, `version` and
//!   guard run, and removing the pinned version fails closed. The guard's startup is shorter than half the timeout (10
//!   seconds). Even if a fake `agents_harness/` exists in the cwd (the root or a subdirectory), the pinned version's
//!   guard runs. In a clone that declares a tool that is not installed with latest, `mise where`
//!   without a version tries to go outside (the failing example), while bootstrap's guard returns deny without going
//!   outside (outbound requests are directed to a proxy that only counts connections and closes
//!   them immediately). On a machine without mise this group is not run, and it reports so. The pinned version is a
//!   non-prerelease form (→ docs/decisions/sync.md#prerelease-のバージョンは固定に使えずsync-と-init-が拒む).
//! - The first session of a new clone that needs installation
//!   (→ docs/decisions/hooks.md#corehookspath-は導入後の-session-start-tools-が書く). Git-clone an initialized clone,
//!   move the pinned version's location aside, and put at the front of PATH a wrapper that waits only during `mise
//!   install` and then restores the location. When the delivered bootstrap launches session-start (with a limit shorter
//!   than the wait) and session-start-tools in parallel, session-start is cut off mid-installation, and
//!   session-start-tools points core.hooksPath and reports it (before the fix, core.hooksPath did not take effect in that
//!   session).
//! - A new clone where installation succeeded in the middle of a session
//!   (→ docs/decisions/sync.md#bootstrap-の-install-も-harness-へ渡す). With a PATH that has
//!   neither mise nor curl, session-start-tools cannot launch, prints one line, and exits 0; guard lets through only
//!   the install command; `install` prints the reason and the install command and exits 1; and core.hooksPath is not
//!   set. After mise is then added to PATH, `install` is passed to harness's `install`, which points core.hooksPath and
//!   reports it, and guard lets the call through (before the fix, `install` ended with 0 without being passed on, so
//!   core.hooksPath did not take effect in that session). In the harness repository form, `install` is passed to the
//!   built executable, does not install, and does not point core.hooksPath.
//!
//! The fake mise and fake harness are sh scripts that only write out the arguments and environment they were called
//! with. The network is not used.

mod common;

use std::env;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant, UNIX_EPOCH};

use common::{
    CONF_D, ClosedMise, CountingProxy, DerivedTree, HARNESS_MARKER, Scratch, TOOL, find_mise, repo_root, text,
    write_exec,
};

/// The bootstrap under test (relative to the repository root).
const BOOTSTRAP: &str = "src/agents_harness/bin/bootstrap";
/// Location of the bootstrap delivered to a derived repository (relative to the clone root).
const REL: &str = ".agents/harness/bin/bootstrap";
/// Upper limit of the line count (the design's "around 30 lines"; if exceeded, check whether something that could move
/// into the package has crept in).
const MAX_LINES: usize = 60;
/// What follows the install command in every notice, so that a reader does not add anything to it (the guard passes the
/// exact command only).
const ON_OWN_EN: &str =
    " (run it on its own: the guard stops it with cd, &&, ;, a pipe, a redirection or an environment variable added)";
const ON_OWN_JA: &str = "（このコマンドは単独で実行する。前後に cd・&&・;・パイプ・リダイレクト・環境変数の前置きを付けると guard が止める）";
/// What the guard's deny says after the install command (the guard does not install, so the call has to be repeated).
const AGAIN_EN: &str = " Then repeat this call.";
const AGAIN_JA: &str = "実行した後、この呼び出しをやり直す。";
const GUARD_TIMEOUT: Duration = Duration::from_secs(10);
/// The fake mise. It records the cwd and arguments it was called with and the environment's MISE_USE_VERSIONS_HOST; `where` answers with the location if the version is installed, and `install` installs it if MODE is ok.
/// `exec` (the harness repository's cargo build) records the GIT_INDEX_FILE and GIT_DIR it received and, if BUILD is
/// ok, places the recorded executable at target/debug/harness (standing in for the build).
const FAKE_MISE: &str = r#"#!/bin/sh
echo "$(pwd) $*" >> "$STATE/mise.log"
echo "${MISE_USE_VERSIONS_HOST-unset}" >> "$STATE/mise-env.log"
echo "${MISE_NO_CONFIG-unset}" >> "$STATE/mise-noconfig.log"
echo "${MISE_OVERRIDE_CONFIG_FILENAMES-unset} ${MISE_GLOBAL_CONFIG_FILE-unset} ${MISE_SYSTEM_CONFIG_DIR-unset} [${MISE_ENV-unset}] ${MISE_CEILING_PATHS-unset}" >> "$STATE/mise-files.log"
case "$1" in where|install) [ -z "$MISE_NO_CONFIG" ] && grep -q '^<<<<<<<' .config/mise/conf.d/agents-harness.toml 2>/dev/null && { echo "mise ERROR Invalid TOML in config file" >&2; exit 1; };; esac
case "$1" in
settings) if [ "$2" = ls ]; then cat "$STATE/settings" 2>/dev/null; exit 0; fi
  [ "$SETTINGS" != fail ] && echo "$3  $4 ~/.config/mise/config.toml" >> "$STATE/settings"; exit $? ;;
where) [ -f "$STATE/installed" ] && echo "$STATE/place" && exit 0; exit 1 ;;
install) if [ "$MODE" = ok ]; then touch "$STATE/installed"
    [ "$2" != --force ] || { cp "$STATE/recorder" "$STATE/place/harness" && chmod +x "$STATE/place/harness"; }; exit 0; fi; echo "mise ERROR 入れられない" >&2; exit 1 ;;
exec) echo "${GIT_INDEX_FILE-unset} ${GIT_DIR-unset}" >> "$STATE/build-env.log"
  [ "$BUILD" = ok ] && mkdir -p target/debug && cp "$STATE/recorder" target/debug/harness && chmod +x target/debug/harness && exit 0
  # `link`: the recorder is the built binary (`common::built::link_built`), so the build places a link to it, not a copy.
  [ "$BUILD" = link ] && mkdir -p target/debug && { ln "$STATE/recorder" target/debug/harness 2>/dev/null || cp "$STATE/recorder" target/debug/harness; } && exit 0
  echo "error: could not compile" >&2; exit 101 ;;
esac
exit 2
"#;
/// The fake harness. It prints the arguments, PYTHONPATH, MISE_USE_VERSIONS_HOST, cwd, and stdin it received.
const RECORDER: &str = r#"#!/bin/sh
printf 'args=%s\n' "$*"
printf 'pythonpath=%s\n' "${PYTHONPATH-unset}"
printf 'versionshost=%s\n' "${MISE_USE_VERSIONS_HOST-unset}"
printf 'noconfig=%s\n' "${MISE_NO_CONFIG-unset}"
printf 'offline=%s\n' "${MISE_OFFLINE-unset}"
printf 'missed=%s\n' "${AGENTS_HARNESS_MISSED-unset}"
printf 'spent=%s\n' "${AGENTS_HARNESS_BOOTSTRAP_SECONDS-unset}"
printf 'cwd=%s\n' "$(pwd)"
printf 'stdin=%s\n' "$(cat)"
"#;
/// The fake curl (standing in for mise's official installer). It records the arguments it was
/// called with and, if CURL is ok, prints a script that places the fake mise at
/// `${MISE_INSTALL_PATH:-$HOME/.local/bin/mise}` (the same way of choosing the location as the real installer).
const FAKE_CURL: &str = r#"#!/bin/sh
echo "$*" >> "$STATE/curl.log"
[ "$CURL" = ok ] || exit 22
cat <<'SCRIPT'
echo "help=${MISE_INSTALL_HELP-unset}" >> "$STATE/install.log"
target=${MISE_INSTALL_PATH:-$HOME/.local/bin/mise}
mkdir -p "$(dirname "$target")" && cp "$STATE/fake-mise" "$target" && chmod +x "$target"
echo "mise: installed successfully to $target" >&2
SCRIPT
"#;
/// The build inputs and executable of the harness repository form (relative to the root of the clone where bootstrap
/// lives). The inputs are given an old timestamp and the executable a new one (only the inputs that are touched become
/// newer).
const BUILD_INPUTS: [&str; 4] = [
    "crates/agents-harness/src/main.rs",
    "src/agents_harness/__init__.py",
    "Cargo.toml",
    "Cargo.lock",
];
const BUILT: &str = "target/debug/harness";
const OLD_TIME: u64 = 1_000_000_000;
const BUILD_CMD: &str = "exec -- cargo build --quiet";
const BUILD_FIX: &str = "mise exec -- cargo build";
/// The install command of the harness repository (relative to the root). bootstrap builds before install, and install
/// points core.hooksPath.
const HARNESS_INSTALL: &str = "src/agents_harness/bin/bootstrap install";
/// Tools placed on the PATH of the "no curl" form (those bootstrap and the fakes use). Including all of /usr/bin would
/// expose the real curl.
const TOOLS: [&str; 9] = ["sh", "dirname", "grep", "sed", "cat", "touch", "mkdir", "cp", "chmod"];
const GUARD_OK: &str = "AGENT_GUARD_OK=1";
/// Beginning of the one line printed when bootstrap cannot launch.
const NOTICE: &str = "harness を起動できない";
/// The location of mise that bootstrap searches after PATH and `~/.local/bin`.
const SYSTEM_MISE: [&str; 2] = ["/usr/local/bin/mise", "/usr/bin/mise"];
const MISE_RUN: &str = "-fsSL https://mise.run";
const INSTALLED_NOTE: &str = "mise を入れた";
/// The version pinned in the real-mise group (a prerelease version cannot be used for pinning).
const VERSION: &str = "v0.0.0";

/// The content of the bootstrap under test.
fn bootstrap_text() -> String {
    fs::read_to_string(repo_root().join(BOOTSTRAP)).expect("cannot read bootstrap")
}

/// Sets the last-modified time to `seconds` (seconds since the epoch).
fn set_mtime(path: &Path, seconds: u64) {
    let file = fs::File::open(path).expect("cannot open");
    file.set_modified(UNIX_EPOCH + Duration::from_secs(seconds))
        .expect("cannot set the timestamp");
}

/// Sets the last-modified time to now. It rewrites the same content and lets the
/// kernel assign the time. File times come from a coarse clock, so passing this process's current time to
/// `set_modified` could make it newer than a file written later (the built executable).
fn touch(path: &Path) {
    let body = fs::read(path).expect("cannot read");
    fs::write(path, body).expect("cannot write");
}

/// Launches `command`, passes `stdin` on standard input, and waits for it to finish (common's `output_with_input`;
/// standard input is always closed. The fake harness reads with `cat`, so if it were not closed it would wait for EOF
/// and hang).
///
/// The file to launch and the file the bootstrap sh execs next are placed with common's `write_exec` and `copy_exec`.
/// If a file were opened for writing in this process, a child launched by a test running in parallel could inherit that
/// fd, and launching could fail with ETXTBSY (Text file busy). With sh's exec the process ends with 126, and the
/// decision table cannot launch it again (before the fix, only the launch here waited for
/// ETXTBSY and launched again).
fn output_of(command: &mut Command, stdin: &str) -> Output {
    common::output_with_input(command, stdin.as_bytes())
}

/// The exit code and standard error output attached to the failure message (if sh's exec fails to
/// launch, only the exit code and one line from sh remain, and standard output is empty).
fn trail(done: &Output) -> String {
    format!(
        "exit code {:?}, standard error {:?}",
        done.status.code(),
        text(&done.stderr).trim()
    )
}

/// `name` on PATH. None if absent.
fn on_path(name: &str) -> Option<PathBuf> {
    env::var_os("PATH").and_then(|path| {
        env::split_paths(&path)
            .map(|dir| dir.join(name))
            .find(|candidate| candidate.is_file())
    })
}

/// The Bash input passed to guard (a space after `:`, as in Python's `json.dumps`).
fn guard_input(command: &str) -> String {
    let quoted = serde_json::to_string(command).expect("JSON string");
    format!("{{\"tool_name\": \"Bash\", \"tool_input\": {{\"command\": {quoted}}}}}")
}

/// The Write input passed to guard (it has no command).
fn write_input() -> String {
    "{\"tool_name\": \"Write\", \"tool_input\": {\"file_path\": \"/tmp/x\", \"content\": \"x\"}}".to_string()
}

/// A form with a space also before the `:` after `"command"` (bootstrap's sed squeezes it).
fn spaced(input: String) -> String {
    input.replace("\"command\": \"", "\"command\" : \"")
}

/// The verdict of guard's output. No output, and JSON that contains no verdict, are allow. Output unreadable as JSON is
/// broken output.
fn decision(done: &Output) -> String {
    let out = text(&done.stdout);
    if out.trim().is_empty() {
        return "allow".to_string();
    }
    match serde_json::from_str::<serde_json::Value>(&out) {
        Err(_) => format!("壊れた出力: {}", out.chars().take(80).collect::<String>()),
        Ok(data) => data
            .get("hookSpecificOutput")
            .and_then(|output| output.get("permissionDecision"))
            .and_then(serde_json::Value::as_str)
            .unwrap_or("allow")
            .to_string(),
    }
}

/// The core.hooksPath of the clone at `root` (empty if unset). The user's git config is not read.
fn hooks_path_of(root: &Path) -> String {
    let done = Command::new("git")
        .args(["config", "--get", "core.hooksPath"])
        .current_dir(root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .expect("git");
    text(&done.stdout).trim().to_string()
}

/// A location (`<base>/tools`) holding only the tools bootstrap and the fakes use (`TOOLS`). Used for a PATH with
/// neither mise nor curl.
fn tools_only(base: &Path) -> PathBuf {
    let tools = base.join("tools");
    fs::create_dir_all(&tools).expect("tool directory");
    for name in TOOLS {
        let real = on_path(name).unwrap_or_else(|| PathBuf::from(format!("/bin/{name}")));
        std::os::unix::fs::symlink(real, tools.join(name)).expect("tool symlink");
    }
    tools
}

/// The shape of the fake clone. The default (`DERIVED`) is the derived repository form, with the fake mise on PATH and
/// the pinned version not installed.
#[derive(Clone, Copy)]
struct Shape {
    installed: bool,
    /// Whether the fake mise's `install` can install (ok / fail).
    mode: &'static str,
    /// Location of the fake mise (path: on PATH, home: `~/.local/bin`, none: absent).
    mise: &'static str,
    harness_repo: bool,
    built: bool,
    /// Whether the fake mise's `exec` (cargo build) succeeds (ok / link: ok, placing a link to the recorder / fail).
    build: &'static str,
    /// The fake curl (fail: fails; ok: prints a script that installs the fake mise; none: there is no curl on PATH).
    curl: &'static str,
}

const DERIVED: Shape = Shape {
    installed: false,
    mode: "ok",
    mise: "path",
    harness_repo: false,
    built: true,
    build: "ok",
    curl: "fail",
};
const HARNESS: Shape = Shape {
    harness_repo: true,
    ..DERIVED
};

/// The clone with the fake mise (`<scratch>/tree`) and the location where the fakes write their records
/// (`<scratch>/state`).
struct Fake {
    scratch: Scratch,
    root: PathBuf,
    state: PathBuf,
    env: Vec<(String, String)>,
}

impl Fake {
    fn new(label: &str, shape: Shape) -> Fake {
        let scratch = Scratch::new(&format!("bootstrap-{label}"));
        let tmp = scratch.path.clone();
        let root = tmp.join("tree");
        let state = tmp.join("state");
        fs::create_dir_all(&state).expect("record directory");
        write_exec(&root.join(REL), &bootstrap_text());
        write_exec(&state.join("place/harness"), RECORDER);
        write_exec(&state.join("recorder"), RECORDER);
        if shape.installed {
            fs::write(state.join("installed"), "").expect("installed marker");
        }
        let home = tmp.join("home");
        let fakebin = tmp.join("bin");
        fs::create_dir_all(&fakebin).expect("fake tool directory");
        match shape.mise {
            "path" => write_exec(&fakebin.join("mise"), FAKE_MISE),
            "home" => write_exec(&home.join(".local/bin/mise"), FAKE_MISE),
            _ => {}
        }
        fs::create_dir_all(&home).expect("HOME");
        write_exec(&state.join("fake-mise"), FAKE_MISE);
        // The fake curl is placed even in clones that do not use it (so the real installer does not run in a clone
        // without mise). The "absent" form removes /usr/bin from PATH and uses a location holding only the tools that
        // are needed.
        let search = if shape.curl == "none" {
            format!("{}:{}", fakebin.display(), tools_only(&tmp).display())
        } else {
            write_exec(&fakebin.join("curl"), FAKE_CURL);
            format!("{}:/usr/bin:/bin", fakebin.display())
        };
        if shape.harness_repo {
            // The marker is under crates/, so it is also a build input. Like the other inputs, it gets an old
            // timestamp.
            common::write(&root, HARNESS_MARKER, "[package]\nname = \"agents-harness\"\n");
            set_mtime(&root.join(HARNESS_MARKER), OLD_TIME);
            // The build inputs (old modification time) and an executable newer than them.
            for rel in BUILD_INPUTS {
                common::write(&root, rel, "x\n");
                set_mtime(&root.join(rel), OLD_TIME);
            }
            if shape.built {
                write_exec(&root.join(BUILT), RECORDER);
                // File times come from a coarse clock, so touching an input right after creating it could give the same
                // time. Set it explicitly to be newer than the inputs and older than a touched input (the current
                // time).
                set_mtime(&root.join(BUILT), OLD_TIME + 100);
            }
        }
        let env = [
            ("PATH", search),
            ("HOME", home.display().to_string()),
            ("STATE", state.display().to_string()),
            ("MODE", shape.mode.to_string()),
            ("CURL", shape.curl.to_string()),
            ("BUILD", shape.build.to_string()),
            ("PYTHONPATH", "/nonexistent/src".to_string()),
            // The caller's value (checks that bootstrap overrides it with false).
            ("MISE_USE_VERSIONS_HOST", "true".to_string()),
        ]
        .into_iter()
        .map(|(key, value)| (key.to_string(), value))
        .collect();
        Fake {
            scratch,
            root,
            state,
            env,
        }
    }

    /// Launches bootstrap at the clone root.
    fn run(&self, args: &[&str], stdin: &str) -> Output {
        self.run_with(args, stdin, &self.root, &[])
    }

    /// The one place that launches bootstrap. The environment is only that of the fake clone (and `extra`); the caller's
    /// mise variables are not passed.
    fn run_with(&self, args: &[&str], stdin: &str, cwd: &Path, extra: &[(&str, String)]) -> Output {
        let mut command = Command::new(self.root.join(REL));
        command
            .args(args)
            .current_dir(cwd)
            .env_clear()
            .envs(crate::common::profile_env())
            .env(common::LANG_ENV, common::LANG_JA);
        for (key, value) in &self.env {
            command.env(key, value);
        }
        for (key, value) in extra {
            command.env(key, value);
        }
        output_of(&mut command, stdin)
    }

    fn mise_log(&self) -> Vec<String> {
        self.log("mise.log")
    }

    fn log(&self, name: &str) -> Vec<String> {
        fs::read_to_string(self.state.join(name)).map_or_default(|body| body.lines().map(str::to_string).collect())
    }
}

/// The mise at the fixed location bootstrap searches (if it exists, the no-mise form cannot be set up).
fn system_mise() -> Option<&'static str> {
    SYSTEM_MISE.into_iter().find(|path| Path::new(path).exists())
}

/// Behavior when it cannot launch. The CLI prints `fix` and returns 1; the other hooks print one line and return 0;
/// guard returns deny and lets through only `forms` (matched against the whole value) and a leading `AGENT_GUARD_OK=1`.
fn assert_stuck(label: &str, fake: &Fake, fix: &str, forms: &[String]) {
    let done = fake.run(&["version"], "");
    assert!(
        done.status.code() == Some(1) && text(&done.stderr).contains(fix),
        "{label}: the CLI does not print the install command and exit with 1: {:?} {}",
        done.status.code(),
        text(&done.stderr)
    );
    // The notice is one line from bootstrap. The output of mise install may precede it (so the CLI can show why
    // installation failed).
    let done = fake.run(&["hook", "session-start"], "");
    let err = text(&done.stderr);
    let own: Vec<&str> = err.lines().filter(|line| line.starts_with(NOTICE)).collect();
    assert!(
        done.status.code() == Some(0) && done.stdout.is_empty() && own.len() == 1 && err.trim().ends_with(own[0]),
        "{label}: the other hooks do not report one line and exit with 0: {:?} {err}",
        done.status.code()
    );
    let first = &forms[0];
    let last = &forms[forms.len() - 1];
    let mut cases = vec![
        ("deny", guard_input("git status")),
        ("deny", write_input()),
        ("deny", guard_input(&format!("echo x; {GUARD_OK} git status"))),
        // The install command is matched against the whole value (up to the closing quote). A form with another command
        // chained after it is stopped.
        ("deny", guard_input(&format!("{first} && git add -A"))),
        ("deny", guard_input(&format!("{first}; git add -A"))),
        ("deny", guard_input(&format!("{last} && git add -A"))),
        ("deny", guard_input(&format!("{first} --force"))),
        ("deny", "壊れた入力".to_string()),
        ("allow", guard_input(&format!("{GUARD_OK} git status"))),
        ("allow", spaced(guard_input(&format!("{GUARD_OK} git status")))),
    ];
    cases.extend(forms.iter().map(|form| ("allow", guard_input(form))));
    for (want, stdin) in cases {
        let done = fake.run(&["hook", "guard"], &stdin);
        let got = decision(&done);
        assert!(
            got == want && done.status.code() == Some(0),
            "{label}: guard expected={want} actual={got}  {}  {}",
            stdin.chars().take(100).collect::<String>(),
            trail(&done)
        );
    }
}

/// The 3 forms of the install command in the derived repository form (root-relative, with `./`, and the absolute path
/// of `fix`).
fn install_forms(fix: &str) -> Vec<String> {
    vec![format!("{REL} install"), format!("./{REL} install"), fix.to_string()]
}

/// How to fix it in the harness repository form (the absolute-path form of the install command).
fn harness_fix(fake: &Fake) -> String {
    format!("{}/{HARNESS_INSTALL}", fake.root.display())
}

/// The forms guard lets through in the harness repository form. The 3 forms of the install command (root-relative, with
/// `./`, and the absolute path of `fix`) and the 2 forms of cargo build that the documentation describes. The last is
/// cargo build.
fn harness_forms(fix: &str) -> Vec<String> {
    vec![
        HARNESS_INSTALL.to_string(),
        format!("./{HARNESS_INSTALL}"),
        fix.to_string(),
        BUILD_FIX.to_string(),
        "cargo build".to_string(),
    ]
}

// // --- Size and style  -------------------------------------------------------------------------------------

/// The shellcheck executable (PATH → the mise declaration). None if absent.
fn shellcheck() -> Option<PathBuf> {
    on_path("shellcheck")
        .or_else(|| {
            let found = Command::new(find_mise()?)
                .args(["which", "shellcheck"])
                .current_dir(repo_root())
                .stdin(Stdio::null())
                .output()
                .ok()
                .filter(|done| done.status.success())?;
            Some(PathBuf::from(text(&found.stdout).trim()))
        })
        .filter(|path| path.is_file())
}

#[test]
fn bootstrap_is_short_and_passes_shellcheck() {
    let path = repo_root().join(BOOTSTRAP);
    let body = bootstrap_text();
    let lines: Vec<&str> = body.lines().collect();
    assert!(
        lines.len() <= MAX_LINES,
        "line count exceeds the limit: {} > {MAX_LINES}",
        lines.len()
    );
    assert_eq!(lines.first(), Some(&"#!/bin/sh"), "does not start with #!/bin/sh");
    let mode = fs::metadata(&path).expect("bootstrap").permissions().mode();
    assert_ne!(mode & 0o111, 0, "no execute permission");
    let Some(shellcheck) = shellcheck() else {
        common::not_run::tool("shellcheck", "shellcheck of bootstrap");
        return;
    };
    // Passing example: the bootstrap under test produces no findings.
    let done = Command::new(&shellcheck)
        .args(["-s", "sh"])
        .arg(&path)
        .stdin(Stdio::null())
        .output()
        .expect("shellcheck");
    assert!(
        done.status.success(),
        "shellcheck reported findings: {}",
        text(&done.stdout).trim().chars().take(400).collect::<String>()
    );
    // Failing example: a copy with an unquoted expansion added produces a finding (shellcheck is looking at the
    // content).
    let scratch = Scratch::new("bootstrap-shellcheck");
    let broken = scratch.path.join("harness");
    write_exec(&broken, &format!("{body}echo $why\n"));
    let done = Command::new(&shellcheck)
        .args(["-s", "sh"])
        .arg(&broken)
        .stdin(Stdio::null())
        .output()
        .expect("shellcheck");
    assert!(
        !done.status.success(),
        "shellcheck reports no finding for an unquoted expansion"
    );
}

// // --- Paths distinguished by a fake mise  ------------------------------------------------------------------

/// A fake executable that lists `message-wait` and `message-stop` among its hooks (what `hook -h` of the current executable prints) and records what it is given.
const KNOWS_MESSAGE_HOOKS: &str = r#"#!/bin/sh
if [ "$1 $2" = "hook -h" ]; then printf 'hook names:\n  guard\n  session-stop\n  message-wait\n  message-stop\n'; exit 0; fi
printf 'args=%s\nstdin=%s\n' "$*" "$(cat)"
"#;

/// A fake executable of a version before the message hooks: it does not list them, and answers an unknown hook name with the usage and the exit code 2, as `run_hook` does.
const OLD_EXECUTABLE: &str = r#"#!/bin/sh
if [ "$1 $2" = "hook -h" ]; then printf 'hook names:\n  guard\n  session-stop\n'; exit 0; fi
if [ "$1" = hook ] && [ "$2" != guard ]; then echo "unknown hook: $2" >&2; exit 2; fi
printf 'args=%s\nstdin=%s\n' "$*" "$(cat)"
"#;

#[test]
fn a_hook_that_wakes_the_agent_is_passed_only_to_an_executable_that_lists_it() {
    // Passing: an executable that lists the hook gets it with its standard input, for both message hooks. Failing: an executable that does not list it is not run at all, and the bootstrap ends with 0 and says
    // nothing (the executable would have answered 2, which wakes the agent at every turn). The hooks it does list are passed as before.
    let fake = Fake::new(
        "message-hooks",
        Shape {
            installed: true,
            ..DERIVED
        },
    );
    let place = fake.state.join("place/harness");
    let payload = "{\"session_id\": \"abc\"}";
    write_exec(&place, KNOWS_MESSAGE_HOOKS);
    for name in ["message-wait", "message-stop"] {
        let done = fake.run(&["hook", name, "limit=5"], payload);
        let out = text(&done.stdout);
        assert_eq!(done.status.code(), Some(0), "{name}: {}", trail(&done));
        assert!(
            out.contains(&format!("args=hook {name} limit=5")) && out.contains(&format!("stdin={payload}")),
            "{name}: {out:?}"
        );
    }
    write_exec(&place, OLD_EXECUTABLE);
    for name in ["message-wait", "message-stop"] {
        let done = fake.run(&["hook", name], payload);
        assert_eq!(done.status.code(), Some(0), "{name}: {}", trail(&done));
        assert!(
            done.stdout.is_empty() && done.stderr.is_empty(),
            "{name}: {} {}",
            text(&done.stdout),
            trail(&done)
        );
    }
    // The hooks that executable lists, and anything that is not a message hook, are passed as before.
    let done = fake.run(&["hook", "guard"], payload);
    assert!(text(&done.stdout).contains("args=hook guard"), "{}", trail(&done));
    let done = fake.run(&["hook", "session-start"], payload);
    assert_eq!(done.status.code(), Some(2), "{}", trail(&done));
}

#[test]
fn installed_tree_passes_args_stdin_and_cwd() {
    // Installed. Arguments and stdin are passed unchanged, PYTHONPATH is removed, and the cwd stays as it was when
    // called.
    let fake = Fake::new(
        "installed",
        Shape {
            installed: true,
            ..DERIVED
        },
    );
    let sub = fake.root.join("sub/dir");
    fs::create_dir_all(&sub).expect("subdirectory");
    let done = fake.run_with(&["hook", "guard", "agent=codex"], "{\"x\": 1}", &sub, &[]);
    let out = text(&done.stdout);
    assert!(
        out.contains("args=hook guard agent=codex") && out.contains("stdin={\"x\": 1}"),
        "an installed clone does not pass arguments and stdin unchanged: {out:?}"
    );
    assert!(out.contains("pythonpath=unset"), "does not remove PYTHONPATH: {out:?}");
    assert!(
        out.contains(&format!("cwd={}", sub.display())),
        "does not start the target in the cwd of the call: {out:?}"
    );
    assert_eq!(
        fake.mise_log(),
        [format!("{} where {TOOL}", fake.root.display())],
        "does not start mise where exactly once in the clone that has bootstrap"
    );
    // install is also passed to harness (harness's install points core.hooksPath). The version is installed, so
    // mise install is not run.
    let done = fake.run(&["install"], "");
    assert!(
        done.status.code() == Some(0) && text(&done.stdout).contains("args=install"),
        "does not pass install of an installed clone to harness: {:?} {}",
        text(&done.stdout),
        trail(&done)
    );
    assert!(
        !fake.mise_log().iter().any(|line| line.contains(" install ")),
        "install of an installed clone started mise install: {:?}",
        fake.mise_log()
    );
}

#[test]
fn installable_tree_installs_in_the_tree_and_turns_versions_host_off() {
    // Not installed but installable. Runs mise install in the clone and then passes the call on.
    let fake = Fake::new("installable", DERIVED);
    let done = fake.run(&["version"], "");
    let out = text(&done.stdout);
    assert!(
        done.status.code() == Some(0) && out.contains("args=version"),
        "does not pass the call on after installing: {:?} {out:?} {:?}",
        done.status.code(),
        text(&done.stderr)
    );
    assert!(
        fake.mise_log()
            .contains(&format!("{} install {TOOL}", fake.root.display())),
        "does not start mise install in the clone: {:?}",
        fake.mise_log()
    );
    // Stops mise's queries to its aggregation host. The caller's true is passed as false both to mise and to the
    // target.
    let seen = fake.log("mise-env.log");
    assert!(
        !seen.is_empty() && seen.iter().all(|value| value == "false"),
        "does not pass MISE_USE_VERSIONS_HOST=false to mise: {seen:?}"
    );
    assert!(
        out.contains("versionshost=false"),
        "does not pass MISE_USE_VERSIONS_HOST=false to the target: {out:?}"
    );
    // Failing example: if the fake mise is launched without going through bootstrap, the caller's value (true) is
    // recorded (the record is reading the variable).
    let mut command = Command::new(fake.state.join("fake-mise"));
    command
        .arg("where")
        .env_clear()
        .envs(crate::common::profile_env())
        .envs(fake.env.iter().map(|(key, value)| (key, value)));
    let direct = output_of(&mut command, "");
    let seen = fake.log("mise-env.log");
    assert!(
        matches!(direct.status.code(), Some(0 | 1)) && seen.last().map(String::as_str) == Some("true"),
        "the record of the fake mise does not see the environment variable: {seen:?}"
    );
}

/// The text of conf.d with `value` as the raw TOML value of the key, so that the table can feed a table value, a value with a space, an escaped quote, and an empty string. It is not `common::pin_line`: that one takes a version
/// and quotes it, and has no leading comment. The key line has the shape of `pin::files::conf_text`, whose leading comment is longer than the `# 固定` here.
fn pin_line(value: &str) -> String {
    format!("# 固定\n[tools]\n\"{TOOL}\" = {value}\n")
}

#[test]
fn pinned_tree_passes_the_version_to_where_and_install() {
    // Reads the version from the single pin line in conf.d and passes mise where and mise install
    // the version (`where` without a version resolves all of the clone's tools and queries the outside for the version
    // of a tool that is not installed).
    let pinned = |label: &str, installed: bool, conf: &str| {
        let fake = Fake::new(label, Shape { installed, ..DERIVED });
        common::write(&fake.root, CONF_D, conf);
        fake
    };
    // Failing example: an installed clone. Even when launched from a subdirectory, it launches `where` with the clone's
    // conf.d version exactly once and passes the call on.
    let fake = pinned("pinned", true, &pin_line("\"v1.2.3\""));
    let sub = fake.root.join("sub/dir");
    fs::create_dir_all(&sub).expect("subdirectory");
    let done = fake.run_with(&["hook", "guard"], "{\"x\": 1}", &sub, &[]);
    assert!(
        text(&done.stdout).contains("args=hook guard"),
        "does not pass the call on in a pinned clone: {}",
        trail(&done)
    );
    assert_eq!(
        fake.mise_log(),
        [format!("{} where {TOOL}@1.2.3", fake.root.display())],
        "the guard does not look up the conf.d version without its v"
    );
    // Failing example: a clone that is not installed. install gets the same version (if only `where` got it, install
    // would resolve all of the clone's tools without a version and could install a different version written by the
    // project's settings).
    let fake = pinned("pinned-install", false, &pin_line("\"v1.2.3\""));
    let done = fake.run(&["version"], "");
    let root = fake.root.display();
    assert!(
        done.status.code() == Some(0) && text(&done.stdout).contains("args=version"),
        "does not pass the call on after installing in a pinned clone: {}",
        trail(&done)
    );
    assert_eq!(
        fake.mise_log(),
        [
            format!("{root} where {TOOL}@v1.2.3"),
            format!("{root} install {TOOL}@v1.2.3"),
            format!("{root} where {TOOL}@v1.2.3"),
        ],
        "does not add the conf.d version to mise install"
    );
    // If there are two pin lines, only the first line's version is used (keeping the version to one word; duplicate
    // keys cannot be read as TOML, so with the real mise, where and install fail in this clone).
    let fake = pinned(
        "pinned-first",
        true,
        &format!("{}\"{TOOL}\" = \"v9.9.9\"\n", pin_line("\"v1.2.3\"")),
    );
    fake.run(&["version"], "");
    assert_eq!(
        fake.mise_log(),
        [format!("{} where {TOOL}@v1.2.3", fake.root.display())],
        "a clone with 2 pin lines does not use the version of the first line"
    );
    // Passing example: values not in the form init and sync write (a table, surrounding spaces, a value containing
    // spaces or quotes, an empty value) and a conf.d with only a line for another tool fall back to `where` without a
    // version (the previous behavior). A clone without conf.d is covered by installed_tree_passes_args_stdin_and_cwd.
    for (label, conf) in [
        ("pinned-table", pin_line("{ version = \"v1.2.3\" }")),
        ("pinned-space", pin_line("\"v1.2.3 x\"")),
        ("pinned-quote", pin_line("\"v1.2.3\\\"\"")),
        ("pinned-empty", pin_line("\"\"")),
        (
            "pinned-other",
            "[tools]\n\"github:example/other\" = \"v1.2.3\"\n".to_string(),
        ),
    ] {
        let fake = pinned(label, true, &conf);
        let done = fake.run(&["version"], "");
        assert!(
            text(&done.stdout).contains("args=version"),
            "{label}: does not pass the call on in a clone with an unreadable pin: {}",
            trail(&done)
        );
        assert_eq!(
            fake.mise_log(),
            [format!("{} where {TOOL}", fake.root.display())],
            "{label}: does not fall back to where without a version in a clone with an unreadable pin"
        );
    }
}

/// A conf.d with a conflict mark (a rebase or merge stopped on the pin line; the first line is the HEAD side).
fn conflicted_pin(head: &str, other: &str) -> String {
    format!(
        "# 固定\n[tools]\n<<<<<<< HEAD\n\"{TOOL}\" = \"{head}\"\n=======\n\"{TOOL}\" = \"{other}\"\n>>>>>>> origin/main\n"
    )
}

#[test]
fn install_after_the_deny_in_a_conflicted_clone_says_the_conflict_and_sets_nothing_up() {
    // The clone of a rebase that stopped on the pin line, the version of the first line not installed: the guard denies,
    // bootstrap installs that version and passes `install` to the real executable.
    let fake = Fake::new("conflict-install-real", DERIVED);
    let placed = fake.state.join("place/harness");
    fs::remove_file(&placed).expect("recorder");
    common::built::link_built(&placed);
    let init = output_of(Command::new("git").args(["init", "-q"]).current_dir(&fake.root), "");
    assert!(init.status.success(), "{}", trail(&init));
    common::write(&fake.root, CONF_D, &conflicted_pin("v1.2.3", "v1.2.4"));
    let done = fake.run(&["hook", "guard"], &guard_input("git rebase --abort"));
    assert_eq!(
        decision(&done),
        "deny",
        "the version is not installed: {}",
        trail(&done)
    );
    // Nothing in progress: the printed way writes the file anew.
    let done = fake.run(&["install"], "");
    assert!(text(&done.stderr).contains("sync --to <tag>"), "{}", trail(&done));
    fs::create_dir_all(fake.root.join(".git/rebase-merge")).expect("a stopped rebase");
    let done = fake.run(&["install"], "");
    let said = text(&done.stderr);
    assert_eq!(done.status.code(), Some(1), "{}", trail(&done));
    for part in [
        env!("CARGO_PKG_VERSION"),
        CONF_D,
        "git rebase --skip",
        "git rebase --abort",
        &format!("{REL} install"),
    ] {
        assert!(said.contains(part), "install does not say {part}: {}", trail(&done));
    }
    assert!(!trail(&done).contains("harness init"), "{}", trail(&done));
    // The other commands that read the pin say the conflict too: `version` does not say that the line is missing, and
    // `template apply` does not advise `sync --to`, which writes the pin.
    let version = fake.run(&["version"], "");
    assert!(
        text(&version.stdout).contains("衝突のマーカー"),
        "{}",
        text(&version.stdout)
    );
    assert!(!text(&version.stdout).contains("行が無い"), "{}", text(&version.stdout));
    common::write(&fake.root, ".agents/harness/harness-pin.toml", "");
    let apply = fake.run(&["template", "apply", "--check"], "");
    assert_eq!(apply.status.code(), Some(2), "{}", trail(&apply));
    assert!(trail(&apply).contains("git rebase --abort"), "{}", trail(&apply));
    assert!(!trail(&apply).contains("sync --to"), "{}", trail(&apply));
    // After `install`, guard runs: it passes the way out and still stops a write of the pin file.
    let done = fake.run(
        &["hook", "guard"],
        &guard_input(&format!("git checkout --ours {CONF_D}")),
    );
    assert_eq!(decision(&done), "deny", "{}", trail(&done));
    let done = fake.run(&["hook", "guard"], &guard_input("git rebase --abort"));
    assert_eq!(decision(&done), "allow", "{}", trail(&done));
}

#[test]
fn a_conflicted_pin_still_launches_the_version_of_its_first_line_without_the_clone_settings() {
    // mise fails on a conf.d with a conflict mark even when the version is named (measured: mise 2026.10.17), so the
    // pinned version is looked up (and installed) a second time without reading the settings, and only after the first
    // way failed. The variable stays inside mise's subshell and does not reach the executable.
    let root_of = |fake: &Fake| fake.root.display().to_string();
    // Failing example: installed. where and install fail in the clone and then where answers without the settings; the call is passed on.
    let fake = Fake::new(
        "conflict-installed",
        Shape {
            installed: true,
            ..DERIVED
        },
    );
    common::write(&fake.root, CONF_D, &conflicted_pin("v1.2.3", "v1.2.4"));
    let done = fake.run(&["hook", "guard"], &guard_input("git rebase --abort"));
    assert!(
        text(&done.stdout).contains("args=hook guard")
            && text(&done.stdout).contains("noconfig=unset")
            && text(&done.stdout).contains("offline=unset"),
        "does not pass the call on in a clone whose pin has conflict markers (or the variable reaches the target): {}",
        trail(&done)
    );
    let root = root_of(&fake);
    assert_eq!(
        fake.mise_log(),
        [
            format!("{root} where {TOOL}@1.2.3"),
            format!("{root} where {TOOL}@1.2.3")
        ],
        "guard does not start where once more with the version of the first line (and nothing else)"
    );
    assert_eq!(
        fake.log("mise-noconfig.log"),
        ["unset", "1"],
        "does not run only the last where without reading the config"
    );
    // Failing example: not installed. The first way (where, install) fails, and the last resort installs without the
    // settings and answers.
    let fake = Fake::new("conflict-install", DERIVED);
    common::write(&fake.root, CONF_D, &conflicted_pin("v1.2.3", "v1.2.4"));
    let done = fake.run(&["version"], "");
    assert!(text(&done.stdout).contains("args=version"), "{}", trail(&done));
    let root = root_of(&fake);
    assert_eq!(
        fake.mise_log(),
        [
            format!("{root} where {TOOL}@v1.2.3"),
            format!("{root} install {TOOL}@v1.2.3"),
            format!("{root} where {TOOL}@v1.2.3"),
            format!("{root} install {TOOL}@v1.2.3"),
            format!("{root} where {TOOL}@v1.2.3"),
        ],
        "in a conflicted clone where the version is not installed, does not install it again without reading the config"
    );
    assert_eq!(fake.log("mise-noconfig.log"), ["unset", "unset", "1", "1", "1"]);
    // Passing example: the same clone where installing fails stays stuck (guard denies, and only the install command
    // passes), as before.
    let fake = Fake::new(
        "conflict-stuck",
        Shape {
            mode: "fail",
            ..DERIVED
        },
    );
    common::write(&fake.root, CONF_D, &conflicted_pin("v1.2.3", "v1.2.4"));
    let done = fake.run(&["hook", "guard"], &guard_input("git status"));
    assert_eq!(decision(&done), "deny", "{}", trail(&done));
    // Passing example: a conflict mark without a readable pin line has no version to name, so there is no second try.
    let fake = Fake::new(
        "conflict-no-line",
        Shape {
            installed: true,
            ..DERIVED
        },
    );
    common::write(
        &fake.root,
        CONF_D,
        "[tools]\n<<<<<<< HEAD\n=======\n>>>>>>> origin/main\n",
    );
    fake.run(&["version"], "");
    let root = root_of(&fake);
    assert_eq!(
        fake.mise_log(),
        [format!("{root} where {TOOL}"), format!("{root} install {TOOL}")]
    );
}

#[test]
fn the_guard_never_installs_and_the_other_calls_still_do() {
    // A hook that runs into its timeout lets the call through, and the guard's timeout is shorter than an installation
    // can take. Not installed but installable, with a readable pin, a conflicted pin (both lookups) and no pin.
    for (label, conf) in [
        ("no-pin", None),
        ("pin", Some(pin_line("\"v1.2.3\""))),
        ("conflict", Some(conflicted_pin("v1.2.3", "v1.2.4"))),
    ] {
        let fresh = |call: &str| {
            let fake = Fake::new(&format!("no-install-{label}-{call}"), DERIVED);
            if let Some(conf) = &conf {
                common::write(&fake.root, CONF_D, conf);
            }
            fake
        };
        let installs = |fake: &Fake| fake.mise_log().iter().filter(|line| line.contains(" install ")).count();
        let fake = fresh("guard");
        let done = fake.run(&["hook", "guard"], &guard_input("git status"));
        assert_eq!(decision(&done), "deny", "{label}: {}", trail(&done));
        assert_eq!(
            installs(&fake),
            0,
            "{label}: guard started mise install: {:?}",
            fake.mise_log()
        );
        // The pair: every other call installs.
        for call in [
            "session-start-tools",
            "session-start",
            "session-start-remote",
            "post-format",
        ] {
            let fake = fresh(call);
            let done = fake.run(&["hook", call], "{}");
            assert!(
                text(&done.stdout).contains(&format!("args=hook {call}")) && installs(&fake) > 0,
                "{label}: hook {call} does not install: {:?} {}",
                fake.mise_log(),
                trail(&done)
            );
        }
    }
}

#[test]
fn install_repairs_a_location_without_the_executable() {
    // mise counts a directory without the executable as installed, so `where` succeeds and a plain install changes
    // nothing. Only `install` reinstalls; the guard and the other calls leave the directory alone.
    let broken = |label: &str, mode: &'static str, harness: Option<u32>| {
        let fake = Fake::new(
            label,
            Shape {
                installed: true,
                mode,
                ..DERIVED
            },
        );
        let place = fake.state.join("place/harness");
        match harness {
            Some(bits) => fs::set_permissions(&place, fs::Permissions::from_mode(bits)).expect("mode"),
            None => fs::remove_file(&place).expect("remove harness"),
        }
        fake
    };
    let forced = |fake: &Fake| {
        fake.mise_log()
            .iter()
            .filter(|line| line.contains(" install --force "))
            .count()
    };
    let installs = |fake: &Fake| fake.mise_log().iter().filter(|line| line.contains(" install ")).count();
    for (label, harness) in [("repair-missing", None), ("repair-mode", Some(0o644))] {
        let fake = broken(label, "ok", harness);
        let done = fake.run(&["hook", "guard"], &guard_input("git status"));
        assert_eq!(decision(&done), "deny", "{label}: {}", trail(&done));
        fake.run(&["hook", "session-start-tools"], "{}");
        fake.run(&["version"], "");
        assert_eq!(
            installs(&fake),
            0,
            "{label}: a call other than install reinstalled: {:?}",
            fake.mise_log()
        );
        let done = fake.run(&["install"], "");
        assert!(
            done.status.code() == Some(0) && text(&done.stdout).contains("args=install") && forced(&fake) == 1,
            "{label}: install does not reinstall and start harness: {:?} {}",
            fake.mise_log(),
            trail(&done)
        );
    }
    let fake = broken("repair-fails", "fail", None);
    let done = fake.run(&["install"], "");
    assert!(
        done.status.code() == Some(1) && text(&done.stderr).contains(NOTICE) && forced(&fake) == 1,
        "a failed reinstall does not end with the notice and 1: {}",
        trail(&done)
    );
}

#[test]
fn home_mise_is_used_when_path_has_none() {
    // If mise is not on PATH, use ~/.local/bin/mise.
    let fake = Fake::new(
        "home-mise",
        Shape {
            installed: true,
            mise: "home",
            ..DERIVED
        },
    );
    let done = fake.run(&["version"], "");
    assert!(
        text(&done.stdout).contains("args=version"),
        "does not use ~/.local/bin/mise: {:?} {:?}",
        text(&done.stdout),
        text(&done.stderr)
    );
}

#[test]
fn stuck_when_mise_cannot_install() {
    // It cannot install (no network).
    let fake = Fake::new(
        "offline",
        Shape {
            mode: "fail",
            ..DERIVED
        },
    );
    let fix = format!("{} install", fake.root.join(REL).display());
    assert_stuck("cannot install", &fake, &fix, &install_forms(&fix));
}

#[test]
fn stuck_without_mise() {
    // mise is absent. On a machine where mise exists at the fixed location bootstrap searches, this cannot be set up,
    // so it is not run.
    if let Some(path) = system_mise() {
        eprintln!("{path} exists");
        common::not_run::case("mise is in a fixed location", "the case without mise");
        return;
    }
    let fake = Fake::new(
        "no-mise",
        Shape {
            mise: "none",
            ..DERIVED
        },
    );
    let fix = format!("{} install", fake.root.join(REL).display());
    assert_stuck("mise is missing", &fake, &fix, &install_forms(&fix));
}

/// Whether to install mise with the official installer (https://mise.run) and continue in a clone without mise.
///
/// Only the CLI and `hook session-start-tools` install it. guard and the other short hooks have short timeouts, so they
/// do not install it and fail closed as before (guard denies; the other hooks return 0). The installer's output goes to
/// standard error (a hook's standard output carries JSON), `MISE_INSTALL_HELP=0` omits the guidance, and one line
/// reports the installation. The location honors `MISE_INSTALL_PATH`. If curl is absent or fails, it stops as before
/// (`stuck_without_mise` covers the failing side).
#[test]
fn mise_is_installed_only_for_cli_and_session_start_tools() {
    if let Some(path) = system_mise() {
        eprintln!("{path} exists");
        common::not_run::case("mise is in a fixed location", "the mise installation set");
        return;
    }
    let auto = Shape {
        installed: true,
        mise: "none",
        curl: "ok",
        ..DERIVED
    };
    for (label, args, stdin) in [
        ("CLI", &["version"][..], ""),
        ("hook session-start-tools", &["hook", "session-start-tools"][..], "{}"),
    ] {
        let fake = Fake::new(&format!("auto-{}", args[args.len() - 1]), auto);
        let done = fake.run(args, stdin);
        let (out, err) = (text(&done.stdout), text(&done.stderr));
        assert!(
            fake.log("curl.log") == [MISE_RUN] && fake.log("install.log") == ["help=0"],
            "{label}: mise is missing but the official installer is not started exactly once: {:?} {:?}",
            fake.log("curl.log"),
            fake.log("install.log")
        );
        assert!(
            out.contains(&format!("args={}", args.join(" "))) && !out.contains("mise: installed"),
            "{label}: does not continue with the installed mise, or the installer output got into standard output: {out:?}"
        );
        assert!(
            err.matches(INSTALLED_NOTE).count() == 1 && fake.scratch.path.join("home/.local/bin/mise").is_file(),
            "{label}: does not report in one line that it installed to ~/.local/bin/mise: {err:?}"
        );
    }
    for (label, args, stdin, want) in [
        ("guard", ["hook", "guard"], guard_input("git status"), "deny"),
        (
            "hook session-start",
            ["hook", "session-start"],
            "{}".to_string(),
            "allow",
        ),
    ] {
        let fake = Fake::new(&format!("no-auto-{}", args[1]), auto);
        let done = fake.run(&args, &stdin);
        assert!(
            fake.log("curl.log").is_empty() && decision(&done) == want && done.status.code() == Some(0),
            "{label}: a hook with a short timeout started the install, or does not fail closed: {:?} {} {}",
            fake.log("curl.log"),
            decision(&done),
            trail(&done)
        );
    }
    let fake = Fake::new("auto-path", auto);
    let place = fake.scratch.path.join("elsewhere/mise");
    let done = fake.run_with(
        &["version"],
        "",
        &fake.root,
        &[("MISE_INSTALL_PATH", place.display().to_string())],
    );
    let err = text(&done.stderr);
    assert!(
        place.is_file() && text(&done.stdout).contains("args=version") && err.contains(&place.display().to_string()),
        "does not install to and use the MISE_INSTALL_PATH location: {:?} {err:?}",
        text(&done.stdout)
    );
    let fake = Fake::new("no-curl", Shape { curl: "none", ..auto });
    let done = fake.run(&["version"], "");
    assert!(
        done.status.code() == Some(1) && text(&done.stderr).contains(NOTICE),
        "a clone without curl does not print the install command and stop with 1 as before: {:?} {:?}",
        done.status.code(),
        text(&done.stderr)
    );
}

// --- Shape of the harness repository  -------------------------------------------------
//
// It passes the call to target/debug/harness, and builds only for the CLI and `hook session-start-tools` when it is
// stale or absent. The other hooks do not build.

#[test]
fn harness_repo_fresh_build_is_used_without_building() {
    // A fresh build. It passes the call on without building (without launching mise).
    let fake = Fake::new("harness", HARNESS);
    let done = fake.run(&["check", "--harness"], "");
    let out = text(&done.stdout);
    assert!(
        out.contains("args=check --harness") && out.contains("pythonpath=unset"),
        "the harness repository does not pass the call to target/debug/harness: {out:?} {:?}",
        text(&done.stderr)
    );
    assert!(
        fake.mise_log().is_empty(),
        "started mise although the build is new: {:?}",
        fake.mise_log()
    );
    // The timestamp of the input directory itself (it changes when entries are added or removed) and the __pycache__
    // that Python writes do not count toward staleness.
    write_exec(
        &fake.root.join("src/agents_harness/__pycache__/cli.cpython-312.pyc"),
        "x",
    );
    fs::create_dir(fake.root.join("crates/agents-harness/new-dir")).expect("directory");
    fake.run(&["version"], "");
    assert!(
        fake.mise_log().is_empty(),
        "counted a directory timestamp or __pycache__ as staleness and built: {:?}",
        fake.mise_log()
    );
}

#[test]
fn harness_repo_stale_build_is_built_only_by_the_cli() {
    // A stale build (one input was touched). guard and the other hooks pass the call to the current executable without
    // building.
    let fake = Fake::new("harness-stale", HARNESS);
    touch(&fake.root.join(BUILD_INPUTS[0]));
    for (args, stdin) in [
        (["hook", "guard"], guard_input("git status")),
        (["hook", "session-start"], "{}".to_string()),
    ] {
        let done = fake.run(&args, &stdin);
        let out = text(&done.stdout);
        assert!(
            fake.mise_log().is_empty() && out.contains(&format!("args={}", args.join(" "))),
            "{}: with a stale build, built first or does not pass the call to the current executable: {:?} {out:?} {}",
            args.join(" "),
            fake.mise_log(),
            trail(&done)
        );
    }
    // The CLI builds in the clone with GIT_* removed and then passes the call on (so build.rs does not read the
    // temporary index of the pre-commit check).
    let done = fake.run_with(
        &["check", "hook"],
        "",
        &fake.root,
        &[
            (
                "GIT_INDEX_FILE",
                fake.root.join(".git/next-index").display().to_string(),
            ),
            ("GIT_DIR", ".git".to_string()),
        ],
    );
    let out = text(&done.stdout);
    assert!(
        fake.mise_log() == [format!("{} {BUILD_CMD}", fake.root.display())] && out.contains("args=check hook"),
        "the CLI does not rebuild a stale build in the clone before passing the call on: {:?} {out:?} {:?}",
        fake.mise_log(),
        text(&done.stderr)
    );
    assert_eq!(
        fake.log("build-env.log"),
        ["unset unset"],
        "passed GIT_INDEX_FILE or GIT_DIR to the build"
    );
    // After the build the executable is fresh, so the next CLI call does not build.
    fake.run(&["version"], "");
    assert_eq!(
        fake.mise_log().len(),
        1,
        "the CLI after the build built again: {:?}",
        fake.mise_log()
    );
}

#[test]
fn harness_repo_session_start_tools_builds() {
    // hook session-start-tools (the start of a session) builds.
    let fake = Fake::new("harness-tools", HARNESS);
    touch(&fake.root.join(BUILD_INPUTS[2]));
    let done = fake.run(&["hook", "session-start-tools"], "{}");
    let out = text(&done.stdout);
    assert!(
        fake.mise_log() == [format!("{} {BUILD_CMD}", fake.root.display())]
            && out.contains("args=hook session-start-tools"),
        "hook session-start-tools does not rebuild a stale build before passing the call on: {:?} {out:?} {}",
        fake.mise_log(),
        trail(&done)
    );
}

#[test]
fn harness_repo_missing_build_is_built_for_the_cli() {
    // A CLI call with no executable builds and then passes the call on.
    let fake = Fake::new(
        "harness-unbuilt",
        Shape {
            built: false,
            ..HARNESS
        },
    );
    let done = fake.run(&["version"], "");
    let out = text(&done.stdout);
    assert!(
        fake.mise_log() == [format!("{} {BUILD_CMD}", fake.root.display())] && out.contains("args=version"),
        "the CLI without an executable does not build before passing the call on: {:?} {out:?} {:?}",
        fake.mise_log(),
        text(&done.stderr)
    );
}

#[test]
fn harness_repo_build_failure() {
    // The build fails. The CLI prints how to fix it and returns 1 without passing the call to the current (stale)
    // executable; session-start-tools reports it and continues.
    let fake = Fake::new(
        "harness-broken",
        Shape {
            build: "fail",
            ..HARNESS
        },
    );
    touch(&fake.root.join(BUILD_INPUTS[1]));
    let fix = harness_fix(&fake);
    let done = fake.run(&["version"], "");
    let (out, err) = (text(&done.stdout), text(&done.stderr));
    assert!(
        done.status.code() == Some(1) && err.contains(&format!("直し方: {fix}{ON_OWN_JA}")) && !out.contains("args="),
        "the CLI whose build failed does not print the fix and exit with 1: {:?} {out:?} {err:?}",
        done.status.code()
    );
    let done = fake.run(&["hook", "session-start-tools"], "{}");
    let (out, err) = (text(&done.stdout), text(&done.stderr));
    assert!(
        done.status.code() == Some(0) && err.contains(&fix) && out.contains("args=hook session-start-tools"),
        "session-start-tools whose build failed does not report it and continue: {:?} {out:?} {err:?}",
        done.status.code()
    );
}

/// The clone where `install` cannot install, so bootstrap cannot start harness, and the English text of its notice.
fn offline_fake(label: &str) -> (Fake, String) {
    let fake = Fake::new(
        label,
        Shape {
            mode: "fail",
            ..DERIVED
        },
    );
    let fix = format!("{} install", fake.root.join(REL).display());
    let english = format!(
        "cannot start harness (mise is missing, or the pinned version is not installed). Install command: {fix}{ON_OWN_EN}"
    );
    (fake, english)
}

/// The empty pin variable (it is treated as absent, so the other variables decide the language).
fn unset() -> (&'static str, String) {
    (common::LANG_ENV, String::new())
}

/// The environments that name English.
fn english_envs() -> [Vec<(&'static str, String)>; 3] {
    [
        vec![
            (common::LANG_ENV, "en".to_string()),
            ("LC_ALL", "ja_JP.UTF-8".to_string()),
        ],
        vec![
            unset(),
            ("LC_ALL", "en_US.UTF-8".to_string()),
            ("LANG", "ja_JP.UTF-8".to_string()),
        ],
        vec![unset(), ("LC_MESSAGES", "en_GB.UTF-8".to_string())],
    ]
}

/// The environments that name no language (C.UTF-8, an unsupported language in the higher-priority variable).
fn unindicated_envs() -> [Vec<(&'static str, String)>; 2] {
    [
        vec![unset(), ("LANG", "C.UTF-8".to_string())],
        vec![
            unset(),
            ("LC_ALL", "fr_FR.UTF-8".to_string()),
            ("LANG", "ja_JP.UTF-8".to_string()),
        ],
    ]
}

/// The environments that name Japanese.
fn japanese_envs() -> [Vec<(&'static str, String)>; 2] {
    [
        vec![unset(), ("LANG", "ja_JP.UTF-8".to_string())],
        vec![
            (common::LANG_ENV, "ja".to_string()),
            ("LC_ALL", "en_US.UTF-8".to_string()),
        ],
    ]
}

fn assert_cli_english(fake: &Fake, english: &str, extra: &[(&str, String)]) {
    let done = fake.run_with(&["version"], "", &fake.root, extra);
    let err = text(&done.stderr);
    assert!(
        done.status.code() == Some(1) && err.contains(english) && !err.contains(NOTICE),
        "{extra:?}: the CLI notice is not in English: {err}"
    );
}

fn assert_cli_japanese(fake: &Fake, english: &str, extra: &[(&str, String)]) {
    let done = fake.run_with(&["version"], "", &fake.root, extra);
    let err = text(&done.stderr);
    assert!(
        done.status.code() == Some(1) && err.contains(NOTICE) && !err.contains(english),
        "{extra:?}: the CLI notice is not in Japanese: {err}"
    );
}

/// The JSON that guard prints for `git status` (a deny, since harness cannot start).
fn guard_answer(fake: &Fake, extra: &[(&str, String)]) -> serde_json::Value {
    let done = fake.run_with(&["hook", "guard"], &guard_input("git status"), &fake.root, extra);
    serde_json::from_slice(&done.stdout)
        .unwrap_or_else(|err| panic!("{extra:?}: the guard output is not JSON ({err}): {}", trail(&done)))
}

// Display language. bootstrap's notices are in English, looking at AGENTS_HARNESS_LANG → LC_ALL →
// LC_MESSAGES → LANG in the same order as the executable (the settings are not read). The passing examples stay in
// Japanese for an environment that names no language and for an environment where a higher-priority variable names an
// unsupported language (it does not fall through to the lower variables). The Japanese text itself is covered by
// stuck_when_mise_cannot_install and harness_repo_build_failure (fixed to ja).
#[test]
fn notices_are_english_in_an_english_environment() {
    let (fake, english) = offline_fake("offline-lang-english");
    for extra in &english_envs() {
        assert_cli_english(&fake, &english, extra);
        let parsed = guard_answer(&fake, extra);
        assert_eq!(parsed["hookSpecificOutput"]["permissionDecision"], "deny", "{extra:?}");
        assert_eq!(
            parsed["hookSpecificOutput"]["permissionDecisionReason"],
            format!("{english}{AGAIN_EN}"),
            "{extra:?}"
        );
    }
}

// With an environment that names no language (C.UTF-8, an unsupported language) and no setting, the default is
// English; an environment that names Japanese gives Japanese (the pair).
#[test]
fn notices_default_to_english_and_follow_a_japanese_environment() {
    let (fake, english) = offline_fake("offline-lang-default");
    for extra in &unindicated_envs() {
        assert_cli_english(&fake, &english, extra);
    }
    for extra in &japanese_envs() {
        assert_cli_japanese(&fake, &english, extra);
    }
}

// If the [language] repository setting (the one-line form init writes) is ja, the notice and guard's deny text are
// in Japanese when the environment names no language (same order as the executable). If the environment names
// a language, that takes precedence.
#[test]
fn repository_setting_decides_the_notice_language_when_the_environment_is_silent() {
    let (fake, english) = offline_fake("offline-lang-setting");
    common::write(
        &fake.root,
        ".config/agent-harness.toml",
        "[linters]\ninstall = false\n\n[language]\n# 注釈\nrepository = \"ja\"\n",
    );
    for extra in &unindicated_envs() {
        assert_cli_japanese(&fake, &english, extra);
        let parsed = guard_answer(&fake, extra);
        let reason = parsed["hookSpecificOutput"]["permissionDecisionReason"]
            .as_str()
            .unwrap_or("");
        assert!(
            reason.starts_with(NOTICE),
            "{extra:?}: the guard deny is not in Japanese: {reason}"
        );
        let named = format!("{} install{ON_OWN_JA}{AGAIN_JA}", fake.root.join(REL).display());
        assert!(
            reason.ends_with(&named),
            "{extra:?}: the guard deny does not say to run the command on its own: {reason}"
        );
    }
    assert_cli_english(&fake, &english, &[unset(), ("LANG", "en_US.UTF-8".to_string())]);
}

// Passing example (the pair of the test above): a repository key in another section is not read (it is not the
// settings' language line, so the default English applies).
#[test]
fn repository_key_in_another_section_is_not_read_for_the_notice_language() {
    let (fake, english) = offline_fake("offline-lang-section");
    common::write(
        &fake.root,
        ".config/agent-harness.toml",
        "[docs]\nrepository = \"ja\"\n",
    );
    assert_cli_english(&fake, &english, &unindicated_envs()[0]);
}

// The notice when the harness repository cannot be built.
#[test]
fn build_failure_notice_follows_the_language() {
    let fake = Fake::new(
        "harness-broken-lang",
        Shape {
            build: "fail",
            ..HARNESS
        },
    );
    touch(&fake.root.join(BUILD_INPUTS[1]));
    let done = fake.run_with(&["version"], "", &fake.root, &english_envs()[0]);
    let err = text(&done.stderr);
    assert!(
        done.status.code() == Some(1)
            && err.contains(&format!(
                "cannot build harness (mise is missing, or cargo build failed). To fix: {}{ON_OWN_EN}",
                harness_fix(&fake)
            )),
        "the notice that it cannot build is not in English: {err}"
    );
}

#[test]
fn harness_repo_stuck_without_a_build() {
    // There is no executable and the build also fails. It fails closed, and guard lets through only the install command
    // (bootstrap's install) and the build command.
    let fake = Fake::new(
        "harness-stuck",
        Shape {
            built: false,
            build: "fail",
            ..HARNESS
        },
    );
    let fix = harness_fix(&fake);
    assert_stuck("no harness build", &fake, &fix, &harness_forms(&fix));
}

#[test]
fn harness_repo_install_builds_and_points_hooks_path() {
    // A clone where, at the start of the session, there was no build and core.hooksPath could not be pointed: type the
    // install command that guard lets through (bootstrap's install). bootstrap builds first
    // because there is no executable, and install only points core.hooksPath without installing. The executable that
    // the fake mise's build places is made a link to the built binary.
    let fake = Fake::new(
        "harness-install",
        Shape {
            built: false,
            build: "link",
            ..HARNESS
        },
    );
    common::built::link_built(&fake.state.join("recorder"));
    let hook = harness_repo_with_tracked_hook(&fake);
    let done = fake.run(&["install"], "");
    let out = text(&done.stdout);
    assert!(
        done.status.code() == Some(0)
            && fake.mise_log() == [format!("{} {BUILD_CMD}", fake.root.display())]
            && out.contains("ハーネスのリポジトリではインストールしない"),
        "install in the harness repository does not build and then pass the call to the built executable: {:?} {:?} {out:?} {}",
        fake.mise_log(),
        done.status.code(),
        trail(&done)
    );
    // Passing example: in a clone where pointing is allowed (a tracked hook exists, core.hooksPath is unset, and there
    // are no other hooks), it points.
    assert!(
        out.contains("core.hooksPath を src/agents_harness/githooks にした"),
        "the one line for pointing it is missing: {out:?}"
    );
    assert_eq!(
        hooks_path_of(&fake.root),
        "src/agents_harness/githooks",
        "install in the harness repository does not point core.hooksPath"
    );
    // The second run neither builds nor re-points (it already points).
    let done = fake.run(&["install"], "");
    assert!(
        fake.mise_log().len() == 1 && !text(&done.stdout).contains("core.hooksPath を"),
        "the second install rebuilt or pointed it again: {:?} {:?}",
        fake.mise_log(),
        text(&done.stdout)
    );
    assert!(hook.is_file(), "the tracked hook is missing");
}

#[test]
fn harness_repo_install_leaves_hooks_path_when_not_allowed() {
    // Failing example: in a clone with another hook in .git/hooks, install does not point (pointing would stop that hook
    // from running; the decision is made in one place, githooks::decide). The executable is a link to the built binary,
    // whose time (that of the build) is newer than the inputs, so no build intervenes. Its time is not set: it is the built
    // binary's own.
    let fake = Fake::new("harness-install-other", HARNESS);
    let built = fake.root.join(BUILT);
    common::built::link_built(&built);
    harness_repo_with_tracked_hook(&fake);
    let other = fake.root.join(".git/hooks/commit-msg");
    write_exec(&other, "#!/bin/sh\nexit 0\n");
    let done = fake.run(&["install"], "");
    let out = text(&done.stdout);
    assert!(
        done.status.code() == Some(0)
            && fake.mise_log().is_empty()
            && out.contains("ハーネスのリポジトリではインストールしない")
            && !out.contains("core.hooksPath を"),
        "install in a clone with another hook does not end with only the one line that it does not install: {:?} {out:?} {}",
        fake.mise_log(),
        trail(&done)
    );
    assert_eq!(
        hooks_path_of(&fake.root),
        "",
        "install pointed core.hooksPath in a clone with another hook"
    );
    // Removing the other hook makes it point in the same clone (it did not point because the other hook existed).
    fs::remove_file(&other).expect("cannot remove the other hook");
    let done = fake.run(&["install"], "");
    assert_eq!(
        hooks_path_of(&fake.root),
        "src/agents_harness/githooks",
        "not a clone where it may be pointed (this group checks nothing): {:?} {}",
        text(&done.stdout),
        trail(&done)
    );
}

/// Turns the fake clone of the harness repository form into a git clone and places a tracked hook (core.hooksPath is
/// unset). The hook is also a build input, so it gets an old timestamp. Returns the path of the hook that was placed.
fn harness_repo_with_tracked_hook(fake: &Fake) -> PathBuf {
    common::git(&fake.root, &["init", "-q", "."]);
    let hook = fake.root.join("src/agents_harness/githooks/pre-commit");
    write_exec(
        &hook,
        "#!/bin/sh\nexec \"$(dirname \"$0\")/../bin/bootstrap\" check hook\n",
    );
    set_mtime(&hook, OLD_TIME);
    hook
}

// // --- The real mise  -----------------------------------------------------------------------------------------

/// Launches the delivered bootstrap from `cwd` with only the closed mise's environment.
fn run_real(mise: &ClosedMise, tree: &DerivedTree, args: &[&str], stdin: &str, cwd: &Path) -> Output {
    let mut command = Command::new(tree.root.join(REL));
    command
        .args(args)
        .current_dir(cwd)
        .env_clear()
        .envs(crate::common::profile_env())
        .env(common::LANG_ENV, common::LANG_JA);
    for (key, value) in &mise.env {
        command.env(key, value);
    }
    output_of(&mut command, stdin)
}

#[test]
fn real_mise_with_a_conflicted_pin_still_starts_guard_that_blocks_what_it_blocked() {
    // The real mise cannot read a conf.d with a conflict mark, even with a version named (the failing example of
    // bootstrap's last resort). The guard that starts keeps its rules: what it allowed before (stopping the rebase,
    // skipping the commit, reading the state, editing another file) passes, and what it blocked (`git add -A`, rewriting
    // the pin file, even by taking one side of the conflict) is blocked.
    let Some(mise) = ClosedMise::new("bootstrap-real-conflict") else {
        return;
    };
    let tree = DerivedTree::build(&mise, VERSION);
    write_exec(&tree.root.join(REL), &bootstrap_text());
    mise.install(VERSION);
    common::write(&tree.root, CONF_D, &conflicted_pin(VERSION, "v0.0.1"));
    let root = tree.root.clone();
    for command in [
        "git rebase --abort",
        "git rebase --skip",
        "git merge --abort",
        "git status",
        "git add -- docs/a.md",
    ] {
        let done = run_real(&mise, &tree, &["hook", "guard"], &guard_input(command), &root);
        assert_eq!(decision(&done), "allow", "{command}: {}", trail(&done));
    }
    let done = run_real(&mise, &tree, &["hook", "guard"], &write_input(), &root);
    assert_eq!(decision(&done), "allow", "writing another file: {}", trail(&done));
    for command in [
        "git add -A".to_string(),
        format!("git checkout --theirs -- {CONF_D}"),
        format!("git restore --source=origin/main -- {CONF_D}"),
        format!("rm {CONF_D}"),
    ] {
        let done = run_real(&mise, &tree, &["hook", "guard"], &guard_input(&command), &root);
        assert_eq!(decision(&done), "deny", "{command}: {}", trail(&done));
    }
}

#[test]
fn real_mise_guard_asks_nothing_of_the_network() {
    // For a version that is not installed, `mise where` asks GitHub for the list of versions, and on a network that does
    // not answer it waits past the guard's timeout, which lets the call through. The guard therefore looks up offline,
    // without the v: offline, mise does not resolve a v-prefixed version in a tool directory without backend records.
    // Outgoing requests go to a proxy that only counts them.
    let Some(mise) = ClosedMise::new("bootstrap-real-guard-offline") else {
        return;
    };
    let tree = DerivedTree::build(&mise, VERSION);
    write_exec(&tree.root.join(REL), &bootstrap_text());
    let proxy = common::CountingProxy::start();
    let env = mise.online_env(&proxy.url);
    let guard = || run_env(&env, &tree.root, &["hook", "guard"], &guard_input("git status"));
    let pin = fs::read_to_string(tree.root.join(CONF_D)).expect("conf.d");
    let conflicted = conflicted_pin(VERSION, "v0.0.1");
    for (label, conf) in [("pinned", &pin), ("conflicted", &conflicted)] {
        common::write(&tree.root, CONF_D, conf);
        let done = guard();
        assert_eq!(decision(&done), "deny", "{label}: {}", trail(&done));
        assert_eq!(
            proxy.settled(),
            0,
            "{label}: the guard went to the network: {}",
            trail(&done)
        );
    }
    // The pair: the same guard starts an installed version, with and without mise's two backend records.
    mise.install(VERSION);
    let place = mise.place(VERSION);
    let tool = place.parent().expect("tool directory");
    for records in [true, false] {
        if !records {
            fs::remove_file(tool.join(".mise.backend.toml")).expect("backend record of the tool");
            let _ = fs::remove_file(tool.parent().expect("installs").join(".mise-installs.toml"));
        }
        for (label, conf) in [("pinned", &pin), ("conflicted", &conflicted)] {
            common::write(&tree.root, CONF_D, conf);
            let done = guard();
            assert_eq!(decision(&done), "allow", "{label}, records {records}: {}", trail(&done));
        }
    }
    assert_eq!(proxy.settled(), 0, "installed: the guard went to the network");
}

#[test]
fn real_mise_starts_the_pinned_version() {
    let Some(mise) = ClosedMise::new("bootstrap-real") else {
        return;
    };
    // A clone in the derived repository form with the built binary placed in the closed mise's github location, and the
    // single pin line in conf.d (written by DerivedTree::build) and bootstrap placed.
    let tree = DerivedTree::build(&mise, VERSION);
    write_exec(&tree.root.join(REL), &bootstrap_text());
    mise.install(VERSION);
    let root = tree.root.clone();
    let done = run_real(&mise, &tree, &["version"], "", &root);
    assert!(
        done.status.code() == Some(0) && text(&done.stdout).contains(VERSION),
        "version does not answer with the pinned version: {:?} {:?} {:?}",
        done.status.code(),
        text(&done.stdout),
        text(&done.stderr).chars().take(200).collect::<String>()
    );
    let started = Instant::now();
    let done = run_real(&mise, &tree, &["hook", "guard"], &guard_input("git add -A"), &root);
    let spent = started.elapsed();
    assert_eq!(
        decision(&done),
        "deny",
        "the guard of the installed clone does not deny git add -A: {}",
        trail(&done)
    );
    assert!(
        spent < GUARD_TIMEOUT / 2,
        "the guard starts slowly: {spent:?} > {:?}",
        GUARD_TIMEOUT / 2
    );
    let done = run_real(&mise, &tree, &["hook", "guard"], &guard_input("git status"), &root);
    assert_eq!(
        decision(&done),
        "allow",
        "the guard of the installed clone does not allow git status: {}",
        trail(&done)
    );
    // Even if a fake agents_harness exists in the cwd, the pinned version's guard runs (the executable does not
    // read the fake directory, and this also checks that the location can be found even when the cwd changes).
    let sub = root.join("sub");
    for place in [&root, &sub] {
        common::write(place, "agents_harness/__init__.py", "");
        common::write(place, "agents_harness/__main__.py", "import sys\nsys.exit(9)\n");
    }
    for (label, cwd) in [("root", &root), ("subdirectory", &sub)] {
        let done = run_real(&mise, &tree, &["hook", "guard"], &guard_input("git add -A"), cwd);
        assert_eq!(
            decision(&done),
            "deny",
            "with a fake agents_harness in the {label}, the guard does not stop git add -A: {}",
            trail(&done)
        );
    }
    // Make it the form where the pinned version is not installed (remove mise's location). It fails closed.
    fs::remove_dir_all(mise.place(VERSION)).expect("cannot remove the location");
    let done = run_real(&mise, &tree, &["version"], "", &root);
    let err = text(&done.stderr);
    assert!(
        done.status.code() == Some(1) && err.contains("install"),
        "the CLI after the removal does not print the install command and exit with 1: {:?} {err:?}",
        done.status.code()
    );
    let done = run_real(&mise, &tree, &["hook", "guard"], &guard_input("git status"), &root);
    assert_eq!(
        decision(&done),
        "deny",
        "the guard after the removal does not deny: {}",
        trail(&done)
    );
}

#[test]
fn real_mise_where_names_the_version_and_stays_inside() {
    // A clone that declares a tool with no pin (a github-backend tool that is not installed, with
    // latest). `mise where github:Vaduz/agents-harness` without a version resolves the versions of all the clone's tools
    // and queries the outside for that tool's version. bootstrap launches where with the conf.d version, so nothing
    // goes outside.
    let Some(mise) = ClosedMise::new("bootstrap-real-pin") else {
        return;
    };
    let tree = DerivedTree::build(&mise, VERSION);
    write_exec(&tree.root.join(REL), &bootstrap_text());
    mise.install(VERSION);
    common::write(
        &tree.root,
        ".config/mise.toml",
        "[tools]\n\"github:jqlang/jq\" = \"latest\"\n",
    );
    // To see whether it goes outside, remove MISE_OFFLINE and direct all outbound requests to the proxy that only
    // counts them.
    let proxy = CountingProxy::start();
    let env = mise.online_env(&proxy.url);
    // Failing example: `where` without a version tries to go outside (the counting proxy sees the request). If it is 0,
    // mise no longer resolves this tool's version, so replace it with another tool that goes outside.
    let mut command = Command::new(&mise.mise);
    command
        .args(["where", TOOL])
        .current_dir(&tree.root)
        .env_clear()
        .envs(crate::common::profile_env())
        .envs(env.iter().map(|(key, value)| (key, value)));
    let done = output_of(&mut command, "");
    let reached = proxy.settled();
    assert!(
        reached > 0,
        "where without a version does not try to reach outside (0 connections to the counting proxy): {}",
        trail(&done)
    );
    // Passing example: bootstrap's guard runs with `where` given a version and returns deny without going outside.
    let mut command = Command::new(tree.root.join(REL));
    command
        .args(["hook", "guard"])
        .current_dir(&tree.root)
        .env_clear()
        .envs(crate::common::profile_env())
        .env(common::LANG_ENV, common::LANG_JA)
        .envs(env.iter().map(|(key, value)| (key, value)));
    let done = output_of(&mut command, &guard_input("git add -A"));
    assert_eq!(
        decision(&done),
        "deny",
        "the guard of a clone that declares a tool without a pin does not deny git add -A: {}",
        trail(&done)
    );
    assert_eq!(
        proxy.settled() - reached,
        0,
        "the guard of bootstrap tried to reach outside (started where without a version)"
    );
}

/// The number of seconds to delay the installation and the number of seconds session-start is allowed (standing in for
/// the wiring's timeout; shorter than the wait, to create the form where it is cut off mid-installation). The seconds
/// allowed for session-start-tools are long enough for the wait and the processing after installation.
const SLOW_INSTALL: u64 = 2;
const SHORT_HOOK: u64 = 1;
const LONG_HOOK: u64 = 120;

/// Launches the delivered bootstrap's `hook <name>` from `cwd` in the closed mise's environment (`env`), with an upper
/// limit of `limit` seconds (coreutils timeout; at the limit it stops the whole process group). The SessionStart
/// payload is passed on standard input.
fn session_hook(env: &[(String, String)], cwd: &Path, name: &str, limit: u64) -> Output {
    let payload = serde_json::json!({
        "session_id": "first-session",
        "hook_event_name": "SessionStart",
        "source": "startup",
        "cwd": cwd.display().to_string(),
    })
    .to_string();
    let mut command = Command::new("timeout");
    command
        .args(["-k", "1", &limit.to_string()])
        .arg(cwd.join(REL))
        .args(["hook", name])
        .current_dir(cwd)
        .env_clear()
        .envs(crate::common::profile_env())
        .env(common::LANG_ENV, common::LANG_JA)
        .env("CLAUDE_PROJECT_DIR", cwd);
    for (key, value) in env {
        command.env(key, value);
    }
    output_of(&mut command, &payload)
}

#[test]
fn first_session_points_hooks_path_after_a_slow_install() {
    // The first session of a new clone that needs installation. Even if finishing the
    // installation of the pinned version takes longer than session-start's limit, core.hooksPath gets pointed within
    // that session. before the fix only session-start pointed it; it was cut off mid-installation, so it was not pointed
    // until the second session.
    let Some(mise) = ClosedMise::new("bootstrap-first-session") else {
        return;
    };
    let tree = DerivedTree::init(&mise, VERSION, &[], true);
    // A new clone (core.hooksPath does not come with a clone).
    let clone = mise.scratch.path.join("clone");
    let done = Command::new("git")
        .args(["clone", "-q"])
        .arg(&tree.root)
        .arg(&clone)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .expect("git");
    assert!(done.status.success(), "git clone failed: {}", text(&done.stderr));
    let hooks_path = || {
        let done = Command::new("git")
            .args(["config", "--get", "core.hooksPath"])
            .current_dir(&clone)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .output()
            .expect("git");
        text(&done.stdout).trim().to_string()
    };
    assert_eq!(hooks_path(), "", "the new clone has core.hooksPath set");
    // Make it the form where the pinned version is not installed (move the location aside), and put at the front of
    // PATH a wrapper that waits only for `mise install <harness>` (without a version or with the pinned version
    // appended; bootstrap appends the version) and then restores the location (the closed mise does not go on the
    // network, so this stands in for installation). Everything else is passed to the real mise.
    let place = mise.place(VERSION);
    let staged = mise.scratch.path.join("staged");
    fs::rename(&place, &staged).expect("cannot move the location");
    let wrap = mise.scratch.path.join("slow-mise");
    common::fake_bin(
        &wrap,
        "mise",
        &format!(
            "case \"$1 $2\" in 'install {TOOL}'|'install {TOOL}@{VERSION}')\n  sleep {SLOW_INSTALL}\n  mv '{}' '{}' 2>/dev/null\n  exit 0;;\nesac\nexec '{}' \"$@\"",
            staged.display(),
            place.display(),
            mise.mise.display()
        ),
    );
    let env: Vec<(String, String)> = mise
        .env
        .iter()
        .map(|(key, value)| {
            if key == "PATH" {
                (key.clone(), format!("{}:{value}", wrap.display()))
            } else {
                (key.clone(), value.clone())
            }
        })
        .collect();
    // As in the wiring, launch the 2 SessionStart hooks in parallel.
    let (start, tools) = std::thread::scope(|scope| {
        let start =
            crate::common::parallel::spawn_named(scope, || session_hook(&env, &clone, "session-start", SHORT_HOOK));
        let tools = crate::common::parallel::spawn_named(scope, || {
            session_hook(&env, &clone, "session-start-tools", LONG_HOOK)
        });
        (
            start.join().expect("the session-start thread panicked"),
            tools.join().expect("the session-start-tools thread panicked"),
        )
    });
    // If it was not cut off, the setup is not one where the installation is waited for (this group checks nothing).
    assert_eq!(
        start.status.code(),
        Some(124),
        "session-start was not cut off during the install: {:?} {:?}",
        text(&start.stdout),
        text(&start.stderr)
    );
    assert_eq!(
        tools.status.code(),
        Some(0),
        "session-start-tools does not exit with 0: {:?}",
        text(&tools.stderr)
    );
    assert!(
        place.join("harness").is_file(),
        "the wrapper did not restore the location"
    );
    assert_eq!(
        hooks_path(),
        ".agents/harness/githooks",
        "core.hooksPath is not pointed in the first session: {:?} {:?}",
        text(&tools.stdout),
        text(&tools.stderr)
    );
    let said: serde_json::Value =
        serde_json::from_slice(&tools.stdout).expect("the session-start-tools output is not JSON");
    assert!(
        said["systemMessage"]
            .as_str()
            .is_some_and(|message| message.contains("core.hooksPath を .agents/harness/githooks にした")),
        "does not report that it pointed it: {said}"
    );
}

/// Launches the delivered bootstrap from `cwd` with only the environment `env` (`CLAUDE_PROJECT_DIR` is `cwd`).
fn run_env(env: &[(String, String)], cwd: &Path, args: &[&str], stdin: &str) -> Output {
    let mut command = Command::new(cwd.join(REL));
    command
        .args(args)
        .current_dir(cwd)
        .env_clear()
        .envs(crate::common::profile_env())
        .env(common::LANG_ENV, common::LANG_JA)
        .env("CLAUDE_PROJECT_DIR", cwd);
    for (key, value) in env {
        command.env(key, value);
    }
    output_of(&mut command, stdin)
}

/// `env` with only PATH replaced by `path`.
fn with_path(env: &[(String, String)], path: String) -> Vec<(String, String)> {
    env.iter()
        .map(|(key, value)| {
            let value = if key == "PATH" { path.clone() } else { value.clone() };
            (key.clone(), value)
        })
        .collect()
}

/// The new clone of the group where installation succeeds in the middle of a session: a git clone of an initialized
/// clone (`clone`), whose pinned version is moved aside (`staged`, put back to `place` by the installation).
struct MidSession {
    mise: ClosedMise,
    clone: PathBuf,
    place: PathBuf,
    staged: PathBuf,
}

impl MidSession {
    /// None on a machine that cannot set up the form that starts without mise (reports why).
    fn new() -> Option<MidSession> {
        if let Some(path) = system_mise() {
            eprintln!("{path} exists");
            common::not_run::case("mise is in a fixed location", "the set that starts without mise");
            return None;
        }
        let mise = ClosedMise::new("bootstrap-mid-session")?;
        let tree = DerivedTree::init(&mise, VERSION, &[], true);
        // A new clone (core.hooksPath does not come with a clone).
        let clone = mise.scratch.path.join("clone");
        let done = Command::new("git")
            .args(["clone", "-q"])
            .arg(&tree.root)
            .arg(&clone)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .output()
            .expect("git");
        assert!(done.status.success(), "git clone failed: {}", text(&done.stderr));
        assert_eq!(hooks_path_of(&clone), "", "the new clone has core.hooksPath set");
        // Make it the form where the pinned version is not installed (move the location aside).
        let place = mise.place(VERSION);
        let staged = mise.scratch.path.join("staged");
        fs::rename(&place, &staged).expect("cannot move the location");
        Some(MidSession {
            mise,
            clone,
            place,
            staged,
        })
    }

    /// The environment with PATH replaced by `path`.
    fn env_with_path(&self, path: String) -> Vec<(String, String)> {
        with_path(&self.mise.env, path)
    }

    /// The PATH of the closed mise.
    fn path(&self) -> String {
        self.mise
            .env
            .iter()
            .find(|(key, _)| key == "PATH")
            .map(|(_, value)| value.clone())
            .expect("PATH")
    }

    /// First half: a PATH with neither mise nor curl (a location with only tools; the closed HOME has no
    /// `~/.local/bin/mise`). session-start-tools cannot launch, prints one line, and exits 0; guard lets through only the
    /// install command; `install` prints the reason and the install command and exits 1; core.hooksPath is not set.
    fn stuck_without_mise_or_curl(&self) {
        let clone = &self.clone;
        let bare = self.env_with_path(tools_only(&self.mise.scratch.path).display().to_string());
        let payload = serde_json::json!({
            "session_id": "mid-session",
            "hook_event_name": "SessionStart",
            "source": "startup",
            "cwd": clone.display().to_string(),
        })
        .to_string();
        let done = run_env(&bare, clone, &["hook", "session-start-tools"], &payload);
        assert!(
            done.status.code() == Some(0) && text(&done.stderr).contains(NOTICE),
            "session-start-tools with neither mise nor curl does not report one line and exit with 0: {:?} {:?}",
            done.status.code(),
            text(&done.stderr)
        );
        for (want, command) in [("deny", "git status".to_string()), ("allow", format!("{REL} install"))] {
            let done = run_env(&bare, clone, &["hook", "guard"], &guard_input(&command));
            assert_eq!(
                decision(&done),
                want,
                "guard with neither mise nor curl: {command} {}",
                trail(&done)
            );
        }
        let fix = format!("{} install", clone.join(REL).display());
        let done = run_env(&bare, clone, &["install"], "");
        let err = text(&done.stderr);
        assert!(
            done.status.code() == Some(1) && err.contains(NOTICE) && err.contains(&fix),
            "install with neither mise nor curl does not print the reason and the install command and exit with 1: {:?} {err:?}",
            done.status.code()
        );
        assert_eq!(
            hooks_path_of(clone),
            "",
            "core.hooksPath is set although harness cannot be started"
        );
    }
}

// A new clone where installation succeeded in the middle of a session. At the start of the session there is neither
// mise nor curl, so harness cannot be launched (the first half: what `stuck_without_mise_or_curl` checks, and the
// install that fails).
#[test]
fn install_mid_session_is_stuck_without_mise_or_curl() {
    let Some(session) = MidSession::new() else {
        return;
    };
    session.stuck_without_mise_or_curl();
}

// The second half of the same clone. When mise is installed later, with the install command guard lets through
// (bootstrap's install), core.hooksPath is pointed within that session. before the fix, bootstrap ended with 0 without
// passing install to harness, so although guard let it through, core.hooksPath was not pointed until the next session.
// The stuck attempts of the first half come first, as in the session (the pair of the test above).
#[test]
fn install_mid_session_points_hooks_path() {
    let Some(session) = MidSession::new() else {
        return;
    };
    session.stuck_without_mise_or_curl();
    let (mise, clone, place) = (&session.mise, &session.clone, &session.place);
    // The form where the user installed mise (mise is added to PATH). Only for `mise install <harness>` (without a
    // version or with the pinned version appended) put at the front the wrapper that restores the location (the closed
    // mise does not go on the network, so this stands in for installation); everything else is passed to the real mise.
    let wrap = mise.scratch.path.join("installing-mise");
    common::fake_bin(
        &wrap,
        "mise",
        &format!(
            "case \"$1 $2\" in 'install {TOOL}'|'install {TOOL}@{VERSION}')\n  mv '{}' '{}' 2>/dev/null\n  exit 0;;\nesac\nexec '{}' \"$@\"",
            session.staged.display(),
            place.display(),
            mise.mise.display()
        ),
    );
    let installed = session.env_with_path(format!("{}:{}", wrap.display(), session.path()));
    let done = run_env(&installed, clone, &["install"], "");
    let out = text(&done.stdout);
    assert_eq!(
        hooks_path_of(clone),
        ".agents/harness/githooks",
        "core.hooksPath is not pointed in the session where the install succeeded midway: {:?} {out:?} {:?}",
        done.status.code(),
        text(&done.stderr)
    );
    assert!(
        done.status.code() == Some(0) && place.join("harness").is_file() && out.contains("インストール済み: "),
        "install after mise was installed does not install and pass the call to harness install: {:?} {out:?} {:?}",
        done.status.code(),
        text(&done.stderr)
    );
    assert!(
        out.contains("core.hooksPath を .agents/harness/githooks にした"),
        "does not report that it pointed it: {out:?}"
    );
    let done = run_env(&installed, clone, &["hook", "guard"], &guard_input("git status"));
    assert_eq!(
        decision(&done),
        "allow",
        "the guard after the install does not allow git status: {}",
        trail(&done)
    );
}

// --- A cloud session (CLAUDE_CODE_REMOTE=true)  --------------------------------------
//
// api.github.com answers there only for the attached repositories, so the installs of what the harness declares ask
// mise's versions host, with no settings read. Each set has its pair without the variable.

/// The environment of a cloud session.
fn remote() -> Vec<(&'static str, String)> {
    vec![("CLAUDE_CODE_REMOTE", "true".to_string())]
}

/// The calls of the fake mise as (arguments, MISE_USE_VERSIONS_HOST, MISE_NO_CONFIG).
fn calls(fake: &Fake) -> Vec<(String, String, String)> {
    let prefix = format!("{} ", fake.root.display());
    fake.mise_log()
        .iter()
        .zip(fake.log("mise-env.log"))
        .zip(fake.log("mise-noconfig.log"))
        .map(|((line, host), noconfig)| (line.trim_start_matches(&prefix).to_string(), host, noconfig))
        .collect()
}

fn call(args: &str, host: &str, noconfig: &str) -> (String, String, String) {
    (args.to_string(), host.to_string(), noconfig.to_string())
}

#[test]
fn a_cloud_session_asks_the_versions_host_only_to_install_the_pinned_harness() {
    for (label, extra, pinned, host, noconfig) in [
        ("cloud", remote(), true, "true", "1"),
        ("not cloud", Vec::new(), true, "false", "unset"),
        (
            "another value",
            vec![("CLAUDE_CODE_REMOTE", "1".to_string())],
            true,
            "false",
            "unset",
        ),
        // Without a pin mise would resolve the version from the settings, so the host stays off.
        ("cloud without a pin", remote(), false, "false", "unset"),
    ] {
        let fake = Fake::new(&format!("remote-{}", label.replace(' ', "-")), DERIVED);
        let spec = if pinned {
            common::write(&fake.root, CONF_D, &format!("[tools]\n\"{TOOL}\" = \"v1.2.3\"\n"));
            format!("{TOOL}@v1.2.3")
        } else {
            TOOL.to_string()
        };
        let done = fake.run_with(&["version"], "", &fake.root, &extra);
        let seen = calls(&fake);
        assert!(
            seen.contains(&call(&format!("install {spec}"), host, noconfig)),
            "{label}: the install call: {seen:?} {}",
            trail(&done)
        );
        // Every other call keeps the host off, and so does the executable that gets the call.
        assert!(
            seen.iter()
                .filter(|(args, _, _)| !args.starts_with("install "))
                .all(|(_, host, noconfig)| host == "false" && noconfig == "unset"),
            "{label}: {seen:?}"
        );
        assert!(
            text(&done.stdout).contains("versionshost=false\nnoconfig=unset"),
            "{label}: {:?}",
            text(&done.stdout)
        );
    }
}

/// The two calls that write the setting, as `calls` shows them (run in `/`, so that no clone's settings are read).
fn settings_calls() -> Vec<(String, String, String)> {
    vec![
        call("/ settings ls", "false", "unset"),
        call("/ settings set use_versions_host false", "false", "unset"),
    ]
}

/// In a cloud session the CLI and `hook session-start-tools` turn the versions host off in mise's global settings, in both
/// shapes of the bootstrap, and keep a value that is already written. Outside a cloud session, and in a hook with a short
/// timeout, nothing is written. A failing write is said in one line and the call goes on.
#[test]
fn a_cloud_session_turns_the_versions_host_off_in_the_global_settings_of_mise() {
    let written = "use_versions_host  false ~/.config/mise/config.toml";
    let kept = "use_versions_host  true ~/.config/mise/config.toml";
    for (shape_name, shape) in [("derived", DERIVED), ("harness", HARNESS)] {
        for (label, args, extra, before, want) in [
            ("cli", &["version"][..], remote(), None, Some(written)),
            (
                "tools",
                &["hook", "session-start-tools"][..],
                remote(),
                None,
                Some(written),
            ),
            // A value that a person or a setup script wrote stays.
            ("kept", &["version"][..], remote(), Some(kept), Some(kept)),
            ("local", &["version"][..], Vec::new(), None, None),
            ("short", &["hook", "session-start"][..], remote(), None, None),
            ("guard", &["hook", "guard"][..], remote(), None, None),
        ] {
            let name = format!("{shape_name}-{label}");
            let fake = Fake::new(&format!("remote-setting-{name}"), shape);
            let file = fake.state.join("settings");
            if let Some(line) = before {
                fs::write(&file, format!("{line}\n")).expect("settings");
            }
            let done = fake.run_with(args, "{}", &fake.root, &extra);
            let after = fs::read_to_string(&file).ok();
            assert_eq!(after.as_deref().map(str::trim_end), want, "{name}: {}", trail(&done));
        }
        let fake = Fake::new(&format!("remote-setting-fail-{shape_name}"), shape);
        let env = [remote(), vec![("SETTINGS", "fail".to_string())]].concat();
        let done = fake.run_with(&["version"], "", &fake.root, &env);
        let err = text(&done.stderr);
        assert_eq!(
            err.matches("use_versions_host=false").count(),
            1,
            "{shape_name}: {err:?}"
        );
        assert!(
            text(&done.stdout).contains("args=version"),
            "{shape_name}: {}",
            trail(&done)
        );
    }
}

/// A value already in mise's global file is seen without starting mise, which every CLI call would pay for. A commented line is
/// no value.
#[test]
fn a_cloud_session_reads_the_global_file_of_mise_before_asking_mise() {
    for (label, body, asked) in [
        ("written", "[settings]\nuse_versions_host = false\n", false),
        ("another-value", "[settings]\n  use_versions_host=true\n", false),
        ("commented", "[settings]\n# use_versions_host = false\n", true),
    ] {
        let fake = Fake::new(&format!("remote-file-{label}"), DERIVED);
        common::write(&fake.scratch.path.join("home"), ".config/mise/config.toml", body);
        let done = fake.run_with(&["version"], "", &fake.root, &remote());
        let seen = calls(&fake);
        assert_eq!(
            seen.iter().any(|(args, _, _)| args.starts_with("/ settings")),
            asked,
            "{label}: {seen:?} {}",
            trail(&done)
        );
    }
}

/// The hosts in the list of docs/distribution.md of what a cloud session has to allow: the names written before the dash of each
/// item.
fn documented_cloud_hosts() -> Vec<String> {
    let doc = fs::read_to_string(repo_root().join("docs/distribution.md")).expect("cannot read docs/distribution.md");
    let (_, section) = doc.split_once("\n## クラウドのセッション\n").expect("the section");
    let (_, after) = section
        .split_once("次の host を許可する")
        .expect("the sentence before the list");
    let mut hosts: Vec<String> = after
        .lines()
        .skip_while(|line| !line.starts_with("- "))
        .take_while(|line| line.starts_with("- "))
        .flat_map(|line| {
            let names = line.split(" — ").next().unwrap_or_default();
            names.split('`').skip(1).step_by(2).map(str::to_string)
        })
        .collect();
    hosts.sort();
    assert!(!hosts.is_empty(), "no host in the list of the document");
    hosts
}

/// The hosts that a notice of the bootstrap names, or none when it has no such sentence.
fn named_cloud_hosts(said: &str, lang: &str) -> Vec<String> {
    let (before, after) = if lang == common::LANG_JA {
        ("ネットワークの設定で ", " も許可する")
    } else {
        ("also has to allow ", " in its network settings")
    };
    let Some((list, _)) = said.split_once(before).and_then(|(_, rest)| rest.split_once(after)) else {
        return Vec::new();
    };
    let mut hosts: Vec<String> = list
        .replace(" and ", "・")
        .replace(", ", "・")
        .split('・')
        .map(str::to_string)
        .collect();
    hosts.sort();
    hosts
}

// Passing example: in a cloud session both notices name the hosts of the document's list, no more and no fewer, in both
// languages. Failing example: outside a cloud session they name none.
#[test]
fn a_cloud_session_names_the_hosts_to_allow_when_it_cannot_start_the_harness() {
    for (label, extra, cloud) in [("cloud", remote(), true), ("not cloud", Vec::new(), false)] {
        let fake = Fake::new(
            &format!("remote-hosts-{}", u8::from(cloud)),
            Shape {
                mode: "fail",
                ..DERIVED
            },
        );
        let want = if cloud { documented_cloud_hosts() } else { Vec::new() };
        for lang in [common::LANG_JA, "en"] {
            let mut env = extra.clone();
            env.push((common::LANG_ENV, lang.to_string()));
            let guard = fake.run_with(&["hook", "guard"], &guard_input("git status"), &fake.root, &env);
            let cli = fake.run_with(&["version"], "", &fake.root, &env);
            for (kind, said) in [("guard", text(&guard.stdout)), ("CLI", text(&cli.stderr))] {
                assert_eq!(named_cloud_hosts(&said, lang), want, "{label} {lang} {kind}: {said:?}");
            }
            assert_eq!(decision(&guard), "deny", "{label} {lang}: {}", trail(&guard));
        }
    }
}

/// `session-start` and `session-start-remote` cannot wait for an installation: a mark stays while one has not reached the
/// harness, and `session-start-tools` of a start without the harness gets the start of the marks' paths. Outside a cloud
/// session nothing is written and nothing is passed. A linked worktree (`.git` is a file) works the same way.
#[test]
fn a_cloud_session_marks_the_start_hooks_that_did_not_reach_the_harness() {
    for (label, extra, cloud, linked) in [
        ("cloud", remote(), true, false),
        ("cloud-worktree", remote(), true, true),
        ("local", Vec::new(), false, false),
    ] {
        let fake = Fake::new(
            &format!("remote-mark-{label}"),
            Shape {
                mode: "fail",
                ..DERIVED
            },
        );
        let gitdir = git_directory(&fake, linked);
        let mark = |hook: &str| gitdir.join(format!("agents-harness-missed-{hook}"));
        for hook in ["session-start", "session-start-remote"] {
            fake.run_with(&["hook", hook], "{}", &fake.root, &extra);
            assert_eq!(
                mark(hook).is_file(),
                cloud,
                "{label}: the mark of a {hook} that did not start"
            );
        }
        // The harness was not there at this start: session-start-tools gets the marks and the time the bootstrap took.
        let done = fake.run_with(
            &["hook", "session-start-tools"],
            "{}",
            &fake.root,
            &[extra.clone(), vec![("MODE", "ok".to_string())]].concat(),
        );
        let out = text(&done.stdout);
        let told = format!("missed={}\n", gitdir.join("agents-harness-missed-").display());
        assert_eq!(out.contains(&told), cloud, "{label}: {out:?} {}", trail(&done));
        assert_eq!(out.contains("spent=unset"), !cloud, "{label}: {out:?}");
        assert_eq!(
            mark("session-start").is_file(),
            cloud,
            "{label}: the mark is the harness's to remove"
        );
        // A start with the harness there (a cached container) passes no marks, whatever a cut-off start left.
        let done = fake.run_with(&["hook", "session-start-tools"], "{}", &fake.root, &extra);
        let out = text(&done.stdout);
        assert!(out.contains("missed=unset\n"), "{label}: {out:?}");
        // A hook that reaches the harness removes its mark. `session-start-remote` also gets the time the bootstrap took, and
        // `session-start`, which installs nothing, does not.
        for (hook, timed) in [("session-start", false), ("session-start-remote", cloud)] {
            let done = fake.run_with(&["hook", hook], "{}", &fake.root, &extra);
            let out = text(&done.stdout);
            assert!(!mark(hook).is_file(), "{label}: the mark of a {hook} that started");
            assert_eq!(!out.contains("spent=unset"), timed, "{label}: {hook}: {out:?}");
        }
    }
}

/// Makes the fake clone a git repository, or a linked worktree of one, and returns its git directory.
fn git_directory(fake: &Fake, linked: bool) -> PathBuf {
    let git = |dir: &Path, args: &[&str]| {
        fs::create_dir_all(dir).expect("directory");
        common::git(dir, args);
    };
    if !linked {
        git(&fake.root, &["init", "-q"]);
        return fake.root.join(".git").canonicalize().expect(".git");
    }
    let main = fake.scratch.path.join("main");
    git(&main, &["init", "-q"]);
    git(
        &main,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "x",
        ],
    );
    let gitdir = main.join(".git/worktrees/tree");
    // A worktree by hand: the fake clone already holds files, so `git worktree add` would refuse it.
    fs::create_dir_all(&gitdir).expect("the git directory of the worktree");
    fs::write(gitdir.join("HEAD"), "ref: refs/heads/side\n").expect("HEAD");
    fs::write(gitdir.join("commondir"), "../..\n").expect("commondir");
    fs::write(gitdir.join("gitdir"), format!("{}/.git\n", fake.root.display())).expect("gitdir");
    fs::write(fake.root.join(".git"), format!("gitdir: {}\n", gitdir.display())).expect(".git file");
    gitdir.canonicalize().expect("the git directory of the worktree")
}

/// A repository that uses the harness gets none of the harness repository's exception: its `rust-dev.toml` and its own
/// `harness-tools.toml` are not read, so no call names what they declare.
#[test]
fn a_derived_repository_asks_the_host_about_no_name_of_its_own_declarations() {
    let fake = Fake::new("remote-derived-names", DERIVED);
    common::write(&fake.root, CONF_D, &format!("[tools]\n\"{TOOL}\" = \"v1.2.3\"\n"));
    for name in ["rust-dev.toml", "harness-tools.toml"] {
        common::write(
            &fake.root,
            &format!(".config/mise/conf.d/{name}"),
            "[tools]\n\"github:myorg/secret\" = \"1\"\n",
        );
    }
    for args in [&["hook", "session-start-tools"][..], &["install"][..]] {
        fake.run_with(args, "{}", &fake.root, &remote());
    }
    let asked: Vec<_> = calls(&fake).into_iter().filter(|(_, host, _)| host == "true").collect();
    assert_eq!(asked, [call(&format!("install {TOOL}@v1.2.3"), "true", "1")]);
}

#[test]
fn harness_repo_installs_the_declared_tools_before_the_build_in_a_cloud_session() {
    // The two tracked declarations of this repository, which is public: mise reads these and nothing else while it asks
    // the versions host.
    let declared = [
        ".config/mise/conf.d/harness-tools.toml",
        ".config/mise/conf.d/rust-dev.toml",
    ];
    for rel in declared {
        assert!(repo_root().join(rel).is_file(), "{rel} is not in this repository");
    }
    for (label, extra, want) in [
        (
            "cloud",
            remote(),
            [
                settings_calls(),
                vec![call("install", "true", "unset"), call(BUILD_CMD, "false", "unset")],
            ]
            .concat(),
        ),
        ("not cloud", Vec::new(), vec![call(BUILD_CMD, "false", "unset")]),
    ] {
        let fake = Fake::new(
            &format!("remote-tools-{}", want.len()),
            Shape {
                built: false,
                ..HARNESS
            },
        );
        let done = fake.run_with(&["hook", "session-start-tools"], "{}", &fake.root, &extra);
        assert_eq!(calls(&fake), want, "{label}: {}", trail(&done));
        let root = fake.root.canonicalize().expect("root");
        let limited = format!(
            "{} /nonexistent /nonexistent [] {}",
            declared.join(":"),
            root.parent().expect("parent").display()
        );
        let files = fake.log("mise-files.log");
        // The declarations are limited for the install only, which comes right before the build.
        assert_eq!(files.contains(&limited), want.len() > 1, "{label}: {files:?}");
        // A hook with a short timeout neither installs nor builds.
        let short = Fake::new(
            &format!("remote-short-{}", want.len()),
            Shape {
                built: false,
                ..HARNESS
            },
        );
        short.run_with(&["hook", "session-start"], "{}", &short.root, &extra);
        assert!(short.mise_log().is_empty(), "{label}: {:?}", short.mise_log());
    }
}
