//! Decision table for the runner that runs the test executables several at a time (`harness __test-run`, this repository's own check; →
//! docs/decisions/languages.md#check---harness-のテストは実行ファイルを-8-個ずつ同時に回す).
//!
//! Each row builds a small crate with the real cargo, under the toolchain these tests are built with, and without mise. Failing and passing examples are in
//! pairs: a run in which every executable passes and one in which one fails or ends by a signal (the others still run), a build that fails, doc tests (cargo
//! would hand them to the runner, so the run is refused), and a signal to the runner, after which no test executable is left.

mod common;

use std::fs;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};

use common::{Scratch, bin, git_tree, runs_under, text, wait_for};

const MANIFEST: &str = "[package]\nname = \"fixture\"\nversion = \"0.3.1\"\nedition = \"2024\"\n[workspace]\n";
const BUILD_SCRIPT: &str = "fn main() {\n    println!(\"cargo::rustc-env=FROM_BUILD=1\");\n}\n";

/// A clone that holds a crate with a build script, the unit tests of a binary, and the given integration tests.
fn fixture(label: &str, files: &[(&str, &str)]) -> (Scratch, PathBuf) {
    let scratch = Scratch::new(label);
    let mut all = vec![
        ("Cargo.toml", MANIFEST),
        ("build.rs", BUILD_SCRIPT),
        ("src/main.rs", "fn main() {}\n#[test]\nfn unit() {}\n"),
    ];
    all.extend_from_slice(files);
    let root = git_tree(&scratch, &all);
    (scratch, root)
}

/// `program args` in the clone with an environment of its own: the toolchain's directory and the system's on PATH (no mise), and none of the variables of
/// the build that runs these tests.
fn command(program: &Path, args: &[&str], root: &Path, scratch: &Scratch) -> Command {
    let toolchain = Path::new(env!("CARGO")).parent().expect("the directory of cargo");
    let mut command = Command::new(program);
    command
        .args(args)
        .current_dir(root)
        .env_clear()
        .envs(crate::common::profile_env())
        .stdin(Stdio::null())
        .env("PATH", format!("{}:/usr/bin:/bin", toolchain.display()))
        .env("HOME", &scratch.path)
        .env("AGENTS_HARNESS_LANG", "en");
    let real_home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    for (name, under_home) in [("CARGO_HOME", ".cargo"), ("RUSTUP_HOME", ".rustup")] {
        command.env(
            name,
            std::env::var_os(name).unwrap_or_else(|| real_home.join(under_home).into()),
        );
    }
    if let Some(toolchain) = std::env::var_os("RUSTUP_TOOLCHAIN") {
        command.env("RUSTUP_TOOLCHAIN", toolchain);
    }
    command
}

fn run(root: &Path, scratch: &Scratch) -> Output {
    command(&bin(), &["__test-run"], root, scratch)
        .output()
        .expect("harness starts")
}

/// An integration test that writes what it was given into the file `<name>.seen` in the package.
const SEEN: &str = r#"
#[test]
fn seen() {
    let mut rows: Vec<String> = std::env::vars()
        // The harness sets MISE_USE_VERSIONS_HOST for itself and every child, as in the check that runs these tests today. The two LLVM names come from
        // the coverage runtime when the harness that runs the tests is itself being measured. AGENTS_HARNESS_NOT_RUN is what the runner adds for the
        // records of skipped tests (`not_run`).
        .filter(|(key, _)| {
            !key.contains("LLVM_PROFILE")
                && !["MISE_USE_VERSIONS_HOST", "AGENTS_HARNESS_NOT_RUN", "_"].contains(&key.as_str())
        })
        .map(|(key, value)| format!("{key}={value}"))
        .collect();
    rows.sort();
    rows.push(format!("cwd={}", std::env::current_dir().unwrap().display()));
    std::fs::write("seen", rows.join("\n")).unwrap();
}
#[test]
fn printed() {
    println!("only-when-it-fails");
}
#[test]
#[ignore = "not run"]
fn left_out() {}
"#;

#[test]
fn a_passing_run_gives_the_tests_what_cargo_test_gives_them() {
    let (scratch, root) = fixture("test-run-pass", &[("tests/it.rs", SEEN)]);
    let cargo = command(Path::new(env!("CARGO")), &["test", "--quiet"], &root, &scratch)
        .output()
        .unwrap();
    assert!(cargo.status.success(), "{}", text(&cargo.stderr));
    let under_cargo = fs::read_to_string(root.join("seen")).unwrap();
    fs::remove_file(root.join("seen")).unwrap();

    let done = run(&root, &scratch);
    let out = text(&done.stdout);
    assert_eq!(done.status.code(), Some(0), "{out}{}", text(&done.stderr));
    assert_eq!(fs::read_to_string(root.join("seen")).unwrap(), under_cargo);
    assert!(
        under_cargo.contains("FROM_BUILD=1") && under_cargo.contains("CARGO_PKG_VERSION=0.3.1"),
        "{under_cargo}"
    );
    // One line for each executable, none of their output, and the same tests as cargo test: 3 run and 1 left out.
    assert!(
        out.contains("ok test it: 2 passed, 1 ignored") && out.contains("ok bin fixture: 1 passed"),
        "{out}"
    );
    assert!(
        out.contains("2 test executables: 3 passed, 0 failed, 1 ignored"),
        "{out}"
    );
    assert!(!out.contains("only-when-it-fails"), "{out}");
}

#[test]
fn a_failed_and_an_aborted_executable_are_named_and_the_others_still_run() {
    let failing =
        "#[test]\nfn broken() {\n    println!(\"printed-before-the-panic\");\n    panic!(\"the reason\");\n}\n";
    let aborting = "#[test]\nfn aborted() {\n    std::process::abort();\n}\n";
    let passing = "#[test]\nfn after() {\n    std::fs::write(\"ran\", \"\").unwrap();\n}\n";
    let (scratch, root) = fixture(
        "test-run-fail",
        &[
            ("tests/a_fails.rs", failing),
            ("tests/b_aborts.rs", aborting),
            ("tests/c_passes.rs", passing),
        ],
    );
    let done = run(&root, &scratch);
    let out = text(&done.stdout);
    assert_eq!(done.status.code(), Some(1), "{out}{}", text(&done.stderr));
    assert!(root.join("ran").is_file(), "{out}");
    assert!(
        out.contains("printed-before-the-panic") && out.contains("the reason"),
        "{out}"
    );
    // The end names each failed executable and its failed tests.
    let end = &out[out.rfind("test executables:").expect("totals")..];
    assert!(end.contains("test a_fails (exit code 101)\n    broken"), "{end}");
    assert!(end.contains("test b_aborts (ended by signal 6)"), "{end}");
    assert!(!end.contains("c_passes"), "{end}");
}

#[test]
fn a_build_that_fails_says_why_and_runs_nothing() {
    let (scratch, root) = fixture(
        "test-run-build",
        &[
            (
                "tests/a.rs",
                "#[test]\nfn a() {\n    std::fs::write(\"ran\", \"\").unwrap();\n}\n",
            ),
            ("tests/b.rs", "fn broken( {}\n"),
        ],
    );
    let done = run(&root, &scratch);
    let out = text(&done.stdout);
    assert_eq!(done.status.code(), Some(1), "{out}");
    assert!(out.contains("cargo test failed") && out.contains("tests/b.rs"), "{out}");
    assert!(!root.join("ran").exists(), "{out}");
}

/// cargo hands doc tests to the target runner too, which would pass them without running them.
#[test]
fn a_crate_with_doc_tests_is_refused() {
    let (scratch, root) = fixture(
        "test-run-doc",
        &[("src/lib.rs", "/// ```\n/// assert!(false);\n/// ```\npub fn f() {}\n")],
    );
    let done = run(&root, &scratch);
    let out = text(&done.stdout);
    assert_eq!(done.status.code(), Some(1), "{out}");
    assert!(out.contains("doc tests"), "{out}");
}

fn send(target: &str) {
    let sent = Command::new("kill")
        .args(["-s", "TERM", "--", target])
        .status()
        .unwrap();
    assert!(sent.success(), "{target}");
}

/// Starts a run of a test that sleeps, in a process group of its own, and waits until the test runs.
fn sleeping_run(root: &Path, scratch: &Scratch) -> Child {
    let mut command = command(&bin(), &["__test-run"], root, scratch);
    let mut child = command
        .process_group(0)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    if !wait_for(|| root.join("started").is_file()) {
        let _ = child.kill();
        panic!("the test did not start");
    }
    child
}

#[test]
fn a_signal_to_the_runner_or_its_group_ends_the_running_tests() {
    let sleeping = "#[test]\nfn sleeps() {\n    std::fs::write(\"started\", \"\").unwrap();\n    std::thread::sleep(std::time::Duration::from_secs(600));\n}\n";
    let (scratch, root) = fixture("test-run-signal", &[("tests/sleeps.rs", sleeping)]);
    let builds = root.canonicalize().unwrap().join("target");
    for to_group in [false, true] {
        let child = sleeping_run(&root, &scratch);
        assert!(runs_under(&builds), "the test executable is not seen");
        send(&if to_group {
            format!("-{}", child.id())
        } else {
            child.id().to_string()
        });
        let done = child.wait_with_output().unwrap();
        assert_eq!(done.status.code(), Some(128 + 15), "{}", text(&done.stdout));
        assert!(
            wait_for(|| !runs_under(&builds)),
            "the test executable stayed (group: {to_group})"
        );
        fs::remove_file(root.join("started")).unwrap();
    }
}

#[test]
fn a_reader_that_goes_away_ends_the_running_tests() {
    let passing = "#[test]\nfn first() {}\n";
    // Ends only after the reader is gone, so the runner has a line left to write.
    let waiting = "#[test]\nfn second() {\n    while !std::path::Path::new(\"closed\").exists() {\n        std::thread::sleep(std::time::Duration::from_millis(20));\n    }\n}\n";
    let sleeping = "#[test]\nfn sleeps() {\n    std::fs::write(\"started\", \"\").unwrap();\n    std::thread::sleep(std::time::Duration::from_secs(600));\n}\n";
    let (scratch, root) = fixture(
        "test-run-pipe",
        &[
            ("tests/a.rs", passing),
            ("tests/b.rs", waiting),
            ("tests/c.rs", sleeping),
        ],
    );
    let builds = root.canonicalize().unwrap().join("target");
    let mut child = sleeping_run(&root, &scratch);
    drop(child.stdout.take());
    fs::write(root.join("closed"), "").unwrap();
    assert!(
        wait_for(|| child.try_wait().unwrap().is_some()),
        "the runner did not end"
    );
    // 141 from the runner, or SIGPIPE itself when the rest of a line is written as the process exits.
    let status = child.wait().unwrap();
    assert!(
        status.code() == Some(128 + 13) || status.signal() == Some(13),
        "{status:?}"
    );
    assert!(wait_for(|| !runs_under(&builds)), "the test executable stayed");
}

#[test]
fn a_temporary_directory_that_cannot_be_made_is_told() {
    let (scratch, root) = fixture("test-run-tmp", &[]);
    let done = command(&bin(), &["__test-run"], &root, &scratch)
        .env("TMPDIR", root.join("no-such-directory"))
        .output()
        .unwrap();
    let out = text(&done.stdout);
    assert_eq!(done.status.code(), Some(1), "{out}");
    assert!(out.contains("cannot make a temporary directory"), "{out}");
}
