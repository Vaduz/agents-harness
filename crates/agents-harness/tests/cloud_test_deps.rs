//! `.config/cloud-test-deps.sh`, which installs the dependencies of the TypeScript tests at the start of a cloud
//! session of this repository (→ docs/development.md). `mise` is a stand-in, so nothing is installed.

mod common;

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use common::{Scratch, repo_root, text, write_exec};

const SCRIPT: &str = ".config/cloud-test-deps.sh";
const CONFIG: &str = ".config/agent-harness.toml";
const INSTALLS: &str = "/bin/mkdir -p node_modules";

struct Clone {
    _scratch: Scratch,
    root: PathBuf,
    bin: PathBuf,
}

impl Clone {
    /// A clone with the settings of this repository and `tests/`, and a PATH where `mise` runs `mise` after writing
    /// down where it ran and with what.
    fn new(label: &str, mise: &str) -> Self {
        let scratch = Scratch::new(label);
        let (root, bin) = (scratch.path.join("clone"), scratch.path.join("bin"));
        for dir in [&root.join("tests"), &root.join(".config"), &bin] {
            fs::create_dir_all(dir).expect("dir");
        }
        fs::copy(repo_root().join(CONFIG), root.join(CONFIG)).expect(CONFIG);
        let stand_in = |name: &str, body: &str| write_exec(&bin.join(name), &format!("#!/bin/sh\n{body}\n"));
        stand_in("git", "echo \"unfinished\"");
        stand_in("timeout", "shift 3; exec \"$@\"");
        stand_in(
            "mise",
            &format!("echo \"${{PWD##*/}} $*\" >>\"{}/calls\"\n{mise}", bin.display()),
        );
        for (name, real) in [("bash", "/bin/bash"), ("sed", "/usr/bin/sed"), ("rm", "/bin/rm")] {
            stand_in(name, &format!("exec {real} \"$@\""));
        }
        Clone {
            _scratch: scratch,
            root,
            bin,
        }
    }

    /// The exit code, the output and the calls of `mise` of one run.
    fn run(&self, cloud: Option<&str>) -> (Option<i32>, String, Vec<String>) {
        let _ = fs::remove_file(self.bin.join("calls"));
        let mut command = Command::new("/bin/bash");
        command
            .arg(repo_root().join(SCRIPT))
            .current_dir(&self.root)
            .env_clear()
            .envs(crate::common::profile_env())
            .env("PATH", &self.bin);
        if let Some(value) = cloud {
            command.env("CLAUDE_CODE_REMOTE", value);
        }
        let done = command.output().expect("bash");
        let calls = fs::read_to_string(self.bin.join("calls")).unwrap_or_default();
        (
            done.status.code(),
            text(&done.stdout) + &text(&done.stderr),
            calls.lines().map(str::to_string).collect(),
        )
    }
}

fn settings(file: &str) -> toml::Value {
    toml::from_str(&fs::read_to_string(repo_root().join(file)).expect(file)).expect("toml")
}

#[test]
fn installs_only_in_a_cloud_session_without_the_directory() {
    let clone = Clone::new("cloud-test-deps", INSTALLS);
    for cloud in [None, Some("false")] {
        assert_eq!(clone.run(cloud), (Some(0), String::new(), Vec::new()), "{cloud:?}");
    }

    let (code, output, calls) = clone.run(Some("true"));
    assert_eq!(code, Some(0), "{output}");
    assert_eq!(calls, ["tests exec -- bun install --frozen-lockfile"], "{output}");

    // The second run finds the directory and installs nothing.
    let (code, output, calls) = clone.run(Some("true"));
    assert_eq!((code, calls), (Some(0), Vec::new()), "{output}");
    assert!(output.contains("すでにある"), "{output}");
}

/// The command the script reads is the value of `[node] install`, which `harness cloud-check` also runs.
#[test]
fn runs_the_command_of_node_install() {
    let clone = Clone::new("cloud-test-deps-command", INSTALLS);
    let install = settings(CONFIG)["node"]["install"]
        .as_str()
        .expect("install")
        .to_string();
    let (_, output, _) = clone.run(Some("true"));
    assert!(
        output.contains(&format!("テストの依存を入れる: {install}\n")),
        "{output}"
    );

    // Without a value to read, it says so and fails.
    let empty = Clone::new("cloud-test-deps-empty", INSTALLS);
    fs::write(empty.root.join(CONFIG), "[node]\n[tasks]\ninstall = \"mise\"\n").expect(CONFIG);
    let (code, output, calls) = empty.run(Some("true"));
    assert_eq!((code, calls), (Some(1), Vec::new()), "{output}");
    assert!(output.contains("読めない"), "{output}");
}

#[test]
fn a_failure_is_named_and_what_it_left_is_installed_again() {
    let failing = Clone::new(
        "cloud-test-deps-fails",
        &format!("{INSTALLS}; echo 'error: no server' >&2; exit 7"),
    );
    let (code, output, calls) = failing.run(Some("true"));
    assert_eq!((code, calls.len()), (Some(1), 1), "{output}");
    assert!(output.contains("error: no server"), "{output}");
    // It comes after what the command wrote, so that the end of the output, which the warning shows, holds it.
    let said = output.find("入れられなかった（終了コード 7").expect("the failure");
    assert!(said > output.find("error: no server").expect("the error"), "{output}");
    // The directory the failed install left does not count as installed.
    assert!(failing.root.join("tests/node_modules").is_dir());
    let (_, output, calls) = failing.run(Some("true"));
    assert_eq!(calls.len(), 1, "{output}");

    // A command that succeeds but leaves no directory is a failure.
    let nothing = Clone::new("cloud-test-deps-nothing", "exit 0");
    let (code, output, _) = nothing.run(Some("true"));
    assert_eq!(code, Some(1), "{output}");
}

/// The committed settings of this repository run the script at the start of a session, after the packages of the
/// system, and the settings delivered to derived repositories do not.
#[test]
fn only_this_repository_runs_the_script() {
    let rows = |file: &str| {
        settings(file)
            .get("phase")
            .and_then(|phase| phase.get("session_start"))
            .and_then(toml::Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let runs_it = |row: &toml::Value| row["args"][0].as_str() == Some(SCRIPT);
    assert!(
        !rows("src/agents_harness/template/.config/agent-harness.toml.seed")
            .iter()
            .any(runs_it)
    );
    let all = rows(CONFIG);
    let at = all.iter().position(runs_it).expect("the row of the script");
    assert_eq!(all[0]["args"][0].as_str(), Some(".config/cloud-packages.sh"));
    assert!(at > 0);
    // The row outlives the install, which gets its limit and then 10 seconds before it is killed.
    let script = fs::read_to_string(repo_root().join(SCRIPT)).expect(SCRIPT);
    let limit: i64 = script
        .split_once("CLOUD_TEST_DEPS_LIMIT:-")
        .and_then(|(_, rest)| rest.split_once('}'))
        .and_then(|(value, _)| value.parse().ok())
        .expect("the default limit");
    assert!(all[at]["timeout_seconds"].as_integer().expect("timeout_seconds") > limit + 10);
}
