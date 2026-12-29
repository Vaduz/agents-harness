//! Decision table for the test coverage guard (`harness coverage`. →
//! src/agents_harness/docs/languages.md#テストのカバレッジ).
//!
//! The command is launched in a temporary git clone whose index holds a Rust source. Most rows judge a report that is
//! given with `--lcov`, so no measuring tool is needed. The rows that measure put fake `cargo`, `cargo-llvm-cov` and `rustc`
//! on a PATH that holds nothing else, so neither mise nor a real toolchain is reached. Failing and passing examples are in
//! pairs: a share below the limit stops and one at the limit does not, too few changed lines are not judged and
//! the minimum number is, test code is not counted and the same lines outside it are, a missing tool does not fail the run
//! and `--strict` makes it fail.

mod common;

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use common::{
    Scratch, bare_path, bin, copy_exec, fake_bin, git, git_as, git_tree, runs_under, text, wait_for, write, write_exec,
};

const CARGO_TOML: &str = "[package]\nname = \"x\"\nversion = \"0.1.0\"\n";

/// A source of `count` lines, each one statement (line N is `fn fN() {}`).
fn source(count: u32) -> String {
    let mut body = String::new();
    for n in 1..=count {
        let _ = writeln!(body, "fn f{n}() {{}}");
    }
    body
}

/// A clone that tracks Cargo.toml and the given files, all in the index.
fn rust_clone(label: &str, files: &[(&str, &str)]) -> (Scratch, PathBuf) {
    let scratch = Scratch::new(label);
    let mut all = vec![("Cargo.toml", CARGO_TOML)];
    all.extend_from_slice(files);
    let root = git_tree(&scratch, &all);
    (scratch, root)
}

/// Writes an lcov report in the clone: (file, [(line, count)]).
fn report(root: &Path, files: &[(&str, &[(u32, u64)])]) -> PathBuf {
    let mut body = String::new();
    for (rel, lines) in files {
        let _ = write!(body, "TN:\nSF:{}\n", root.join(rel).display());
        for (line, count) in *lines {
            let _ = writeln!(body, "DA:{line},{count}");
        }
        body.push_str("end_of_record\n");
    }
    let path = root.join(".tools/report.lcov");
    write(root, ".tools/report.lcov", &body);
    path
}

/// The lines 1..=n of a file, the first `covered` of which ran.
fn ran(n: u32, covered: u32) -> Vec<(u32, u64)> {
    (1..=n).map(|line| (line, u64::from(line <= covered))).collect()
}

/// Launches `harness coverage` in the clone and returns (exit code, standard output). The PATH holds git, and the fake
/// tools when `tools` is set.
fn coverage(root: &Path, args: &[&str], tools: bool) -> (i32, String) {
    let done = coverage_command(root, args, tools).output().expect("coverage");
    (done.status.code().unwrap_or(-1), text(&done.stdout))
}

/// The command `coverage` starts.
fn coverage_command(root: &Path, args: &[&str], tools: bool) -> Command {
    let outside = root.parent().unwrap();
    let bare = bare_path(outside);
    let path = if tools {
        format!("{}:{bare}", root.join(".tools/bin").display())
    } else {
        bare
    };
    let mut command = Command::new(bin());
    command
        .arg("coverage")
        .args(args)
        .current_dir(root)
        .env_clear()
        .envs(crate::common::profile_env())
        .env(common::LANG_ENV, common::LANG_JA)
        .env("HOME", outside)
        .env("PATH", path)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_AUTHOR_NAME", "someone");
    command
}

/// Judges the report with `--lcov`.
fn judged(root: &Path, report: &Path) -> (i32, String) {
    coverage(root, &["--lcov", &report.to_string_lossy()], false)
}

fn settings(root: &Path, body: &str) {
    write(root, ".config/agent-harness.toml", &format!("[coverage]\n{body}\n"));
}

/// Fake toolchain: `cargo` writes the report `.tools/report.lcov` to the `--output-path` it is given, appends its
/// arguments and the git variable it can see to `.tools/cargo.log`, and ends with `code`. `cargo-llvm-cov` exists only so
/// that it resolves. `rustc` names a sysroot that has the LLVM tools when `llvm_tools` is set.
fn toolchain(root: &Path, code: i32, llvm_tools: bool) {
    let bin_dir = root.join(".tools/bin");
    let log = root.join(".tools/cargo.log");
    fake_bin(
        &bin_dir,
        "cargo",
        &format!(
            "echo \"$* GIT_AUTHOR_NAME=${{GIT_AUTHOR_NAME:-unset}} DEBUG=${{CARGO_PROFILE_DEV_DEBUG:-unset}}\" >> '{log}'\n\
             [ \"$1 $2\" = 'llvm-cov clean' ] && exit 0\n\
             if [ \"$1\" = metadata ]; then while IFS= read -r line || [ -n \"$line\" ]; do printf '%s\\n' \"$line\"; done < '{metadata}'; exit 0; fi\n\
             out=\n\
             while [ $# -gt 0 ]; do [ \"$1\" = --output-path ] && out=\"$2\"; shift; done\n\
             [ {code} -ne 0 ] && echo 'test a_test ... FAILED' && exit {code}\n\
             while IFS= read -r line || [ -n \"$line\" ]; do printf '%s\\n' \"$line\"; done < '{report}' > \"$out\"\n\
             if [ -e '{old_executable}' ]; then while IFS= read -r line || [ -n \"$line\" ]; do printf '%s\\n' \"$line\"; done < '{old_rows}' >> \"$out\"; fi",
            log = log.display(),
            metadata = root.join(".tools/metadata.json").display(),
            report = root.join(".tools/report.lcov").display(),
            old_executable = old_executable(root).display(),
            old_rows = root.join(".tools/old.lcov").display()
        ),
    );
    write(
        root,
        ".tools/metadata.json",
        &format!(
            "{{\"target_directory\":\"{}\",\"packages\":[{{\"name\":\"x\",\"targets\":[{{\"name\":\"x\",\"kind\":[\"lib\"]}}]}}]}}",
            root.join("target").display()
        ),
    );
    fake_bin(&bin_dir, "cargo-llvm-cov", "exit 0");
    let sysroot = root.join(".tools/sysroot");
    fake_bin(
        &bin_dir,
        "rustc",
        &format!(
            "case \"$*\" in *--print*) echo '{}';; *-vV*) echo 'host: x86_64-unknown-linux-gnu';; esac",
            sysroot.display()
        ),
    );
    if llvm_tools {
        write(
            root,
            ".tools/sysroot/lib/rustlib/x86_64-unknown-linux-gnu/bin/llvm-profdata",
            "",
        );
    }
}

/// Where the measuring tool keeps the build, and the executable of an older build of the workspace's target `x` that the
/// fake `cargo` puts the rows of `.tools/old.lcov` into the report for, for as long as it exists.
fn old_executable(root: &Path) -> PathBuf {
    root.join("target/llvm-cov-target/debug/deps/x-0a1b2c3d4e5f6071")
}

/// Every call the fake `cargo` got, in order.
fn calls(root: &Path) -> Vec<String> {
    fs::read_to_string(root.join(".tools/cargo.log")).map_or_default(|body| body.lines().map(str::to_string).collect())
}

/// The calls that measured (the ones that name where the report goes).
fn measured(root: &Path) -> Vec<String> {
    calls(root)
        .into_iter()
        .filter(|call| call.contains("--output-path"))
        .collect()
}

/// The calls that removed the raw measurement files.
fn cleaned(root: &Path) -> Vec<String> {
    calls(root)
        .into_iter()
        .filter(|call| call.starts_with("llvm-cov clean"))
        .collect()
}

#[test]
fn a_repository_without_the_language_is_told_nothing() {
    let scratch = Scratch::new("coverage-run-no-language");
    let root = git_tree(&scratch, &[("src/lib.rs", &source(20)), ("README.md", "x\n")]);
    let (code, out) = coverage(&root, &[], false);
    assert_eq!((code, out.as_str()), (0, ""), "{out}");
    // Pair: the same sources with a Cargo.toml tracked have the language, and it says what it did not measure.
    let (_scratch, root) = rust_clone("coverage-run-with-language", &[("README.md", "x\n")]);
    let (code, out) = coverage(&root, &[], false);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("· rust: 変えた .rs のファイルが無いので、カバレッジを測っていない"),
        "{out}"
    );
    // Switched off in the settings: silent again.
    settings(&root, "enabled = false");
    let (code, out) = coverage(&root, &[], false);
    assert_eq!((code, out.as_str()), (0, ""), "{out}");
}

#[test]
fn a_share_below_the_limit_stops_the_commit_and_one_at_the_limit_does_not() {
    // 10 changed lines, 8 of them run: exactly 80% passes.
    let (_scratch, root) = rust_clone("coverage-run-at-limit", &[("src/lib.rs", &source(10))]);
    let given = report(&root, &[("src/lib.rs", &ran(10, 8))]);
    let (code, out) = judged(&root, &given);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("✓ rust: 変えた行 8/10（80.0%）。下限 80%・全体 80.0%（参考）"),
        "{out}"
    );
    // 7 of 10: 70% stops, lists the lines that did not run with the file, and says how to fix it.
    let (_scratch, root) = rust_clone("coverage-run-below-limit", &[("src/lib.rs", &source(10))]);
    let given = report(&root, &[("src/lib.rs", &ran(10, 7))]);
    let (code, out) = judged(&root, &given);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("✗ rust: 変えた行 7/10（70.0%）が下限 80% に満たない"),
        "{out}"
    );
    assert!(
        out.contains("テストが実行していない行:\n  src/lib.rs: 8, 9, 10\n"),
        "{out}"
    );
    assert!(out.contains("直すには、これらの行を実行するテストを追加する"), "{out}");
}

#[test]
fn too_few_changed_lines_are_not_judged_and_the_minimum_number_is() {
    // 9 changed lines, none run: not judged.
    let (_scratch, root) = rust_clone("coverage-run-few", &[("src/lib.rs", &source(9))]);
    let given = report(&root, &[("src/lib.rs", &ran(9, 0))]);
    let (code, out) = judged(&root, &given);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("· rust: 数える変えた行が 9 行で、下限の 10 行より少ないので判定しない。テストが実行した行 0"),
        "{out}"
    );
    // Pair: 10 changed lines, none run: judged, and stopped.
    let (_scratch, root) = rust_clone("coverage-run-minimum", &[("src/lib.rs", &source(10))]);
    let given = report(&root, &[("src/lib.rs", &ran(10, 0))]);
    let (code, out) = judged(&root, &given);
    assert_eq!(code, 1, "{out}");
    // The limits are settings: a lower minimum number judges 9 lines, and a limit of 0 only measures.
    let (_scratch, root) = rust_clone("coverage-run-settings", &[("src/lib.rs", &source(9))]);
    let given = report(&root, &[("src/lib.rs", &ran(9, 0))]);
    settings(&root, "min_lines = 5");
    let (code, out) = judged(&root, &given);
    assert!(code == 1 && out.contains("変えた行 0/9（0.0%）"), "{out}");
    settings(&root, "min_lines = 5\nmin_changed = 0");
    let (code, out) = judged(&root, &given);
    assert!(
        code == 0 && out.contains("✓ rust: 変えた行 0/9（0.0%）。下限 0%"),
        "{out}"
    );
}

#[test]
fn only_lines_that_were_changed_and_instrumented_are_counted() {
    // 30 lines in the file; the commit changes the first 10 only (the rest were committed before), and lines 4 to 6 are
    // not in the report (comments and the like). The unrun lines elsewhere do not count against the commit.
    let scratch = Scratch::new("coverage-run-changed-only");
    let root = git_tree(&scratch, &[("Cargo.toml", CARGO_TOML), ("src/lib.rs", &source(30))]);
    git_as(&root, "t", &["commit", "-q", "-m", "first"]);
    let mut edited = source(30);
    for n in 1..=10 {
        edited = edited.replacen(&format!("fn f{n}() {{}}"), &format!("fn g{n}() {{ }}"), 1);
    }
    write(&root, "src/lib.rs", &edited);
    git(&root, &["add", "src/lib.rs"]);
    let lines: Vec<(u32, u64)> = (1..=30)
        .filter(|line| !(4..=6).contains(line))
        .map(|line| (line, u64::from(line <= 10)))
        .collect();
    let given = report(&root, &[("src/lib.rs", &lines)]);
    let (code, out) = judged(&root, &given);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("変えた行 7/7（100.0%）") || out.contains("数える変えた行が 7 行"),
        "{out}"
    );
    assert!(out.contains("全体 "), "{out}");
}

#[test]
fn test_code_is_not_counted_and_the_same_lines_outside_it_are() {
    // Lines 11 to 20 are a test module that the report says did not run. They are left out, so only lines 1 to 10 are
    // counted, and they all ran.
    let mut body = source(10);
    body.push_str("#[cfg(test)]\nmod tests {\n");
    for n in 1..=8 {
        let _ = writeln!(body, "    fn t{n}() {{}}");
    }
    body.push_str("}\n");
    let (_scratch, root) = rust_clone("coverage-run-test-module", &[("src/lib.rs", &body)]);
    let mut lines = ran(10, 10);
    lines.extend((13..=20).map(|line| (line, 0)));
    let given = report(&root, &[("src/lib.rs", &lines)]);
    let (code, out) = judged(&root, &given);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("✓ rust: 変えた行 10/10（100.0%）"), "{out}");
    // Pair: the same unrun lines in ordinary code are counted, and stop the commit.
    let (_scratch, root) = rust_clone("coverage-run-not-test-module", &[("src/lib.rs", &source(20))]);
    let mut lines = ran(10, 10);
    lines.extend((11..=20).map(|line| (line, 0)));
    let given = report(&root, &[("src/lib.rs", &lines)]);
    let (code, out) = judged(&root, &given);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("変えた行 10/20（50.0%）"), "{out}");
    // A test module whose end cannot be found is not left out, and the command says where.
    let broken = format!("{}#[cfg(test)]\nmod tests {{\n    fn t() {{}}\n  }}\n", source(10));
    let (_scratch, root) = rust_clone("coverage-run-unclosed", &[("src/lib.rs", &broken)]);
    let given = report(&root, &[("src/lib.rs", &ran(10, 10))]);
    let (code, out) = judged(&root, &given);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("#[cfg(test)] の項目の終わりが見つからないので、除外していない: src/lib.rs:11"),
        "{out}"
    );
}

#[test]
fn files_matching_exclude_and_test_files_are_not_counted() {
    let (_scratch, root) = rust_clone(
        "coverage-run-exclude",
        &[
            ("src/lib.rs", &source(10)),
            ("gen/api.rs", &source(10)),
            ("src/tests.rs", &source(10)),
            ("src/main.rs", "#[cfg(test)]\nmod tests;\n"),
        ],
    );
    let given = report(
        &root,
        &[
            ("src/lib.rs", &ran(10, 10)),
            ("gen/api.rs", &ran(10, 0)),
            ("src/tests.rs", &ran(10, 0)),
        ],
    );
    // Without the setting, gen/api.rs counts (the test file never does).
    let (code, out) = judged(&root, &given);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("変えた行 10/20（50.0%）"), "{out}");
    settings(&root, "exclude = [\"^gen/\"]");
    let (code, out) = judged(&root, &given);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("変えた行 10/10（100.0%）"), "{out}");
    // An expression that cannot be read stops with the expression, instead of being ignored.
    settings(&root, "exclude = [\"(\"]");
    let (code, out) = judged(&root, &given);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("✗ [coverage] exclude の正規表現を読めない: ("), "{out}");
}

/// The pair of the test above: the file named `tests.rs` is left out only when its parent declares it with
/// `#[cfg(test)] mod tests;`, and a plain `mod tests;` makes it code that is counted.
#[test]
fn a_file_named_tests_is_left_out_only_when_its_parent_declares_it_as_test_code() {
    let given_for = |declaration: &str| {
        let (scratch, root) = rust_clone(
            "coverage-run-declared",
            &[
                ("src/lib.rs", &source(10)),
                ("src/tests.rs", &source(10)),
                ("src/main.rs", declaration),
            ],
        );
        let given = report(&root, &[("src/lib.rs", &ran(10, 10)), ("src/tests.rs", &ran(10, 0))]);
        let (code, out) = judged(&root, &given);
        drop(scratch);
        (code, out)
    };
    let (code, out) = given_for("#[cfg(test)]\nmod tests;\n");
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("変えた行 10/10（100.0%）"), "{out}");
    let (code, out) = given_for("mod tests;\n");
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("変えた行 10/20（50.0%）"), "{out}");
}

#[test]
fn a_file_that_differs_from_the_index_is_set_aside_and_said_so() {
    let (_scratch, root) = rust_clone(
        "coverage-run-unstaged",
        &[("src/lib.rs", &source(10)), ("src/other.rs", &source(10))],
    );
    // Edit after staging: the line numbers of src/lib.rs no longer match what is committed.
    write(&root, "src/lib.rs", &format!("// moved\n{}", source(10)));
    let given = report(&root, &[("src/lib.rs", &ran(11, 0)), ("src/other.rs", &ran(10, 10))]);
    let (code, out) = judged(&root, &given);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains(
            "index とワーキングツリーの内容が違う 1 件のファイルは、行番号が合わないので判定していない: src/lib.rs"
        ),
        "{out}"
    );
    assert!(out.contains("✓ rust: 変えた行 10/10（100.0%）"), "{out}");
}

/// A clone with `body` committed as `src/lib.rs`.
fn committed(label: &str, body: &str) -> (Scratch, PathBuf) {
    let (scratch, root) = rust_clone(label, &[("src/lib.rs", body)]);
    git_as(&root, "someone", &["commit", "-qm", "base"]);
    (scratch, root)
}

fn stage(root: &Path, rel: &str, body: &str) {
    write(root, rel, body);
    git(root, &["add", "--", rel]);
}

#[test]
fn the_changed_lines_are_found_whatever_the_git_settings_say() {
    // Each row: a setting, and the attribute of the sources it works through (empty: none).
    for (row, (key, value, attribute)) in [
        ("core.quotePath", "true", ""),
        ("diff.noprefix", "true", ""),
        ("diff.mnemonicPrefix", "true", ""),
        ("diff.up.textconv", "head -1", "*.rs diff=up"),
        ("color.ui", "always", ""),
        ("core.quotePath", "true", "*.rs -diff"),
    ]
    .into_iter()
    .enumerate()
    {
        let (_scratch, root) = committed(&format!("coverage-settings-{row}"), "");
        git(&root, &["config", key, value]);
        write(&root, ".git/info/attributes", attribute);
        let lcov = report(&root, &[("src/lib.rs", &ran(20, 0))]);
        let (code, out) = judged(&root, &lcov);
        assert_eq!(code, 0, "{key} {attribute} without a change: {out}");
        let (code, out) = coverage(&root, &[], false);
        assert_eq!(code, 0, "{key} {attribute}: {out}");
        assert!(out.contains("変えた .rs のファイルが無い"), "{key} {attribute}: {out}");

        stage(&root, "src/lib.rs", &source(20));
        let (code, out) = judged(&root, &lcov);
        assert_eq!(code, 1, "{key} {attribute}: {out}");
        assert!(out.contains("0/20"), "{key} {attribute}: {out}");
    }
}

#[test]
fn an_added_line_that_starts_like_a_file_header_keeps_the_later_lines_of_the_file() {
    let (_scratch, root) = committed("coverage-header-like", &source(30));
    let body = source(30).replace("fn f2() {}\n", "++ b/gone.rs\n");
    let body = (20..=30).fold(body, |body, n| {
        body.replace(&format!("fn f{n}() {{}}"), &format!("fn g{n}() {{}}"))
    });
    stage(&root, "src/lib.rs", &body);
    let lcov = report(&root, &[("src/lib.rs", &ran(30, 0))]);
    let (code, out) = judged(&root, &lcov);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("0/12"), "{out}");
}

#[test]
fn unchanged_lines_between_two_changes_are_not_counted() {
    let (_scratch, root) = committed("coverage-inter-hunk", &source(30));
    git(&root, &["config", "diff.interHunkContext", "5"]);
    let body = (1..=12).fold(source(30), |body, n| {
        let line = n * 2;
        body.replace(&format!("fn f{line}() {{}}"), &format!("fn g{line}() {{}}"))
    });
    stage(&root, "src/lib.rs", &body);
    let lcov = report(&root, &[("src/lib.rs", &ran(30, 0))]);
    let (_, out) = judged(&root, &lcov);
    assert!(out.contains("0/12"), "{out}");
}

#[test]
fn a_moved_file_is_not_all_new_when_the_user_turned_the_detection_off() {
    let (_scratch, root) = committed("coverage-renames", &source(30));
    git(&root, &["config", "diff.renames", "false"]);
    git(&root, &["mv", "src/lib.rs", "src/moved.rs"]);
    stage(&root, "src/moved.rs", &source(30).replace("fn f2() {}", "fn g2() {}"));
    let lcov = report(&root, &[("src/moved.rs", &ran(30, 0))]);
    let (code, out) = judged(&root, &lcov);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("1 行"), "{out}");
}

#[test]
fn a_report_that_cannot_be_read_and_an_unknown_argument_are_told() {
    let (_scratch, root) = rust_clone("coverage-run-bad-input", &[("src/lib.rs", &source(10))]);
    let (code, out) = coverage(&root, &["--lcov", "missing.lcov"], false);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("✗ rust: レポートを読めない: missing.lcov"), "{out}");
    let (code, out) = coverage(&root, &["--lcov"], false);
    assert_eq!(code, 2, "{out}");
    let (code, _) = coverage(&root, &["--nothing"], false);
    assert_eq!(code, 2);
}

#[test]
fn a_missing_tool_is_told_and_does_not_fail_the_run_unless_strict() {
    let (_scratch, root) = rust_clone("coverage-run-tool-missing", &[("src/lib.rs", &source(10))]);
    let (code, out) = coverage(&root, &[], false);
    assert_eq!(code, 0, "failed only because a tool is missing: {out}");
    assert!(
        out.contains(
            "— rust: cargo-llvm-cov・llvm-tools が無いので、カバレッジを測っていない。インストールする: mise install github:taiki-e/cargo-llvm-cov && rustup component add llvm-tools"
        ),
        "{out}"
    );
    assert!(!out.contains("✓") && !out.contains("✗"), "{out}");
    let (code, out) = coverage(&root, &["--strict"], false);
    assert_eq!(code, 1, "--strict does not fail on a missing tool: {out}");
    // Only the component missing: it is named alone.
    toolchain(&root, 0, false);
    let given = report(&root, &[("src/lib.rs", &ran(10, 10))]);
    assert!(given.is_file());
    let (code, out) = coverage(&root, &[], true);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains(
            "llvm-tools が無いので、カバレッジを測っていない。インストールする: rustup component add llvm-tools"
        ),
        "{out}"
    );
    assert!(calls(&root).is_empty(), "started cargo although tools are missing");
}

#[test]
fn with_the_tools_it_measures_through_cargo_and_judges_the_report() {
    let (_scratch, root) = rust_clone("coverage-run-measure", &[("src/lib.rs", &source(10))]);
    report(&root, &[("src/lib.rs", &ran(10, 10))]);
    toolchain(&root, 0, true);
    let (code, out) = coverage(&root, &[], true);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("✓ rust: 変えた行 10/10（100.0%）"), "{out}");
    let calls = measured(&root);
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert!(
        calls[0].starts_with("llvm-cov --workspace --no-fail-fast --lcov --output-path "),
        "{calls:?}"
    );
    // The git variables are dropped, and the build has no debug information.
    assert!(calls[0].ends_with("GIT_AUTHOR_NAME=unset DEBUG=0"), "{calls:?}");
    // The raw measurement files are removed once, after the measurement, and only them (`--profraw-only`): the merged data and
    // the build stay.
    let all = crate::calls(&root);
    assert_eq!(all.len(), 3, "{all:?}");
    assert!(all[0].starts_with("metadata --no-deps "), "{all:?}");
    assert!(all[2].starts_with("llvm-cov clean --profraw-only "), "{all:?}");
    assert_eq!(cleaned(&root).len(), 1, "{all:?}");
    // Pair: with a report that runs 7 of 10, the same measurement stops the commit.
    report(&root, &[("src/lib.rs", &ran(10, 7))]);
    let (code, out) = coverage(&root, &[], true);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("変えた行 7/10（70.0%）"), "{out}");
}

/// A source of 20 lines: the 10 statements `source(10)` has, then 10 lines of comment (which the report never lists).
fn source_with_comments() -> String {
    let mut body = source(10);
    for n in 11..=20 {
        let _ = writeln!(body, "// comment {n}");
    }
    body
}

/// Puts an executable at `path` (a script; its content does not matter, only its name and its mode).
fn executable_at(path: &Path) {
    fake_bin(
        path.parent().unwrap(),
        path.file_name().unwrap().to_str().unwrap(),
        "exit 0",
    );
}

/// The rows an old executable adds to the report: the lines 11..=20, which are comments in today's source, as not run.
fn write_old_rows(root: &Path) {
    let mut body = format!("TN:\nSF:{}\n", root.join("src/lib.rs").display());
    for line in 11..=20 {
        let _ = writeln!(body, "DA:{line},0");
    }
    body.push_str("end_of_record\n");
    write(root, ".tools/old.lcov", &body);
}

#[test]
fn the_lines_of_an_old_build_do_not_count_and_the_lines_of_this_build_that_did_not_run_still_do() {
    let (_scratch, root) = rust_clone("coverage-run-old-build", &[("src/lib.rs", &source_with_comments())]);
    toolchain(&root, 0, true);
    write_old_rows(&root);
    // The executable of an older build (another hash), the files that must stay (a crate of another package, the
    // normal build directory of cargo), and an unrelated executable that is not the workspace's.
    let old = old_executable(&root);
    executable_at(&old);
    let other_package = root.join("target/llvm-cov-target/debug/deps/serde-0a1b2c3d4e5f6071");
    executable_at(&other_package);
    let normal = root.join("target/debug/deps/x-0a1b2c3d4e5f6071");
    executable_at(&normal);
    let launcher = root.join("target/debug/x");
    executable_at(&launcher);

    // Passing example: the whole commit adds 20 lines, the 10 comments among them. The old executable is removed before the
    // measurement, so its rows for the comments are not in the report, and the share is 10 of 10.
    report(&root, &[("src/lib.rs", &ran(10, 10))]);
    let (code, out) = coverage(&root, &[], true);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("✓ rust: 変えた行 10/10（100.0%）"), "{out}");
    assert!(
        out.contains("· rust: 古いビルドの実行ファイルを削除した（1 個。レポートに古い行が残らないようにする）"),
        "{out}"
    );
    assert!(!old.exists(), "the executable from the old build remains");
    assert!(other_package.exists(), "removed even the crate of another package");
    assert!(
        normal.exists() && launcher.exists(),
        "removed even the normal build directory of cargo"
    );
    // Pair: a run with nothing old left says nothing about removing, and judges the same.
    let (code, out) = coverage(&root, &[], true);
    assert_eq!(code, 0, "{out}");
    assert!(!out.contains("古いビルド"), "{out}");

    // Failing example: a line of this build that the tests did not run still counts, with the old executable present
    // again. Only the 3 lines are listed, and the 10 comments are not.
    executable_at(&old);
    report(&root, &[("src/lib.rs", &ran(10, 7))]);
    let (code, out) = coverage(&root, &[], true);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("変えた行 7/10（70.0%）"), "{out}");
    assert!(out.contains("src/lib.rs: 8, 9, 10"), "{out}");
}

#[test]
fn an_old_executable_that_is_not_a_target_of_the_workspace_is_not_removed_and_its_rows_stay() {
    // Pair of the test above: the same rows come from an executable that the workspace does not own, so the removal does not
    // reach it and the commit stops on the comments, as the tool reports them.
    let (_scratch, root) = rust_clone(
        "coverage-run-old-build-foreign",
        &[("src/lib.rs", &source_with_comments())],
    );
    toolchain(&root, 0, true);
    write_old_rows(&root);
    let old = old_executable(&root);
    executable_at(&old);
    // The fake adds the rows while `old` exists, and `old` is the workspace's: make it look foreign by metadata that
    // names another target.
    write(
        &root,
        ".tools/metadata.json",
        &format!(
            "{{\"target_directory\":\"{}\",\"packages\":[{{\"name\":\"y\",\"targets\":[{{\"name\":\"y\",\"kind\":[\"lib\"]}}]}}]}}",
            root.join("target").display()
        ),
    );
    report(&root, &[("src/lib.rs", &ran(10, 10))]);
    let (code, out) = coverage(&root, &[], true);
    assert_eq!(code, 1, "{out}");
    assert!(
        old.exists(),
        "removed something that is not the target of the workspace"
    );
    assert!(out.contains("変えた行 10/20（50.0%）"), "{out}");
    assert!(!out.contains("古いビルド"), "{out}");
}

#[test]
fn a_failing_measurement_fails_the_run_and_shows_the_end_of_its_output() {
    let (_scratch, root) = rust_clone("coverage-run-measure-fails", &[("src/lib.rs", &source(10))]);
    report(&root, &[("src/lib.rs", &ran(10, 10))]);
    toolchain(&root, 101, true);
    let (code, out) = coverage(&root, &[], true);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("✗ rust: 測定中のビルドかテストが失敗した（終了コード 101）ので、判定していない"),
        "{out}"
    );
    assert!(out.contains("test a_test ... FAILED"), "{out}");
    // The raw files of a run that failed are of no use either, so they are removed too.
    assert_eq!(cleaned(&root).len(), 1, "{:?}", crate::calls(&root));
}

#[test]
fn removing_the_raw_files_is_left_alone_when_it_fails_and_is_not_done_without_a_measurement() {
    let (_scratch, root) = rust_clone("coverage-run-clean-fails", &[("src/lib.rs", &source(10))]);
    report(&root, &[("src/lib.rs", &ran(10, 10))]);
    toolchain(&root, 0, true);
    // A `cargo` that cannot remove: it still measures. The verdict and the exit code are the same, and nothing is said of it.
    let log = root.join(".tools/cargo.log");
    fake_bin(
        &root.join(".tools/bin"),
        "cargo",
        &format!(
            "echo \"$*\" >> '{log}'\n\
             [ \"$1 $2\" = 'llvm-cov clean' ] && echo 'error: cannot remove' >&2 && exit 1\n\
             out=\n\
             while [ $# -gt 0 ]; do [ \"$1\" = --output-path ] && out=\"$2\"; shift; done\n\
             while IFS= read -r line || [ -n \"$line\" ]; do printf '%s\\n' \"$line\"; done < '{report}' > \"$out\"",
            log = log.display(),
            report = root.join(".tools/report.lcov").display()
        ),
    );
    let (code, out) = coverage(&root, &[], true);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("✓ rust: 変えた行 10/10（100.0%）"), "{out}");
    assert!(!out.contains("cannot remove"), "{out}");
    assert_eq!(cleaned(&root).len(), 1, "{:?}", crate::calls(&root));
    // Pair: a report given with `--lcov` starts no measurement, so nothing is removed either (no `cargo` call at all).
    let _ = fs::remove_file(&log);
    let given = root.join(".tools/report.lcov");
    let (code, out) = coverage(&root, &["--lcov", &given.to_string_lossy()], true);
    assert_eq!(code, 0, "{out}");
    assert!(crate::calls(&root).is_empty(), "{:?}", crate::calls(&root));
}

#[test]
fn always_measures_even_when_nothing_changed_and_otherwise_it_does_not() {
    let (_scratch, root) = rust_clone("coverage-run-always", &[("README.md", "x\n")]);
    report(&root, &[("src/lib.rs", &ran(10, 10))]);
    toolchain(&root, 0, true);
    let (code, out) = coverage(&root, &[], true);
    assert_eq!(code, 0, "{out}");
    assert!(
        calls(&root).is_empty(),
        "started cargo although there are no changed lines: {out}"
    );
    let (code, out) = coverage(&root, &["--always"], true);
    assert_eq!(code, 0, "{out}");
    assert_eq!(measured(&root).len(), 1, "{out}");
    assert!(
        out.contains("· rust: 数える変えた行が 0 行で、下限の 10 行より少ないので判定しない"),
        "{out}"
    );
    // A failing test run fails `--always` even with nothing changed: the step is also the test run.
    toolchain(&root, 101, true);
    let (code, out) = coverage(&root, &["--always"], true);
    assert_eq!(code, 1, "{out}");
}

// `--install` installs what is missing, in the language's own way: the tool by mise (by its declared name, with no version) and the
// component by rustup. With `[coverage] install = false` nothing is installed. Fake `mise` and `rustup` write their arguments to a
// log; `mise which` answers that nothing is installed.
#[test]
fn install_adds_the_missing_tool_and_component_and_install_false_adds_nothing() {
    let (_scratch, root) = rust_clone("coverage-run-install", &[("README.md", "x\n")]);
    let bin_dir = root.join(".tools/bin");
    let log = root.join(".tools/install.log");
    fake_bin(
        &bin_dir,
        "mise",
        &format!(
            "case \"$1\" in\n which) exit 1;;\n exec) shift 2; exec \"$@\";;\n *) echo \"mise $*\" >> '{log}'; exit 0;;\nesac",
            log = log.display()
        ),
    );
    fake_bin(
        &bin_dir,
        "rustup",
        &format!("echo \"rustup $*\" >> '{}'", log.display()),
    );
    let calls = |root: &Path| {
        fs::read_to_string(root.join(".tools/install.log"))
            .map_or_default(|body| body.lines().map(str::to_string).collect::<Vec<_>>())
    };
    let (code, out) = coverage(&root, &["--install"], true);
    assert_eq!(code, 0, "{out}");
    assert_eq!(
        calls(&root),
        [
            "mise install github:taiki-e/cargo-llvm-cov",
            "rustup component add llvm-tools"
        ],
        "{out}"
    );
    assert!(
        out.contains("カバレッジのツールをインストールした: github:taiki-e/cargo-llvm-cov"),
        "{out}"
    );
    assert!(out.contains("toolchain に component を追加した: llvm-tools"), "{out}");
    // Pair: switched off, nothing is installed (and the missing tools are still told). Without `--install` neither.
    fs::remove_file(&log).unwrap();
    settings(&root, "install = false");
    let (code, out) = coverage(&root, &["--install"], true);
    assert_eq!(code, 0, "{out}");
    assert!(calls(&root).is_empty(), "{:?}", calls(&root));
    assert!(out.contains("カバレッジを測っていない"), "{out}");
    settings(&root, "");
    let (_code, _out) = coverage(&root, &[], true);
    assert!(calls(&root).is_empty(), "installed without --install");
}

/// The fake `cargo` of the `--parallel` form: it answers the steps of the tool, and for `test` it names one test executable (`.tools/bin/one-test`,
/// which ends with `code`) and hands it to the runner it was given, as cargo does.
fn parallel_toolchain(root: &Path, code: i32) {
    toolchain(root, 0, true);
    let bin_dir = root.join(".tools/bin");
    let executable = bin_dir.join("one-test");
    fake_bin(
        &bin_dir,
        "one-test",
        &format!(
            "echo \"${{FROM_SHOW_ENV-unset}}|${{CARGO_TARGET_DIR-unset}}|${{CARGO_LLVM_COV_SHOW_ENV-unset}}|$*\" > '{seen}'\n\
             echo 'test result: ok. 1 passed; 0 failed; 0 ignored;'\n\
             exit {code}",
            seen = root.join(".tools/seen").display()
        ),
    );
    let artifact = serde_json::json!({
        "reason": "compiler-artifact",
        "profile": {"test": true},
        "executable": executable,
        "target": {"kind": ["bin"], "name": "x"},
    });
    fake_bin(
        &bin_dir,
        "cargo",
        &format!(
            "echo \"$* DIR=${{CARGO_TARGET_DIR:-unset}}\" >> '{log}'\n\
             case \"$1 $2\" in\n\
             'llvm-cov clean') exit 0 ;;\n\
             'llvm-cov show-env') echo \"export FROM_SHOW_ENV='a b'\"; echo 'export CARGO_LLVM_COV_SHOW_ENV=1'; exit 0 ;;\n\
             'llvm-cov report') while IFS= read -r line || [ -n \"$line\" ]; do printf '%s\\n' \"$line\"; done < '{report}' > \"$5\"; exit 0 ;;\n\
             esac\n\
             if [ \"$1\" = metadata ]; then while IFS= read -r line || [ -n \"$line\" ]; do printf '%s\\n' \"$line\"; done < '{metadata}'; exit 0; fi\n\
             for arg in \"$@\"; do case \"$arg\" in target.*runner=*) words=${{arg#*runner=?}}; words=${{words%?}} ;; esac; done\n\
             IFS=,; set -- $words; unset IFS\n\
             runner=${{1#?}}; dir=${{3#?}}\n\
             \"${{runner%?}}\" __test-record \"${{dir%?}}\" '{executable}' || exit 1\n\
             echo '{artifact}'",
            log = root.join(".tools/cargo.log").display(),
            metadata = root.join(".tools/metadata.json").display(),
            report = root.join(".tools/report.lcov").display(),
            executable = executable.display(),
        ),
    );
}

#[test]
fn with_parallel_the_tests_run_from_the_harness_and_the_judgement_is_the_same() {
    let (_scratch, root) = rust_clone("coverage-run-parallel", &[("src/lib.rs", &source(10))]);
    report(&root, &[("src/lib.rs", &ran(10, 10))]);
    parallel_toolchain(&root, 0);
    let (code, out) = coverage(&root, &["--parallel"], true);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("✓ rust: 変えた行 10/10（100.0%）"), "{out}");
    // The test executable has what the measuring build added, not what only that build is to see, and the number of threads.
    let seen = fs::read_to_string(root.join(".tools/seen")).unwrap();
    assert_eq!(seen.trim(), "a b|unset|unset|--test-threads=8");
    // The steps of the tool, in the directory of the one-command form, and the raw files are removed at the end.
    let all = crate::calls(&root);
    let steps: Vec<&str> = all
        .iter()
        .filter(|call| !call.starts_with("metadata "))
        .map(|call| call.split(" --config ").next().unwrap().split(" DIR=").next().unwrap())
        .collect();
    assert_eq!(steps.len(), 5, "{all:?}");
    assert_eq!(steps[0], "llvm-cov show-env --sh", "{all:?}");
    assert_eq!(steps[1], "llvm-cov clean --workspace", "{all:?}");
    assert!(steps[2].starts_with("test --workspace --no-fail-fast "), "{all:?}");
    assert!(steps[3].starts_with("llvm-cov report --lcov --output-path "), "{all:?}");
    assert_eq!(steps[4], "llvm-cov clean --profraw-only", "{all:?}");
    let target = root.canonicalize().unwrap().join("target/llvm-cov-target");
    assert!(
        all.iter()
            .any(|call| call.starts_with("test ") && call.ends_with(&format!("DIR={}", target.display()))),
        "{all:?}"
    );
    // Pair: the same lines, of which 7 ran, stop the commit.
    report(&root, &[("src/lib.rs", &ran(10, 7))]);
    let (code, out) = coverage(&root, &["--parallel"], true);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("変えた行 7/10（70.0%）"), "{out}");
}

#[test]
fn with_parallel_a_failing_test_is_named_and_nothing_is_judged() {
    let (_scratch, root) = rust_clone("coverage-run-parallel-fails", &[("src/lib.rs", &source(10))]);
    report(&root, &[("src/lib.rs", &ran(10, 10))]);
    parallel_toolchain(&root, 101);
    let (code, out) = coverage(&root, &["--parallel"], true);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("bin x（終了コード 101）"), "{out}");
    assert!(
        out.contains("測定中のビルドかテストが失敗した（終了コード 1）ので、判定していない"),
        "{out}"
    );
    let all = crate::calls(&root);
    assert!(!all.iter().any(|call| call.starts_with("llvm-cov report ")), "{all:?}");
    assert_eq!(
        all.iter()
            .filter(|call| call.starts_with("llvm-cov clean --profraw-only"))
            .count(),
        1,
        "{all:?}"
    );
}

#[test]
fn with_parallel_a_signal_during_a_step_of_the_tool_ends_it_and_nothing_is_judged() {
    let (_scratch, root) = rust_clone("coverage-run-parallel-signal", &[("src/lib.rs", &source(10))]);
    report(&root, &[("src/lib.rs", &ran(10, 10))]);
    parallel_toolchain(&root, 0);
    // The `report` step starts a sleeper of its own and waits for it.
    let held = root.canonicalize().unwrap().join(".tools/held");
    fs::create_dir_all(&held).unwrap();
    copy_exec(Path::new("/bin/sleep"), &held.join("sleep"));
    let cargo = root.join(".tools/bin/cargo");
    let script = fs::read_to_string(&cargo).unwrap();
    let step = "'llvm-cov report') ";
    assert!(script.contains(step), "{script}");
    let waiting = format!(
        "{step}'{}' 600 & echo > '{}'; wait; ",
        held.join("sleep").display(),
        held.join("started").display()
    );
    write_exec(&cargo, &script.replace(step, &waiting));
    let child = coverage_command(&root, &["--parallel"], true)
        .stdout(Stdio::piped())
        .spawn()
        .expect("coverage");
    assert!(
        wait_for(|| held.join("started").is_file()),
        "the report step did not start"
    );
    let sent = Command::new("kill")
        .args(["-s", "TERM", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(sent.success());
    let done = child.wait_with_output().unwrap();
    let out = text(&done.stdout);
    assert_ne!(done.status.code(), Some(0), "{out}");
    assert!(out.contains("シグナル 15 を受けて打ち切った"), "{out}");
    assert!(!out.contains("変えた行"), "{out}");
    assert!(wait_for(|| !runs_under(&held)), "the sleeper stayed");
}

#[test]
fn with_parallel_a_step_of_the_tool_that_fails_is_told_and_nothing_is_judged() {
    // What is broken in the fake `cargo`, and what is said of it.
    let rows = [
        (
            "metadata ]; then ",
            "exit 1; ",
            "cargo の target ディレクトリが分からない",
        ),
        (
            "'llvm-cov show-env') ",
            "exit 0; ",
            "cargo llvm-cov show-env の出力を読めない",
        ),
        (
            "'llvm-cov clean') ",
            "echo 'clean broke' >&2; exit 1; ",
            "cargo llvm-cov clean が失敗した: clean broke",
        ),
        (
            "'llvm-cov report') ",
            "echo 'report broke' >&2; exit 1; ",
            "cargo llvm-cov report が失敗した: report broke",
        ),
    ];
    for (at, (step, broken, said)) in rows.into_iter().enumerate() {
        let (_scratch, root) = rust_clone(
            &format!("coverage-run-parallel-step-{at}"),
            &[("src/lib.rs", &source(10))],
        );
        report(&root, &[("src/lib.rs", &ran(10, 10))]);
        parallel_toolchain(&root, 0);
        let cargo = root.join(".tools/bin/cargo");
        let script = fs::read_to_string(&cargo).unwrap();
        assert!(script.contains(step), "{script}");
        write_exec(&cargo, &script.replace(step, &format!("{step}{broken}")));
        let (code, out) = coverage(&root, &["--parallel"], true);
        assert_eq!(code, 1, "{out}");
        assert!(out.contains(said), "{out}");
        assert!(!out.contains("変えた行"), "{out}");
    }
}
