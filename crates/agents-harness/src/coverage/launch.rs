//! Starting the measuring tool of a language and reading the report it writes; when the run fails, what is shown of it.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use super::report::report_unreadable;
use super::{lcov, measure, parallel};
use crate::languages::coverage::Coverage;
use crate::{msg, process, tempdir};

/// The upper limit of one measuring run (seconds).
const MEASURE_TIMEOUT: u64 = 1800;
/// How many lines of the measuring run's output are shown when it fails.
const FAILURE_TAIL: usize = 120;

/// The value `measure_report` returns when a tool is missing (not a failure unless `--strict`).
pub(super) const MISSING: i32 = -1;

/// Runs the measuring tool and reads its report. Err(`MISSING`) when a tool is missing (after saying so), and Err(1)
/// when the run failed (after saying why). `in_parallel` runs the Rust test executables several at a time (`super::parallel`).
/// `tests_expected` (`--always`) says that this run was to stand for the tests, so a missing tool says that none ran.
pub(super) fn measure_report(
    root: &Path,
    spec: &Coverage,
    in_parallel: bool,
    tests_expected: bool,
) -> Result<BTreeMap<String, lcov::Lines>, i32> {
    let missing = measure::missing(root, spec);
    if !missing.is_empty() {
        let names = measure::missing_names(spec, &missing);
        let install = measure::install_hint(spec, &missing);
        println!("— {}", missing_line(spec.name, &names, &install, tests_expected));
        return Err(MISSING);
    }
    let Ok(work) = tempdir::TempDir::new("agents-harness-coverage-") else {
        return Err(report_unreadable(spec, "(temporary directory)"));
    };
    let output = work.path.join("lcov.info");
    // The tool reads every executable of the workspace under its build directory into the report, so the ones of an older build go
    // first: their line numbers belong to an older source (→ `super::stale`).
    let removed = measure::remove_stale_builds(root, spec);
    if removed > 0 {
        println!(
            "· {}",
            msg!(
                "coverage.stale_removed",
                "{language}: 古いビルドの実行ファイルを削除した（{files} 個。レポートに古い行が残らないようにする）",
                language = spec.name,
                files = removed
            )
        );
    }
    if in_parallel && spec.name == "rust" {
        let ran = parallel::measure(root, &output);
        measure::remove_raw_data(root, spec);
        return match ran {
            Ok(()) => read_report(root, spec, &output),
            Err(code) => {
                report_failed(spec, Some(code));
                Err(1)
            }
        };
    }
    let mut command = measure::command(root, spec, &output).expect("a language in the table");
    let ran = process::timed::run_prepared_group(&mut command, Duration::from_secs(MEASURE_TIMEOUT));
    // The raw files are of no use once the run has ended, whether it passed, failed or timed out: the report is already
    // written, and the next run removes the old ones itself, so they never mislead a verdict. Not when nothing started.
    if !matches!(ran, Err(process::Failure::Spawn(_))) {
        measure::remove_raw_data(root, spec);
    }
    match ran {
        Err(process::Failure::Timeout) => {
            println!(
                "✗ {}",
                msg!(
                    "coverage.measure_timeout",
                    "{language}: 測定が {seconds} 秒で終わらなかった",
                    language = spec.name,
                    seconds = MEASURE_TIMEOUT
                )
            );
            Err(1)
        }
        Err(process::Failure::Spawn(err)) => {
            println!(
                "✗ {}",
                msg!(
                    "coverage.measure_spawn",
                    "{language}: 測定を起動できない: {err}",
                    language = spec.name,
                    err = err
                )
            );
            Err(1)
        }
        Ok(raw) if raw.code != Some(0) => {
            report_failed(spec, raw.code);
            println!(
                "{}",
                failure_excerpt(
                    &String::from_utf8_lossy(&raw.stdout),
                    &String::from_utf8_lossy(&raw.stderr)
                )
            );
            Err(1)
        }
        Ok(_) => read_report(root, spec, &output),
    }
}

/// The line for missing tools.
pub(super) fn missing_line(language: &str, names: &str, install: &str, tests_expected: bool) -> String {
    if tests_expected {
        msg!(
            "coverage.tool_missing_no_tests",
            "{language}: {names} が無いので、カバレッジを測っておらず、テストも実行していない。インストールする: {install}",
            language = language,
            names = names,
            install = install
        )
    } else {
        msg!(
            "coverage.tool_missing",
            "{language}: {names} が無いので、カバレッジを測っていない。インストールする: {install}",
            language = language,
            names = names,
            install = install
        )
    }
}

/// Says that the measuring run failed, so nothing is judged.
fn report_failed(spec: &Coverage, code: Option<i32>) {
    println!(
        "✗ {}",
        msg!(
            "coverage.measure_failed",
            "{language}: 測定中のビルドかテストが失敗した（終了コード {code}）ので、判定していない",
            language = spec.name,
            code = code.map_or("signal".to_string(), |code| code.to_string())
        )
    );
}

fn read_report(root: &Path, spec: &Coverage, output: &Path) -> Result<BTreeMap<String, lcov::Lines>, i32> {
    match std::fs::read_to_string(output) {
        Ok(text) => Ok(lcov::parse(&text, root)),
        Err(_) => Err(report_unreadable(spec, &output.to_string_lossy())),
    }
}

/// What to show of a failed measuring run: the failure reports of the test binaries (from `failures:` to the `test result:`
/// line), where the names and the output of the failed tests are; when there is none (a build error, for example), the end of
/// the standard error followed by the end of the standard output. At most `FAILURE_TAIL` lines, taken from the end.
fn failure_excerpt(stdout: &str, stderr: &str) -> String {
    let mut reports: Vec<&str> = Vec::new();
    let mut inside = false;
    for line in stdout.lines() {
        if line == "failures:" {
            inside = true;
        }
        if inside {
            reports.push(line);
        }
        if inside && line.starts_with("test result:") {
            inside = false;
        }
    }
    let lines: Vec<&str> = if reports.is_empty() {
        stderr.lines().chain(stdout.lines()).collect()
    } else {
        reports
    };
    lines[lines.len().saturating_sub(FAILURE_TAIL)..].join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_failure_reports_are_shown_without_the_passing_lines_around_them() {
        let stdout = "running 2 tests\ntest a ... ok\ntest b ... FAILED\n\nfailures:\n\n---- b stdout ----\nboom\n\nfailures:\n    b\n\ntest result: FAILED. 1 passed; 1 failed\n\nrunning 1 test\ntest c ... ok\n";
        let shown = failure_excerpt(stdout, "   Compiling x\nerror: test failed\n");
        assert!(
            shown.starts_with("failures:") && shown.contains("---- b stdout ----\nboom"),
            "{shown}"
        );
        assert!(shown.ends_with("test result: FAILED. 1 passed; 1 failed"), "{shown}");
        assert!(!shown.contains("test a ... ok") && !shown.contains("test c"), "{shown}");
        // Without a report (a build error), the end of stderr comes first and then the end of stdout.
        assert_eq!(failure_excerpt("out\n", "err1\nerr2\n"), "err1\nerr2\nout");
    }

    /// Only the run that was to stand for the tests says that no test ran.
    #[test]
    fn the_line_for_missing_tools_says_that_no_test_ran_only_with_always() {
        let with = missing_line("rust", "cargo-llvm-cov", "mise install x", true);
        let without = missing_line("rust", "cargo-llvm-cov", "mise install x", false);
        assert!(
            with.contains("テストも実行していない") && with.contains("mise install x"),
            "{with}"
        );
        assert!(
            !without.contains("テストも") && without.contains("mise install x"),
            "{without}"
        );
    }

    #[test]
    fn only_the_end_is_kept_when_the_report_is_long() {
        let mut stdout = String::from("failures:\n");
        for n in 0..300 {
            stdout.push_str("line ");
            stdout.push_str(&n.to_string());
            stdout.push('\n');
        }
        let shown = failure_excerpt(&stdout, "");
        assert_eq!(shown.lines().count(), FAILURE_TAIL);
        assert!(shown.ends_with("line 299"), "{shown}");
    }
}
