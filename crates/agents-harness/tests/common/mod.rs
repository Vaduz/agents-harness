//! Shared parts of the decision tables.
//!
//! - Closed mise (`ClosedMise`) — confines mise's config, data, cache, and state to a temporary directory and keeps it
//!   off the network with `MISE_OFFLINE=1`. HOME is also a temporary directory. The user's own mise is never touched.
//!   The built binary is placed in the location of the pinned version (github-vaduz-agents-harness/<version>/harness
//!   under installs) as a hard link (`built::link_built`). As with mise's install, the location name drops the leading v (measured in design item 6-8;
//!   `ClosedMise::place`). A prerelease version is not used for pinning
//!   (→ docs/decisions/sync.md#prerelease-のバージョンは固定に使えずsync-と-init-が拒む).
//! - Derived clone (`DerivedTree`) — `build` writes only the single pin line in conf.d into a git-initialized clone.
//!   `init` runs the placed binary's `init --no-template` and lays down everything up to the delivered files, the
//!   wiring, and the settings template (→ docs/decisions/sync.md#mise-に置き場が在るときは-mise-install-を呼ばない).
//!
//! The temporary directory is owned by `Scratch` and removed on drop (the tempfile crate is not used, to avoid adding a
//! dependency).

#![allow(dead_code)]

pub mod silent_tmux;

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Writes a file that another process polls for (`[ -f … ]`, then a read): under another name first, then renamed, so that it appears with its content.
pub fn write_whole(path: &Path, content: impl AsRef<[u8]>) {
    let mut written = path.as_os_str().to_owned();
    written.push(".tmp");
    fs::write(&written, content).unwrap();
    fs::rename(&written, path).unwrap();
}

pub mod built;
pub mod bun;
pub mod hook;
pub mod live_claude;
#[path = "../../src/not_run.rs"]
pub mod not_run;
pub mod parallel;
pub mod picker;
pub mod repo_run;
pub mod scene;
pub mod subcommand;
#[path = "../../src/test_wait.rs"]
mod test_wait;
pub mod tmux;
pub mod tree;
pub mod watchdog;

pub use test_wait::{EVENT_LIMIT, wait_for_environment};

pub const TOOL: &str = "github:Vaduz/agents-harness";
pub const CONF_D: &str = ".config/mise/conf.d/agents-harness.toml";
/// Marker of the harness repository (the Cargo.toml of the agents-harness crate has `[package] name`). A clone that imitates the harness repository writes `[package]\nname = "agents-harness"` here.
pub const HARNESS_MARKER: &str = "crates/agents-harness/Cargo.toml";
pub const INSTALLS_NAME: &str = "github-vaduz-agents-harness";
/// Display language of the executables the decision tables launch (→
/// src/agents_harness/docs/configuration.md#表示の言語). The decision tables compare Japanese text, so when
/// launching an executable (including through the bootstrap sh) this variable sets `LANG_JA` so that the developer's
/// `LANG` and `LC_ALL` have no effect. On paths that use `env_clear`, it is passed afterwards but before the
/// environment the caller passes (so a decision table that looks at English text can override it).
pub const LANG_ENV: &str = "AGENTS_HARNESS_LANG";
pub const LANG_JA: &str = "ja";

/// The variable that `cargo llvm-cov` sets so that every launched executable writes its coverage data to one place.
pub const PROFILE_FILE_ENV: &str = "LLVM_PROFILE_FILE";

/// The variable that marks a launch as already decided, so that the executable does not hand the command over to the bootstrap of a clone whose pin differs
/// from the built version (→ docs/decisions/sync.md#名前で打った-harness-が固定したバージョンと違えばその-clone-の-bootstrap-へ引き継ぐ). The decision tables run the built binary in
/// temporary clones with made-up pins, and measure the subcommand itself; tests/handover.rs is the one that leaves it out.
pub const MARKER_ENV: &str = "AGENTS_HARNESS_PINNED";

/// What to pass right after `env_clear()`: the coverage data variable, only if it is set. An executable launched with an
/// emptied environment does not get the variable, so its data goes to the default name in its working directory and
/// disappears with the temporary clone (measured: the whole was 74.7% instead of 94.1%). When the variable is not set
/// (an ordinary `cargo test`), nothing is passed. A bare `env_clear()` in tests/ is stopped by tests/env_clear.rs.
pub fn profile_env() -> impl Iterator<Item = (&'static str, std::ffi::OsString)> {
    env::var_os(PROFILE_FILE_ENV)
        .map(|value| (PROFILE_FILE_ENV, value))
        .into_iter()
}

/// The built binary.
pub fn bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_harness"))
}

/// Root of the harness repository (two levels above crates/agents-harness/).
pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repository root")
}

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// A temporary directory that is removed on drop.
pub struct Scratch {
    pub path: PathBuf,
}

impl Scratch {
    pub fn new(label: &str) -> Self {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let count = COUNTER.fetch_add(1, Ordering::SeqCst);
        let path = env::temp_dir().join(format!("agents-harness-{label}-{}-{nanos}-{count}", std::process::id()));
        fs::create_dir_all(&path).expect("cannot create a temporary directory");
        Scratch {
            path: path.canonicalize().expect("temporary directory"),
        }
    }
}

/// The pids of the `dbus-daemon` processes whose environment names `path`: a session bus that something under a case started (`dbus-launch --autolaunch`, which a program does when the environment names no bus) and that outlives it,
/// since it belongs to no process tree. Looked for by the name of the process, and only a process of this user can be read.
pub fn leftover_dbus(path: &Path) -> Vec<u32> {
    let needle = path.to_string_lossy().to_string();
    let Ok(entries) = fs::read_dir("/proc") else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| entry.file_name().to_string_lossy().parse::<u32>().ok())
        .filter(|pid| fs::read_to_string(format!("/proc/{pid}/comm")).is_ok_and(|comm| comm.trim() == "dbus-daemon"))
        .filter(|pid| {
            fs::read(format!("/proc/{pid}/environ"))
                .is_ok_and(|environ| environ.windows(needle.len()).any(|window| window == needle.as_bytes()))
        })
        .collect()
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let left = leftover_dbus(&self.path);
        let _ = fs::remove_dir_all(&self.path);
        // A case that leaves a session bus behind fails, so the leak is found where it is made and not by a machine that has run out of inotify instances (→ docs/decisions/architecture.md#gh-を起動するときは-session-のバスの自動起動を止める).
        if !left.is_empty() && !std::thread::panicking() {
            panic!(
                "the test case left a session dbus-daemon behind (pid {left:?}). The environment does not name a bus, so something started one with dbus-launch. The leftover processes were not stopped"
            );
        }
        // Cases run side by side, so the one that fails here is not always the one that wrote.
        if let Some(change) = built::built_changed() {
            assert!(
                std::thread::panicking(),
                "the built binary was changed: something wrote to it, or set its mode, owner or time, through a link to it ({change})"
            );
        }
    }
}

/// `body` (a README seed) with its first line replaced by the heading with the name of the project.
pub fn named(body: &[u8], name: &str) -> Vec<u8> {
    let text = String::from_utf8_lossy(body);
    let rest = text.split_once('\n').map_or("", |(_, rest)| rest);
    format!("# {name}\n{rest}").into_bytes()
}

/// The mise executable. Searched in the order PATH → `~/.local/bin` → `/usr/local/bin` → `/usr/bin` (same as
/// bootstrap).
pub fn find_mise() -> Option<PathBuf> {
    let on_path = env::var_os("PATH").and_then(|path| {
        env::split_paths(&path)
            .map(|dir| dir.join("mise"))
            .find(|candidate| candidate.is_file())
    });
    on_path.or_else(|| {
        let home = env::var_os("HOME").map(PathBuf::from)?;
        [
            home.join(".local/bin/mise"),
            PathBuf::from("/usr/local/bin/mise"),
            PathBuf::from("/usr/bin/mise"),
        ]
        .into_iter()
        .find(|candidate| candidate.is_file())
    })
}

/// A directory under `base` that holds only a link to `mise`, for PATH. The directory the real mise lives in (`~/.local/bin` on a developer machine) also holds
/// other tools such as claude and codex: with it on PATH, a `doctor` run in a test clone finds them and asks GitHub about them for real (and writes
/// the cache of the answers into the real temp directory).
fn mise_only_dir(base: &Path, mise: &Path) -> String {
    let dir = base.join("mise-only-bin");
    fs::create_dir_all(&dir).expect("PATH directory with only mise");
    let link = dir.join("mise");
    if fs::symlink_metadata(&link).is_err() {
        std::os::unix::fs::symlink(mise, &link).expect("mise symlink");
    }
    dir.display().to_string()
}

/// A mise confined to a temporary directory.
pub struct ClosedMise {
    pub scratch: Scratch,
    pub env: Vec<(String, String)>,
    /// The real mise executable (the target the `fake_latest` wrapper delegates to).
    pub mise: PathBuf,
}

impl ClosedMise {
    /// None if mise is absent, after saying that `label` is not run (`not_run`): the caller only returns.
    pub fn new(label: &str) -> Option<Self> {
        let Some(mise) = find_mise() else {
            not_run::tool("mise", label);
            return None;
        };
        let scratch = Scratch::new(label);
        let base = scratch.path.clone();
        let mut env = Vec::new();
        for name in ["config", "data", "cache", "state"] {
            let dir = base.join("mise").join(name);
            fs::create_dir_all(&dir).expect("mise directory");
            env.push((format!("MISE_{}_DIR", name.to_uppercase()), dir.display().to_string()));
        }
        fs::create_dir_all(base.join("home")).expect("HOME");
        fs::create_dir_all(base.join("tmp")).expect("TMPDIR");
        let mise_dir = mise_only_dir(&base, &mise);
        env.extend([
            ("MISE_OFFLINE".to_string(), "1".to_string()),
            ("MISE_CEILING_PATHS".to_string(), base.display().to_string()),
            ("HOME".to_string(), base.join("home").display().to_string()),
            // Anything a child writes to its temp directory (the cache of GitHub's answers, for one) stays in this test's own directory.
            ("TMPDIR".to_string(), base.join("tmp").display().to_string()),
            ("PATH".to_string(), format!("{mise_dir}:/usr/bin:/bin")),
        ]);
        Some(ClosedMise { scratch, env, mise })
    }

    /// Environment for the group of cases that check whether anything goes outside. Removes
    /// `MISE_OFFLINE` and directs every outbound request to `proxy` (the URL of `counting_proxy`). Nothing leaves the
    /// machine.
    pub fn online_env(&self, proxy: &str) -> Vec<(String, String)> {
        let mut env: Vec<(String, String)> = self
            .env
            .iter()
            .filter(|(key, _)| key != "MISE_OFFLINE")
            .cloned()
            .collect();
        for key in [
            "HTTPS_PROXY",
            "HTTP_PROXY",
            "ALL_PROXY",
            "https_proxy",
            "http_proxy",
            "all_proxy",
        ] {
            env.push((key.to_string(), proxy.to_string()));
        }
        env
    }

    /// Replaces the value of `PATH` (`fake_latest` prepends the wrapper's location).
    fn set_env(&mut self, key: &str, value: String) {
        match self.env.iter_mut().find(|(name, _)| name == key) {
            Some(entry) => entry.1 = value,
            None => self.env.push((key.to_string(), value)),
        }
    }

    /// Location of the pinned version. As with the location mise's install creates, the name drops the leading v
    /// (v1.0.0 → 1.0.0).
    ///
    /// install also puts a prerelease version (v1.0.0-rc.1) under a name without the v, but mise binds a prerelease
    /// value in conf.d to a location whose name keeps the v, so it cannot be used for pinning (sync --to and
    /// init refuse it). The decision tables pin only non-prerelease versions.
    pub fn place(&self, version: &str) -> PathBuf {
        let name = version.trim_start_matches('v');
        self.scratch
            .path
            .join("mise/data/installs")
            .join(INSTALLS_NAME)
            .join(name)
    }

    /// Places the built binary in the location of the pinned version (`built::link_built`: the file there and the built binary are
    /// one file, so it must never be opened for writing). Returns the executable at that location.
    ///
    /// As when mise installs it, places `.mise.backend.toml` in the tool's location. Without it, a mise that stays off
    /// the network does not bind the v-prefixed value in conf.d to the location whose name has the v removed (measured
    /// with the locations v0.0.0 and 0.0.0 on 2026-10-01, mise 2026.8.10).
    pub fn install(&self, version: &str) -> PathBuf {
        let placed = self.prepare_place(version);
        built::link_built(&placed);
        placed
    }

    /// Copies `executable` (any executable, such as a broken version) to the location of the pinned version. Returns the executable at that location. The layout of the location is the same as in
    /// `install`.
    pub fn install_exe(&self, version: &str, executable: &Path) -> PathBuf {
        let placed = self.prepare_place(version);
        copy_exec(executable, &placed);
        placed
    }

    /// Places a fake version that only records the arguments it was called with at the location of the pinned version
    /// (used to watch sync --to re-delegation). If `echo` is non-empty, it writes that to standard output. The record
    /// is read with `calls()`.
    pub fn fake_install(&self, version: &str, echo: &str) -> PathBuf {
        let placed = self.prepare_place(version);
        let said = if echo.is_empty() {
            String::new()
        } else {
            format!("echo \"{echo}\"\n")
        };
        let log = self.log();
        write_exec(
            &placed,
            &format!(
                "#!/bin/sh\n{said}printf \"%s\\n\" \"{version} $*\" >> \"{}\"\n",
                log.display()
            ),
        );
        placed
    }

    /// The calls recorded by the fake version (`fake_install`), one per line as "version arguments".
    pub fn calls(&self) -> Vec<String> {
        fs::read_to_string(self.log()).map_or_default(|text| text.lines().map(str::to_string).collect())
    }

    fn log(&self) -> PathBuf {
        self.scratch.path.join("handover.log")
    }

    /// Prepends to PATH a wrapper that answers only `mise latest` with `version` (exit 1 in the not-found form if it is
    /// empty) and delegates everything else to the real mise. Resolving the latest Release needs
    /// a network and credentials, so the decision tables simulate it with this.
    pub fn fake_latest(&mut self, version: &str) {
        let answer = if version.is_empty() {
            "echo \"mise ERROR probe: latest is unknown\" >&2; exit 1".to_string()
        } else {
            format!("echo \"{version}\"; exit 0")
        };
        self.latest_shim(&answer);
    }

    /// A wrapper like `fake_latest` that answers only `mise latest` with the age filter removed (environment variable
    /// `MISE_MINIMUM_RELEASE_AGE=0`) with `including_hidden`, and answers everything else with `visible` (the case
    /// where a newer Release is hidden by minimum_release_age).
    pub fn fake_latest_hiding(&mut self, visible: &str, including_hidden: &str) {
        self.latest_shim(&format!(
            "if [ \"$MISE_MINIMUM_RELEASE_AGE\" = 0 ]; then echo \"{including_hidden}\"; else echo \"{visible}\"; fi; exit 0"
        ));
    }

    /// Prepends to PATH a wrapper that answers only `mise latest` with the sh snippet `answer` and delegates everything
    /// else to the real mise.
    fn latest_shim(&mut self, answer: &str) {
        let shim = self.scratch.path.join("mise-shim");
        write_exec(
            &shim.join("mise"),
            &format!(
                "#!/bin/sh\nif [ \"$1\" = latest ]; then {answer}; fi\nexec \"{}\" \"$@\"\n",
                self.mise.display()
            ),
        );
        let mise_dir = mise_only_dir(&self.scratch.path, &self.mise);
        self.set_env("PATH", format!("{}:{mise_dir}:/usr/bin:/bin", shim.display()));
    }

    /// Makes the executable at the location of the pinned version a symlink to the built binary.
    /// Returns the executable at that location.
    ///
    /// `pin::exe::runs_from` compares by the resolved path, so when the built binary is launched it delivers in place
    /// instead of re-delegating to this location. Anything already at the location (such as what `install` placed, which has
    /// its own path) is removed before the symlink is made.
    pub fn self_install(&self, version: &str) -> PathBuf {
        let placed = self.prepare_place(version);
        if fs::symlink_metadata(&placed).is_ok() {
            fs::remove_file(&placed).expect("cannot remove the executable in the location");
        }
        built::remember_built();
        std::os::unix::fs::symlink(bin(), &placed).expect("cannot create the symlink");
        placed
    }

    /// Creates the location of the pinned version and the tool location's `.mise.backend.toml`. Returns the path of the
    /// executable at that location.
    fn prepare_place(&self, version: &str) -> PathBuf {
        let place = self.place(version);
        fs::create_dir_all(&place).expect("location");
        let backend = format!("short = \"{TOOL}\"\nfull = \"{TOOL}\"\nexplicit_backend = true");
        fs::write(
            place.parent().expect("tool directory").join(".mise.backend.toml"),
            backend,
        )
        .expect(".mise.backend.toml");
        place.join("harness")
    }
}

/// A proxy that only counts the connections it accepts and closes them immediately. Pointing
/// mise's outbound requests here (`ClosedMise::online_env`) keeps them from leaving the machine while showing how many
/// times it tried to go outside.
pub struct CountingProxy {
    pub url: String,
    count: std::sync::Arc<AtomicUsize>,
}

impl CountingProxy {
    pub fn start() -> Self {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("proxy port");
        let url = format!("http://{}", listener.local_addr().expect("proxy address"));
        let count = std::sync::Arc::new(AtomicUsize::new(0));
        let seen = std::sync::Arc::clone(&count);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                seen.fetch_add(1, Ordering::SeqCst);
                drop(stream);
            }
        });
        CountingProxy { url, count }
    }

    /// The number of connections accepted so far. Reads after a short wait so that a connection made just after the
    /// launched child ends is not missed.
    pub fn settled(&self) -> usize {
        std::thread::sleep(std::time::Duration::from_millis(300));
        self.count.load(Ordering::SeqCst)
    }
}

/// A loopback address that refuses every connection and that no other test can be given while this value lives. The socket is bound to
/// a free port but never put into the listening state, so a connect to it is answered with a refusal, and the kernel does not hand the
/// same port to another `bind` on port 0. This is what a "closed port" has to be in a table that runs next to tables starting fake
/// servers: a port number taken from a listener that is then dropped can be taken again by another table before the code under test
/// connects.
pub struct RefusedAddress {
    pub url: String,
    fd: libc::c_int,
}

impl RefusedAddress {
    pub fn take() -> Self {
        // SAFETY: only plain libc calls on a socket created here; `addr` is fully initialised before use and its size is passed along.
        unsafe {
            let fd = libc::socket(libc::AF_INET, libc::SOCK_STREAM, 0);
            assert!(fd >= 0, "cannot create a socket");
            libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC);
            let mut addr: libc::sockaddr_in = std::mem::zeroed();
            addr.sin_family = libc::AF_INET as libc::sa_family_t;
            addr.sin_addr.s_addr = u32::from_ne_bytes([127, 0, 0, 1]);
            let size = std::mem::size_of::<libc::sockaddr_in>() as libc::socklen_t;
            let mut length = size;
            let bound = libc::bind(fd, (&raw const addr).cast(), size);
            assert_eq!(bound, 0, "cannot bind to port 0");
            let named = libc::getsockname(fd, (&raw mut addr).cast(), &raw mut length);
            assert_eq!(named, 0, "cannot read the bound port");
            RefusedAddress {
                url: format!("http://127.0.0.1:{}", u16::from_be(addr.sin_port)),
                fd,
            }
        }
    }
}

impl Drop for RefusedAddress {
    fn drop(&mut self) {
        // SAFETY: `fd` is the socket created in `take` and is closed only here.
        unsafe { libc::close(self.fd) };
    }
}

/// A clone in the shape of a derived repository (git init and the single pin line in conf.d).
pub struct DerivedTree<'a> {
    pub mise: &'a ClosedMise,
    pub root: PathBuf,
}

impl<'a> DerivedTree<'a> {
    pub fn build(mise: &'a ClosedMise, version: &str) -> Self {
        let root = mise.scratch.path.join("tree");
        fs::create_dir_all(root.join(".config/mise/conf.d")).expect("conf.d");
        let done = Command::new("git")
            .args(["init", "-q", "."])
            .current_dir(&root)
            .output()
            .expect("git");
        assert!(done.status.success(), "git init failed");
        fs::write(root.join(CONF_D), pin_line(version)).expect("cannot write conf.d");
        DerivedTree { mise, root }
    }

    /// A clone of an initialized derived repository (`<scratch>/tree`). It uses the same location
    /// as `build`, so build only one per `ClosedMise`.
    ///
    /// 1. Runs git init on `<scratch>/tree`.
    /// 2. If nothing is at the location of `version`, places the built binary there (`ClosedMise::install`). Anything
    ///    the caller placed beforehand (the symlink from `self_install`, the fake version from `fake_install`, and so
    ///    on) is used as is.
    /// 3. Launches the built binary's `init --no-template --version <version>` from the clone root in the closed mise's
    ///    environment. The location exists, so mise install is not called (`pin::mise::ensure_installed`). If the location
    ///    holds what `install` placed, init re-delegates to its sync (a link has its own path, as a copy does; it is the
    ///    same build, so what it delivers does not change).
    /// 4. Writes `seeds` ((root-relative path, content)) and, if `commit` is set, commits the whole clone (with fixed
    ///    names and without launching git hooks, because init points core.hooksPath at the delivered hooks).
    ///
    /// A failure at any step aborts with the output attached. The delivered bootstrap (`.agents/harness/bin/bootstrap`)
    /// launches the executable at the location of the pinned version in the github form. The caller launches the delivered bootstrap with `bootstrap`, the executable at the location
    /// (`mise.place(version).join("harness")`) with `run(Some(..), ..)`, and the built binary with `run(None, ..)`.
    pub fn init(mise: &'a ClosedMise, version: &str, seeds: &[(&str, &str)], commit: bool) -> Self {
        let root = mise.scratch.path.join("tree");
        fs::create_dir_all(&root).expect("clone");
        git(&root, &["init", "-q", "."]);
        if fs::symlink_metadata(mise.place(version).join("harness")).is_err() {
            mise.install(version);
        }
        let tree = DerivedTree { mise, root };
        let done = tree.run(None, &["init", "--no-template", "--version", version]);
        assert!(
            done.status.success(),
            "init of the derived clone failed (exit code {:?}):\n{}{}",
            done.status.code(),
            text(&done.stdout),
            text(&done.stderr)
        );
        for (rel, body) in seeds {
            write(&tree.root, rel, body);
        }
        if commit {
            git(&tree.root, &["add", "--all"]);
            git(
                &tree.root,
                &[
                    "-c",
                    "user.name=derived-tree",
                    "-c",
                    "user.email=derived-tree@example.invalid",
                    "-c",
                    "core.hooksPath=/dev/null",
                    "commit",
                    "-q",
                    "--no-verify",
                    "-m",
                    "init した派生の clone",
                ],
            );
        }
        tree
    }

    /// Launches `executable` (the built binary by default) from the clone root in the closed mise's environment.
    /// Standard input is closed.
    pub fn run(&self, executable: Option<&Path>, args: &[&str]) -> Output {
        self.run_env(executable, args, &[])
    }

    /// Launches like `run` with the environment variables `extra` added (passed after the closed mise's environment;
    /// the CI case).
    pub fn run_env(&self, executable: Option<&Path>, args: &[&str], extra: &[(&str, &str)]) -> Output {
        let program = executable.map_or_else(bin, Path::to_path_buf);
        let mut command = Command::new(program);
        command
            .args(args)
            .current_dir(&self.root)
            .stdin(Stdio::null())
            .env_clear()
            .envs(crate::common::profile_env())
            .env(MARKER_ENV, "1")
            .env(LANG_ENV, LANG_JA);
        for (key, value) in &self.mise.env {
            command.env(key, value);
        }
        for (key, value) in extra {
            command.env(key, value);
        }
        command.output().expect("cannot start")
    }

    /// Launches the delivered bootstrap (`.agents/harness/bin/bootstrap`) from the clone root in the closed mise's
    /// environment.
    pub fn bootstrap(&self, args: &[&str]) -> Output {
        self.run(Some(&self.root.join(".agents/harness/bin/bootstrap")), args)
    }
}

/// Launches the built binary in `cwd` (the environment is left as is except that the display language is fixed and the variables that move a host home are removed;
/// standard input is closed).
pub fn run_in(cwd: &Path, args: &[&str]) -> Output {
    Command::new(bin())
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .env_remove("CLAUDE_CONFIG_DIR")
        .env_remove("CODEX_HOME")
        .env(MARKER_ENV, "1")
        .env(LANG_ENV, LANG_JA)
        .output()
        .expect("cannot start")
}

pub fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).to_string()
}

// // --- Parts of the _lib decision tables -----------------------------------------------------

/// A temporary git clone that holds tracked files (`<scratch>/repo`). `files` is (root-relative path, content).
pub fn git_tree(scratch: &Scratch, files: &[(&str, &str)]) -> PathBuf {
    let root = scratch.path.join("repo");
    fs::create_dir_all(&root).expect("clone");
    git(&root, &["init", "-q", "."]);
    for (rel, body) in files {
        write(&root, rel, body);
    }
    if !files.is_empty() {
        let mut args = vec!["add", "-f", "--"];
        args.extend(files.iter().map(|(rel, _)| *rel));
        git(&root, &args);
    }
    root
}

/// Writes a file in the clone (also creating the parent directories).
pub fn write(root: &Path, rel: &str, body: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().expect("parent")).expect("parent directory");
    fs::write(path, body).expect("cannot write");
}

/// Copies the executable `from` to `to` and makes it executable. A `cp` child process writes the
/// content; this process does not open `to` for writing.
///
/// The decision tables run side by side in one process, and every thread launches children. An fd this process opened
/// for writing is inherited, until it is closed, by a child that another thread launches, and stays open until that
/// child execs (O_CLOEXEC closes it only at exec). If the file is exec'd while such a child remains, ETXTBSY (Text file
/// busy) prevents it from launching. For a file the decision tables do not launch themselves, such as the target the
/// bootstrap sh execs, the sh exits with 126 and the decision table cannot launch it again (once in 640 runs, running
/// tests/bootstrap.rs 4 to 8 in parallel; Linux 6.6, WSL2, 2026-10-04). If the write is left to a child process, the fd
/// exists only in that child and disappears when it ends. An existing file (including a symlink) is removed before
/// copying (the destination becomes a new file and does not overwrite the symlink's target).
pub fn copy_exec(from: &Path, to: &Path) {
    let mut command = Command::new("cp");
    command.arg(from).arg(to);
    place_exec(to, &mut command, b"");
}

/// Places an executable whose content is `body` at `path` (also creating the parent directories). A child sh process
/// writes the content, for the same reason as `copy_exec`.
pub fn write_exec(path: &Path, body: &str) {
    let mut command = Command::new("sh");
    command.args(["-c", "cat > \"$1\"", "sh"]).arg(path);
    place_exec(path, &mut command, body.as_bytes());
}

/// Has `command` (given `input` on standard input) write `path`, then makes it executable. Creates the parent
/// directories and removes an existing file first.
fn place_exec(path: &Path, command: &mut Command, input: &[u8]) {
    use std::os::unix::fs::PermissionsExt;
    fs::create_dir_all(path.parent().expect("parent")).expect("parent directory");
    if fs::symlink_metadata(path).is_ok() {
        fs::remove_file(path).expect("cannot remove the existing file");
    }
    let done = output_with_input(command, input);
    assert!(
        done.status.success(),
        "cannot write {}: {}",
        path.display(),
        text(&done.stderr)
    );
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).expect("execute permission");
}

/// Runs git in `root` with the settings in `config` (each one `key=value`, passed as `-c`) and without the user's git
/// config (global and system are removed). It does not check the exit status.
fn run_git(root: &Path, config: &[String], args: &[&str]) -> Output {
    let mut command = Command::new("git");
    for setting in config {
        command.args(["-c", setting]);
    }
    command
        .args(args)
        .current_dir(root)
        // Hooks launched by commit also launch executables, so fix the language.
        .env(LANG_ENV, LANG_JA)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .expect("git")
}

/// Fails the test when `done` did not succeed.
fn assert_git_ok(done: Output, args: &[&str]) -> Output {
    assert!(done.status.success(), "git {args:?} failed: {}", text(&done.stderr));
    done
}

/// Keeps the asynchronous maintenance launched by the setup commit from interfering with the later tree-immutability
/// check.
const NO_MAINTENANCE: &str = "maintenance.auto=false";

/// A git that does not read the user's git config (global and system are removed).
pub fn git(root: &Path, args: &[&str]) -> Output {
    assert_git_ok(run_git(root, &[NO_MAINTENANCE.to_string()], args), args)
}

/// Same as `git`, but returns without failing the test when git fails (for the table that reads the exit status, for
/// example of a commit stopped by a hook). The hooks of the clone are launched.
pub fn git_unchecked(root: &Path, args: &[&str]) -> Output {
    run_git(root, &[NO_MAINTENANCE.to_string()], args)
}

/// A git that commits as `who`, fires no hooks, and fails the test on failure. `who` is the user name, and the
/// user email is `{who}@example.invalid`.
pub fn git_as(root: &Path, who: &str, args: &[&str]) -> Output {
    let config = [
        format!("user.name={who}"),
        format!("user.email={who}@example.invalid"),
        "core.hooksPath=/dev/null".to_string(),
        NO_MAINTENANCE.to_string(),
    ];
    assert_git_ok(run_git(root, &config, args), args)
}

/// Launches the built binary in `cwd` with only the environment passed. The user's git config is not read. If HOME and
/// PATH are not passed, HOME is `cwd` and PATH is a directory under `cwd` that holds only git (`bare_path`). When
/// launching inside this repository's clone, pass both (so nothing is written to the clone).
pub fn run_isolated(cwd: &Path, args: &[&str], env: &[(&str, String)]) -> Output {
    let given = |name: &str| env.iter().any(|(key, _)| *key == name);
    assert!(
        (given("HOME") && given("PATH")) || !cwd.starts_with(repo_root()),
        "pass HOME and PATH inside a clone of this repository ({})",
        cwd.display()
    );
    let mut command = Command::new(bin());
    command
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .env_clear()
        .envs(crate::common::profile_env())
        .env(MARKER_ENV, "1")
        .env(LANG_ENV, LANG_JA)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null");
    if !given("HOME") {
        command.env("HOME", cwd);
    }
    if !given("PATH") {
        command.env("PATH", bare_path(cwd));
    }
    for (key, value) in env {
        command.env(key, value);
    }
    command.output().expect("cannot start")
}

/// The JSON answer of a hidden subcommand. If it cannot be read, fails together with the standard error output.
pub fn json_of(done: &Output) -> serde_json::Value {
    serde_json::from_slice(&done.stdout)
        .unwrap_or_else(|err| panic!("cannot read JSON ({err}): {}{}", text(&done.stdout), text(&done.stderr)))
}

/// A PATH with no tools at all (a directory holding only a symlink to git). `/usr/bin` is not passed (on some machines
/// shellcheck or mise is installed there, and the "no tools" result would then vary by machine).
pub fn bare_path(base: &Path) -> String {
    let dir = base.join(".nobin");
    fs::create_dir_all(&dir).expect("PATH directory");
    let link = dir.join("git");
    if fs::symlink_metadata(&link).is_err() {
        let git = env::var_os("PATH")
            .and_then(|path| {
                env::split_paths(&path)
                    .map(|dir| dir.join("git"))
                    .find(|path| path.is_file())
            })
            .unwrap_or_else(|| PathBuf::from("/usr/bin/git"));
        match std::os::unix::fs::symlink(git, &link) {
            Err(err) if err.kind() != std::io::ErrorKind::AlreadyExists => panic!("git symlink: {err}"),
            _ => {}
        }
    }
    for name in ["shellcheck", "mise"] {
        assert!(
            !dir.join(name).exists(),
            "{name} is present in a PATH that was meant to have no tools"
        );
    }
    dir.display().to_string()
}

/// Launches `command`, passes `input` on standard input, and waits for it to finish (standard output and standard error
/// are collected).
///
/// The write runs on a separate thread while the child's output is read (large input and output do not fill the pipes
/// and stall). If the child ends before it has read all of standard input, the write fails with EPIPE (Broken pipe),
/// but that is the child's behavior (it may end without reading), so it does not fail; only the exit code and the
/// output are returned. Other write errors fail.
pub fn output_with_input(command: &mut Command, input: &[u8]) -> Output {
    use std::io::{ErrorKind, Write};
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|err| panic!("cannot start {}: {err}", command.get_program().to_string_lossy()));
    let mut stdin = child.stdin.take().expect("standard input");
    let input = input.to_vec();
    let writer = std::thread::spawn(move || match stdin.write_all(&input) {
        Err(err) if err.kind() == ErrorKind::BrokenPipe => Ok(()),
        other => other,
    });
    let done = child.wait_with_output().expect("cannot wait for the exit");
    writer
        .join()
        .expect("the writer thread panicked")
        .expect("cannot write to standard input");
    done
}

/// A fake executable placed on PATH (`<dir>/<name>`; the content is sh).
pub fn fake_bin(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    write_exec(&path, &format!("#!/bin/sh\n{body}\n"));
    path
}

// // --- Bundled template --------------------------------------------------------------------

/// The version of this build (in tag form). It is the bundled template's version and the pinned version used when
/// applying it to a derived clone.
pub fn running() -> String {
    format!("v{}", env!("CARGO_PKG_VERSION"))
}

/// The bundled template (the ledger and seed under this repository's src/agents_harness/).
pub struct Bundle {
    /// Path in the derived repository → content.
    pub files: BTreeMap<String, Vec<u8>>,
    /// (unit name, paths, when).
    pub units: Vec<(String, Vec<String>, Option<String>)>,
}

impl Bundle {
    pub fn read() -> Bundle {
        let package = repo_root().join("src/agents_harness");
        let listed = Command::new("git")
            .args(["-C"])
            .arg(&package)
            .args(["ls-files", "-z", "template"])
            .output()
            .expect("git");
        let files = text(&listed.stdout)
            .split('\0')
            .filter_map(|stored| {
                let rel = stored.strip_prefix("template/")?.strip_suffix(".seed")?;
                Some((rel.to_string(), fs::read(package.join(stored)).expect("seed")))
            })
            .collect();
        let ledger: toml::Table = fs::read_to_string(package.join("harness-template.toml"))
            .expect("ledger")
            .parse()
            .expect("ledger TOML");
        let units = ledger["unit"]
            .as_array()
            .expect("[[unit]]")
            .iter()
            .map(|unit| {
                let paths = unit["paths"]
                    .as_array()
                    .expect("paths")
                    .iter()
                    .map(|path| path.as_str().expect("path").to_string())
                    .collect();
                (
                    unit["name"].as_str().expect("name").to_string(),
                    paths,
                    unit.get("when").and_then(|when| when.as_str()).map(str::to_string),
                )
            })
            .collect();
        Bundle { files, units }
    }

    /// The files a conditional-node unit holds (in the order of the paths in the derived repository).
    pub fn node_files(&self) -> Vec<String> {
        self.files
            .keys()
            .filter(|rel| {
                self.units.iter().any(|(_, paths, when)| {
                    when.as_deref() == Some("node")
                        && paths
                            .iter()
                            .any(|path| *rel == path || (path.ends_with('/') && rel.starts_with(path.as_str())))
                })
            })
            .cloned()
            .collect()
    }

    pub fn unit_names(&self, node: bool) -> Vec<String> {
        self.units
            .iter()
            .filter(|(_, _, when)| node || when.is_none())
            .map(|(name, _, _)| name.clone())
            .collect()
    }
}

// --- The conditions of the rows of `doctor --json`, and the conditions that docs/doctor.md lists -----------------------

use serde_json::Value;

pub type Rows = BTreeMap<String, Value>;

/// The text of a field of a row: a string as it is, and "null" for JSON null (a cell that doctor does not check).
pub fn field(row: &Value, name: &str) -> String {
    match &row[name] {
        Value::Null => "null".to_string(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// The conditions of an item in `--json`: (cell, id, result), where the result is "pass", "fail", "missing", or "null".
pub fn conditions_of(rows: &Rows, id: &str) -> Vec<(String, String, String)> {
    rows.get(id).unwrap_or_else(|| panic!("no row for {id}"))["conditions"]
        .as_array()
        .unwrap_or_else(|| panic!("conditions of {id} is not an array"))
        .iter()
        .map(|c| (field(c, "cell"), field(c, "id"), field(c, "result")))
        .collect()
}

/// How the document says a condition is reached (the note after its sentence).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reached {
    Always,
    Branch,
    OnlyHarness,
    OnlyPackage,
    /// A condition that a setting or a record decides (`Reach::When`): not required in the derived row.
    When,
}

/// The conditions that `docs/doctor.md` lists for an item (the lines `  - \`id\` — …` of its section) and how each is reached.
pub fn listed_conditions(item: &str) -> Vec<(String, Reached)> {
    let document = fs::read_to_string(repo_root().join("docs/doctor.md")).expect("docs/doctor.md");
    let section = document
        .split("\n### ")
        .find(|part| part.starts_with(&format!("{item} ")))
        .unwrap_or_else(|| panic!("no section for {item}"));
    section
        .lines()
        .filter(|line| line.starts_with("  - `"))
        .map(|line| {
            let id = line["  - `".len()..].split('`').next().unwrap().to_string();
            let reached = if line.contains("（すべて pass する clone には出ない）") {
                Reached::Branch
            } else if line.contains("（ハーネスのリポジトリでだけ出る）") {
                Reached::OnlyHarness
            } else if line.contains("（派生リポジトリでだけ出る）") {
                Reached::OnlyPackage
            } else if line.contains("でだけ出る）") {
                Reached::When
            } else {
                Reached::Always
            };
            (id, reached)
        })
        .collect()
}

/// Whether the id of a condition in a row is the one the document lists: equal, or, for a set known only at run time (`<step>.id`),
/// the row's id is a value and `.id`.
pub fn id_matches(listed: &str, row_id: &str) -> bool {
    match listed.strip_prefix('<').and_then(|rest| rest.split_once(">.")) {
        Some((_, tail)) => row_id.len() > tail.len() + 1 && row_id.ends_with(&format!(".{tail}")),
        None => listed == row_id,
    }
}

/// Checks the conditions that the document lists for `item` against the rows: `derived` is the row of a derived clone where
/// everything passes, and `harness` that of a clone in the form of the harness repository (None when the item is not asked in that
/// form). A condition with no note is in the derived row; one that only the derived form has is in it and not in the harness
/// row; one that only the harness form has is in the harness row and not in the derived row; a condition with the note that it is
/// not in a clone where everything passes is not required anywhere. Every condition of a row is listed. Failing example: a
/// declaration that is never put into a row (listed, not in the row), or a condition put with an id that no declaration makes.
pub fn assert_listed_conditions(item: &str, derived: &Rows, harness: Option<&Rows>) {
    let listed = listed_conditions(item);
    assert!(!listed.is_empty(), "{item}");
    let ids = |rows: &Rows| -> Vec<String> { conditions_of(rows, item).into_iter().map(|(_, id, _)| id).collect() };
    let have_derived = ids(derived);
    let have_harness = harness.map(ids);
    let has = |have: &[String], listed_id: &str| have.iter().any(|id| id_matches(listed_id, id));
    for (id, reached) in &listed {
        // A set known only at run time (`<name>.id`) is not required: it has no member in a clone whose set is empty (the table of
        // the item builds a clone with members and shows that the conditions come out as many as the members).
        let required = !id.starts_with('<');
        match reached {
            Reached::Always | Reached::OnlyPackage if required => assert!(
                has(&have_derived, id),
                "{item}: {id} in the document is not in the derived row: {have_derived:?}"
            ),
            Reached::OnlyHarness if required => {
                if let Some(have) = &have_harness {
                    assert!(
                        has(have, id),
                        "{item}: {id} in the document is not in the harness row: {have:?}"
                    );
                }
            }
            _ => {}
        }
        match reached {
            Reached::OnlyPackage => {
                if let Some(have) = &have_harness {
                    assert!(!has(have, id), "{item}: derived-only {id} is in the harness row");
                }
            }
            Reached::OnlyHarness => assert!(
                !has(&have_derived, id),
                "{item}: harness-only {id} is in the derived row"
            ),
            _ => {}
        }
    }
    for (form, have) in [("derived", Some(&have_derived)), ("harness", have_harness.as_ref())] {
        for id in have.into_iter().flatten() {
            assert!(
                listed.iter().any(|(listed_id, _)| id_matches(listed_id, id)),
                "{item}: {id} in the {form} row is not in the document"
            );
        }
    }
}

/// The text of conf.d that pins `version`: the single line `"<tool>" = "<version>"` under `[tools]`, without the leading comment `init` writes.
/// For a pin a test writes as its input; an assert on what the product wrote keeps its own literal, so that the expectation does not come from the same helper as the setup.
pub fn pin_line(version: &str) -> String {
    format!("[tools]\n\"{TOOL}\" = \"{version}\"\n")
}

/// `ms` since the epoch as the CLIs write a time in their records (`2026-10-16T09:25:09.123Z`).
///
/// This is an independent copy of the conversion `src/iso.rs` holds, on purpose: the crate is a binary only, so a test cannot `use` it, and a test that read the product's own conversion would agree with the product whatever it did. The
/// tie is `the_test_side_time_form_is_the_one_date_gives` in `tests/watch.rs`, which compares this function with the `date` command on instants that cover the epoch, a leap day, the end of a year, and a time with milliseconds, so a
/// disagreement of one second or of one day fails it. (A bar of the watch is on a 20 minute grid, and a shift of one second does not move it, so the bar tests do not tie it.)
pub fn iso_at(ms: i64) -> String {
    let seconds = ms.div_euclid(1000);
    let days = seconds.div_euclid(86_400);
    let in_day = seconds.rem_euclid(86_400);
    // Days since 1970-01-01 to a civil date: the era (400 years) of the days counted from 0000-03-01.
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        in_day / 3600,
        in_day / 60 % 60,
        in_day % 60,
        ms.rem_euclid(1000)
    )
}

/// The pinned version in conf.d of the clone `root` (the value of `"<tool>" = "<version>"`). Empty if absent or unreadable.
/// For a test that must tell "no pin" from a pin; see `pinned_version_strict` for the one that fails when there is none.
pub fn pinned_version(root: &Path) -> String {
    fs::read_to_string(root.join(CONF_D))
        .ok()
        .and_then(|body| body.parse::<toml::Table>().ok())
        .and_then(|table| table.get("tools")?.get(TOOL)?.as_str().map(str::to_string))
        .unwrap_or_default()
}

/// The pinned version in conf.d of the clone `root`, read the same way as `pinned_version`; fails the test when conf.d, the table, or the version is absent.
pub fn pinned_version_strict(root: &Path) -> String {
    let body = fs::read_to_string(root.join(CONF_D)).expect("conf.d");
    let table: toml::Table = body.parse().expect("conf.d TOML");
    table["tools"][TOOL].as_str().expect("pinned version").to_string()
}

/// Whether a process runs whose executable is under `dir` (/proc, linux).
pub fn runs_under(dir: &Path) -> bool {
    fs::read_dir("/proc")
        .unwrap()
        .flatten()
        .any(|entry| fs::read_link(entry.path().join("exe")).is_ok_and(|exe| exe.starts_with(dir)))
}

/// Waits up to `EVENT_LIMIT` for `what`, and returns whether it holds.
pub fn wait_for(mut what: impl FnMut() -> bool) -> bool {
    let until = Instant::now() + EVENT_LIMIT;
    while !what() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    what()
}
