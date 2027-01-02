//! Helpers shared by the unit tests of several modules (compiled only for tests). A helper used by one module stays in
//! that module's `tests`; it comes here when a second module needs the same body. The integration tests under `tests/`
//! are another crate and cannot use this (their helpers are in `tests/common/mod.rs`).

pub use crate::test_wait::{EVENT_LIMIT, wait_for_command_line, wait_for_environment};

/// `&[&str]` as a `Vec<String>`, to compare with what a function returns.
pub fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_string()).collect()
}

/// A session row with every field at its plainest value (an idle `claude` with no pane, no record id and no resume line). A test changes the fields it is about
/// (`row.pane = Some("%3".to_string())`), so a field added to the row is written here once.
pub fn session_row() -> crate::watch::core::types::session::AgentSessionRow {
    crate::watch::core::types::session::AgentSessionRow {
        pid: 1,
        agent: "claude".to_string(),
        name: "n".to_string(),
        tree: "t".to_string(),
        cwd: "/t".to_string(),
        session_id: None,
        role: None,
        status: crate::session_status::Status::Idle,
        model: None,
        context_tokens: None,
        idle_seconds: None,
        status_at_ms: None,
        version: None,
        is_self: false,
        pane: None,
        restartable: false,
        unrecorded: false,
        started_seconds_ago: None,
        resume: None,
    }
}

/// A server row for `admin`, up, with nothing else known (no URL, mode, owner, uptime or log file). Like [`session_row`], a test changes only what it is about.
pub fn server_row() -> crate::watch::core::types::clone::WatchServerRow {
    crate::watch::core::types::clone::WatchServerRow {
        server: "admin".to_string(),
        state: crate::watch::core::types::clone::ServerState::Up,
        url: None,
        mode: None,
        owner: None,
        uptime_seconds: None,
        log_files: Vec::new(),
    }
}

/// A quota card for Claude with no plan, no window, no error and never read. Like [`session_row`], a test changes only what it is about.
pub fn quota_card() -> crate::watch::core::types::quota::QuotaCard {
    crate::watch::core::types::quota::QuotaCard {
        label: "Claude".to_string(),
        plan: None,
        windows: Vec::new(),
        error: None,
        fetched_at_ms: None,
        stale: false,
    }
}

/// An idle Claude session record of `sid` in `/work/site`, with nothing optional set. Like [`session_row`], a test changes only what it is about.
pub fn session_record() -> crate::watch::core::sessions::claude::AgentSessionRecord {
    crate::watch::core::sessions::claude::AgentSessionRecord {
        pid: 1,
        session_id: "sid".to_string(),
        cwd: "/work/site".to_string(),
        name: None,
        status: Some("idle".to_string()),
        started_at_ms: None,
        status_updated_at_ms: None,
        kind: None,
        entrypoint: None,
        version: None,
        proc_start: None,
        tmux: None,
        messaging_socket: None,
    }
}

/// The settings of `section` as the loader returns them: every default, with `entries` written over it. A test writes only the keys it is about, and a key it does not write reads as the table in `defaults` says, as it does
/// in a run.
pub fn values_of(
    section: &str,
    entries: &[(&str, crate::config::value::Value)],
) -> Vec<(String, crate::config::value::Value)> {
    let mut all: Vec<(String, crate::config::value::Value)> = crate::config::defaults::defaults(section)
        .into_iter()
        .map(|(name, value)| (name.to_string(), value))
        .collect();
    for (name, value) in entries {
        all.retain(|(key, _)| key != name);
        all.push(((*name).to_string(), value.clone()));
    }
    all
}

/// The `[watch]` settings as the loader returns them (`values_of("watch", …)`).
pub fn values(entries: &[(&str, crate::config::value::Value)]) -> Vec<(String, crate::config::value::Value)> {
    values_of("watch", entries)
}

/// A table of settings (`[watch.tree]` and the like) made of `entries`. A test writes only the keys it is about.
pub fn table(entries: &[(&str, crate::config::value::Value)]) -> crate::config::value::Value {
    crate::config::value::Value::Table(
        entries
            .iter()
            .map(|(name, value)| ((*name).to_string(), value.clone()))
            .collect(),
    )
}

/// The `watch` options of a bare `harness watch`: the same as what `parse` returns for no arguments. A test changes the fields it is about
/// (`Options { once: true, ..options() }`), so a field added to `Options` is written here once.
pub fn options() -> crate::watch::cli::args::Options {
    crate::watch::cli::args::Options {
        once: false,
        json: false,
        sample_seconds: 1,
        panel_seconds: 600,
        log_lines: None,
        quota_session: false,
        quota_session_at: Vec::new(),
        access_lines: None,
        tree: crate::watch::cli::tree::TreeFlags::default(),
    }
}

/// The two servers a typical panel shows: `web` up at `http://localhost:3000` (dev, owned by `user`, up for 4300 seconds) and `admin` down.
/// A test changes the fields it is about (`servers[1].url = Some(":4321".to_string())`).
pub fn typical_servers() -> Vec<crate::watch::core::types::clone::WatchServerRow> {
    let mut web = server_row();
    web.server = "web".to_string();
    web.url = Some("http://localhost:3000".to_string());
    web.mode = Some("dev".to_string());
    web.owner = Some("user".to_string());
    web.uptime_seconds = Some(4_300);
    let mut admin = server_row();
    admin.state = crate::watch::core::types::clone::ServerState::Down;
    vec![web, admin]
}

/// The Claude quota card a typical panel shows at `now_ms`: plan `Max 5x`, the `5h` window 26 % used and resetting in an hour, read 90 seconds ago.
pub fn typical_quota(now_ms: i64) -> crate::watch::core::types::quota::QuotaCard {
    let mut claude = quota_card();
    claude.plan = Some("Max 5x".to_string());
    claude.windows = vec![crate::watch::core::types::quota::QuotaWindowView {
        name: "5h".to_string(),
        used_percent: 26.0,
        resets_at_ms: Some(now_ms + 3_600_000),
    }];
    claude.fetched_at_ms = Some(now_ms - 90_000);
    claude
}

/// A setup for a quiet, non-live screen: it writes nothing anywhere (no `watch.jsonl`, no stdout), has no pane size set and starts at 0 ms. A test changes the fields it is about.
pub fn screen_setup() -> crate::watch::cli::screen::ScreenSetup {
    crate::watch::cli::screen::ScreenSetup {
        live: false,
        log_dir: std::path::PathBuf::new(),
        offset_minutes: 0,
        log_lines: None,
        access_lines: None,
        started_ms: 0,
        self_version: None,
        quiet: true,
    }
}

/// A process with no process group and no session id.
pub fn proc_info(pid: u32, ppid: u32, command: &str) -> crate::watch::core::ps::ProcInfo {
    crate::watch::core::ps::ProcInfo {
        pid,
        ppid,
        command: command.to_string(),
        pgid: None,
        sid: None,
    }
}

/// A tool version row with no error and no upstream error.
pub fn tool_row(
    name: &str,
    version: Option<&str>,
    latest: Option<&str>,
) -> crate::watch::core::types::machine::ToolVersionRow {
    crate::watch::core::types::machine::ToolVersionRow {
        name: name.to_string(),
        version: version.map(str::to_string),
        error: None,
        latest: latest.map(str::to_string),
        latest_error: None,
    }
}

/// An access row of a `GET` that was seen at `at_ms`.
pub fn access_request(at_ms: i64, target: &str, status: u16, ms: u64) -> crate::watch::core::types::clone::AccessRow {
    crate::watch::core::types::clone::AccessRow {
        at_ms: Some(at_ms),
        method: Some("GET".to_string()),
        target: target.to_string(),
        status: Some(status),
        ms: Some(ms),
    }
}

/// An access row of a line that did not parse: the line itself is the target and nothing else is known.
pub fn access_raw(line: &str) -> crate::watch::core::types::clone::AccessRow {
    crate::watch::core::types::clone::AccessRow {
        at_ms: None,
        method: None,
        target: line.to_string(),
        status: None,
        ms: None,
    }
}

/// A session-mode row of `cli` in `mode`, never read, not sending and with no failure. Like [`session_row`], a test changes only what it is about.
pub fn session_mode_row(
    cli: &str,
    mode: crate::watch::core::types::quota::QuotaSessionMode,
) -> crate::watch::core::types::quota::QuotaSessionModeRow {
    crate::watch::core::types::quota::QuotaSessionModeRow {
        cli: cli.to_string(),
        mode,
        note: None,
        next_at_minutes: None,
        send: crate::watch::core::types::quota::QuotaSessionSend::default(),
    }
}

/// An operational service card of Claude with no degraded component and no error. Like [`session_row`], a test changes only what it is about.
pub fn service_card() -> crate::watch::core::types::machine::ServiceCard {
    crate::watch::core::types::machine::ServiceCard {
        name: "Claude".to_string(),
        page_url: "https://status.claude.com".to_string(),
        indicator: crate::watch::core::types::machine::ServiceIndicator::None,
        description: "ok".to_string(),
        degraded: Vec::new(),
        error: None,
    }
}

/// Whether a process that has `marker` (the executable's path) in its argv is alive (looks at /proc cmdline; a finished child is not counted).
pub fn alive(marker: &std::path::Path) -> bool {
    let marker = marker.display().to_string();
    std::fs::read_dir("/proc").unwrap().flatten().any(|entry| {
        std::fs::read(entry.path().join("cmdline")).is_ok_and(|bytes| String::from_utf8_lossy(&bytes).contains(&marker))
    })
}

/// Waits up to `EVENT_LIMIT` for the processes that have `marker` in their argv to be gone, and returns whether they are. A signal to a group is sent
/// before the processes are gone, so a single look right after the signal sometimes still sees them.
pub fn gone(marker: &std::path::Path) -> bool {
    let limit = std::time::Instant::now() + EVENT_LIMIT;
    while alive(marker) && std::time::Instant::now() < limit {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    !alive(marker)
}

/// Whether a process that was started as `program` (its first argument is the path) is there, with one look. A shell that only names the path in its script
/// does not count, and neither does the copy of that shell before its `exec`.
fn runs(program: &std::path::Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let program = program.as_os_str().as_bytes();
    std::fs::read_dir("/proc").unwrap().flatten().any(|entry| {
        std::fs::read(entry.path().join("cmdline"))
            .is_ok_and(|bytes| bytes.split(|byte| *byte == 0).next() == Some(program))
    })
}

/// Waits up to `EVENT_LIMIT` for a process started as `program` to be there, and returns whether it is. For the first look after a start: `/proc/<pid>/cmdline`
/// reads empty for a short time while a process is in `exec`, so a single look can miss it. Once seen this way, the process is past its `exec`.
pub fn appears(program: &std::path::Path) -> bool {
    let limit = std::time::Instant::now() + EVENT_LIMIT;
    while !runs(program) && std::time::Instant::now() < limit {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    runs(program)
}

#[test]
fn a_program_is_seen_by_its_first_argument_only() {
    let (_base, sleeper) = crate::process::test_exec::scratch_with_sleeper("appears");
    // Failing example: a shell that has the path as a later argument is found by `alive`, and is not the program.
    let mut shell = std::process::Command::new("sh")
        .args(["-c", "read line", "sh"])
        .arg(&sleeper)
        .stdin(std::process::Stdio::piped())
        .spawn()
        .expect("start");
    wait_for_command_line(shell.id());
    assert!(alive(&sleeper));
    assert!(!runs(&sleeper));
    let _ = shell.kill();
    let _ = shell.wait();
    // Passing example: the program itself.
    let mut child = std::process::Command::new(&sleeper).arg("600").spawn().expect("start");
    assert!(appears(&sleeper));
    let _ = child.kill();
    let _ = child.wait();
}

/// A tree of Rust files for the checks that leave out the files holding only tests (size, coverage and the references to
/// documents), written under `root`. Each child exists twice with the same name and the same content, once where its
/// parent declares it with `#[cfg(test)] mod name;` and once where it declares it with `mod name;`, so the answer can
/// only come from the declaration. Returns the files that hold only tests and the files that are code (the `.rs` ones),
/// to hold each check to the same answer.
pub fn write_declared_tests_tree(root: &std::path::Path) -> (Vec<&'static str>, Vec<&'static str>) {
    const FILES: &[(&str, &str, bool)] = &[
        ("Cargo.toml", "[package]\nname = \"x\"\n", false),
        (
            "src/main.rs",
            "mod with;\nmod without;\nmod by_stem;\nmod plain;\nmod foo_test;\nmod test_foo;\n",
            false,
        ),
        (
            "src/with/mod.rs",
            "#[cfg(test)]\nmod testing;\n#[cfg(test)]\nmod tests;\n#[cfg(test)]\nmod fixtures;\n",
            false,
        ),
        ("src/with/testing.rs", "fn a() {}\n", true),
        ("src/with/tests.rs", "fn a() {}\n", true),
        ("src/with/fixtures.rs", "fn a() {}\n", true),
        ("src/with/fixtures/deep.rs", "fn a() {}\n", true),
        ("src/without/mod.rs", "mod testing;\nmod tests;\nmod fixtures;\n", false),
        ("src/without/testing.rs", "fn a() {}\n", false),
        ("src/without/tests.rs", "fn a() {}\n", false),
        ("src/without/fixtures.rs", "fn a() {}\n", false),
        ("src/without/fixtures/deep.rs", "fn a() {}\n", false),
        ("src/by_stem.rs", "#[cfg(test)]\nmod probe;\nmod body;\n", false),
        ("src/by_stem/probe.rs", "fn a() {}\n", true),
        ("src/by_stem/body.rs", "fn a() {}\n", false),
        ("src/plain.rs", "mod probe;\n", false),
        ("src/plain/probe.rs", "fn a() {}\n", false),
        ("src/foo_test.rs", "fn a() {}\n", false),
        ("src/test_foo.rs", "fn a() {}\n", false),
        ("tests/it.rs", "fn a() {}\n", true),
        ("tests/common/mod.rs", "fn a() {}\n", true),
        ("tools/tests/x.rs", "fn a() {}\n", false),
    ];
    let mut test_only = Vec::new();
    let mut code = Vec::new();
    for (rel, text, only_tests) in FILES {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().expect("a file is in a directory")).expect("directory");
        std::fs::write(&path, text).expect("file");
        if rel.ends_with(".rs") {
            if *only_tests { &mut test_only } else { &mut code }.push(*rel);
        }
    }
    (test_only, code)
}
