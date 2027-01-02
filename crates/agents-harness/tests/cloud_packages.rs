//! `.config/cloud-packages.sh`, which installs `ss` in a cloud container of this repository at the start of a session
//! (→ docs/development.md). Every command it calls is a stand-in in a PATH of its own, so nothing is installed and a
//! machine without apt runs the cases too.

mod common;

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use common::{Scratch, repo_root, text, write_exec};

const SCRIPT: &str = ".config/cloud-packages.sh";
/// The stand-in of `apt-get install` that succeeds leaves `ss` behind, as the package does.
const INSTALLS: &str =
    "[ \"$2\" = install ] && printf '#!/bin/sh\\n' >\"$BIN/ss\" && /bin/chmod +x \"$BIN/ss\"; exit 0";

struct Machine {
    _scratch: Scratch,
    bin: PathBuf,
}

impl Machine {
    /// A PATH of stand-ins: `apt-get` runs `apt_get` after writing down its arguments, `timeout` drops its limit.
    fn new(label: &str, uid: &str, apt_get: &str) -> Self {
        let scratch = Scratch::new(label);
        let bin = scratch.path.join("bin");
        fs::create_dir_all(&bin).expect("bin");
        let stand_in = |name: &str, body: &str| write_exec(&bin.join(name), &format!("#!/bin/sh\n{body}\n"));
        stand_in("id", &format!("echo {uid}"));
        stand_in("timeout", "shift 3; exec \"$@\"");
        stand_in("env", "shift; exec \"$@\"");
        stand_in("sudo", "echo sudo >>\"$BIN/calls\"; shift; exec \"$@\"");
        stand_in("apt-get", &format!("echo \"$2\" >>\"$BIN/calls\"\n{apt_get}"));
        Machine { _scratch: scratch, bin }
    }

    /// The exit code, stdout, stderr and the calls of `apt-get` and `sudo` of one run.
    fn run(&self, cloud: Option<&str>) -> (Option<i32>, String, String, Vec<String>) {
        let _ = fs::remove_file(self.bin.join("calls"));
        let mut command = Command::new("/bin/bash");
        command
            .arg(repo_root().join(SCRIPT))
            .env_clear()
            .envs(crate::common::profile_env())
            .env("PATH", &self.bin)
            .env("BIN", &self.bin);
        if let Some(value) = cloud {
            command.env("CLAUDE_CODE_REMOTE", value);
        }
        let done = command.output().expect("run");
        let calls = fs::read_to_string(self.bin.join("calls")).unwrap_or_default();
        let calls = calls.lines().map(str::to_string).collect();
        (done.status.code(), text(&done.stdout), text(&done.stderr), calls)
    }
}

/// `ss` is looked for in the stand-in PATH only, so a machine that has its own does not change the cases.
#[test]
fn installs_ss_only_in_a_cloud_session_that_lacks_it() {
    let machine = Machine::new("cloud-packages", "0", INSTALLS);
    for cloud in [None, Some("false")] {
        let (code, stdout, stderr, calls) = machine.run(cloud);
        assert_eq!((code, calls), (Some(0), Vec::new()), "{cloud:?}: {stdout}{stderr}");
        assert_eq!(stdout + &stderr, "", "{cloud:?}");
    }

    let (code, stdout, stderr, calls) = machine.run(Some("true"));
    assert_eq!(code, Some(0), "{stdout}{stderr}");
    assert_eq!(calls, ["update", "install"], "{stdout}");
    assert!(stdout.contains("iproute2 を入れた"), "{stdout}");

    // The second run finds `ss` and installs nothing.
    let (code, stdout, stderr, calls) = machine.run(Some("true"));
    assert_eq!((code, calls), (Some(0), Vec::new()), "{stdout}{stderr}");
    assert!(stdout.contains("すでにある"), "{stdout}");
}

#[test]
fn a_session_that_is_not_root_installs_through_sudo() {
    let machine = Machine::new("cloud-packages-sudo", "1000", INSTALLS);
    let (code, _, stderr, calls) = machine.run(Some("true"));
    assert_eq!(code, Some(0), "{stderr}");
    assert_eq!(calls, ["sudo", "update", "sudo", "install"], "{stderr}");
}

#[test]
fn a_failure_is_named_and_a_failed_update_does_not_stop_the_install() {
    let failing = Machine::new("cloud-packages-fails", "0", "echo 'E: no server' >&2; exit 100");
    let (code, stdout, stderr, calls) = failing.run(Some("true"));
    assert_eq!(code, Some(1), "{stderr}");
    assert_eq!(calls, ["update", "install"], "{stderr}");
    assert!(stderr.contains("E: no server"), "{stderr}");
    assert!(stdout.contains("apt-get update が失敗した（終了コード 100"), "{stdout}");
    assert!(stdout.contains("apt-get install の終了コード 100"), "{stdout}");

    // Only the update fails: the install goes on, and the run succeeds.
    let stale = Machine::new(
        "cloud-packages-update",
        "0",
        &format!("[ \"$2\" = update ] && exit 100\n{INSTALLS}"),
    );
    let (code, _, stderr, _) = stale.run(Some("true"));
    assert_eq!(code, Some(0), "{stderr}");

    // An install that reports success but leaves no `ss` is a failure.
    let empty = Machine::new("cloud-packages-empty", "0", "exit 0");
    let (code, _, stderr, _) = empty.run(Some("true"));
    assert_eq!(code, Some(1), "{stderr}");
}

/// The committed settings of this repository run the script at the start of a session, and the settings delivered to
/// derived repositories do not.
#[test]
fn only_this_repository_runs_the_script() {
    let runs = |file: &str| {
        let settings: toml::Value = toml::from_str(&fs::read_to_string(repo_root().join(file)).expect(file)).unwrap();
        settings
            .get("phase")
            .and_then(|phase| phase.get("session_start"))
            .and_then(toml::Value::as_array)
            .and_then(|rows| rows.iter().find(|row| row["args"][0].as_str() == Some(SCRIPT)).cloned())
    };
    assert!(runs("src/agents_harness/template/.config/agent-harness.toml.seed").is_none());
    let row = runs(".config/agent-harness.toml").expect("the row of the script");
    // The row outlives both steps of the script: each gets its limit and then 10 seconds before it is killed.
    let script = fs::read_to_string(repo_root().join(SCRIPT)).expect(SCRIPT);
    let limit: i64 = script
        .split_once("CLOUD_PACKAGES_LIMIT:-")
        .and_then(|(_, rest)| rest.split_once('}'))
        .and_then(|(value, _)| value.parse().ok())
        .expect("the default limit");
    assert!(row["timeout_seconds"].as_integer().expect("timeout_seconds") > 2 * (limit + 10));
}
