//! Decision table for the bundled TypeScript syntax check (`ts-syntax`).
//!
//! The syntax decision is made with the real bun (these cases fail on a machine without
//! bun; the harness repository declares bun). That a machine without bun does not fail is checked with a PATH where
//! neither bun nor mise is visible.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use common::{Scratch, bin, text, write};
use serde_json::Value;

/// A form in which a glob inside a block comment (two asterisks and `/`) closes the comment.
fn broken_ts() -> String {
    format!(
        "/** 例: `{}/page.tsx` を見る。 */\nexport const value = 1;\n",
        "*".repeat(2)
    )
}
const GOOD_TS: &str = "/** 例: `<置き場>/page.tsx` を見る。 */\nexport const value = 1;\n";
const GOOD_TSX: &str = "export const view = () => <div className=\"x\">y</div>;\n";

fn fixture(scratch: &Scratch, files: &[(&str, &str)]) -> PathBuf {
    let repo = scratch.path.join("repo");
    fs::create_dir_all(repo.join(".agents/harness")).unwrap();
    write(&repo, ".config/agent-harness.toml", "");
    for (name, body) in files {
        write(&repo, name, body);
    }
    repo
}

/// If `bare`, a PATH where neither bun nor mise is visible (the form of a machine without the tools). Otherwise, the
/// current environment as it is.
fn run_tool(repo: &Path, args: &[&str], bare: bool) -> Output {
    let mut command = Command::new(bin());
    command
        .arg("ts-syntax")
        .args(args)
        .current_dir(repo)
        .env(common::LANG_ENV, common::LANG_JA)
        .stdin(Stdio::null());
    if bare {
        command
            .env_clear()
            .envs(crate::common::profile_env())
            .env(common::LANG_ENV, common::LANG_JA)
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", repo);
    }
    command.output().unwrap()
}

/// (description, files to place, path to check, whether it is expected to fail)
type Case<'a> = (&'a str, &'a [(&'a str, &'a str)], &'a str, bool);

#[test]
fn syntax_is_judged_by_bun() {
    // (description, files to place, path to check, whether it is expected to fail)
    let broken = broken_ts();
    let cases: &[Case] = &[
        (
            "fails on a glob inside a block comment",
            &[("a.ts", broken.as_str())],
            "a.ts",
            true,
        ),
        ("passes in the angle bracket form", &[("a.ts", GOOD_TS)], "a.ts", false),
        ("JSX passes with the tsx loader", &[("a.tsx", GOOD_TSX)], "a.tsx", false),
    ];
    for (label, files, target, should_fail) in cases {
        let scratch = Scratch::new("ts-syntax");
        let repo = fixture(&scratch, files);
        let done = run_tool(&repo, &[target, "--json"], false);
        let report: Value = serde_json::from_slice(&done.stdout).unwrap_or_else(|err| {
            panic!(
                "cannot read the JSON ({label}: {err}): {}{}",
                text(&done.stdout),
                text(&done.stderr)
            )
        });
        assert_eq!(
            report["skipped"], "",
            "skipped although bun is required ({label}): {report}"
        );
        assert_eq!(
            !report["broken"].as_array().unwrap().is_empty(),
            *should_fail,
            "{label}: {report}"
        );
        // The exit code is also checked (this side stops commits, so a report alone is not enough).
        let plain = run_tool(&repo, &[target], false);
        assert_eq!(
            plain.status.code() == Some(1),
            *should_fail,
            "exit does not match ({label}): {}",
            text(&plain.stdout)
        );
        if *should_fail {
            let out = text(&plain.stdout);
            assert!(
                out.starts_with("TypeScript の 1 ファイルのうち、構文として読めないのは 1 ファイル（bun: ")
                    && out.contains("  a.ts  ")
                    && out.contains("山括弧の形で書く"),
                "{out}"
            );
        }
    }
}

#[test]
fn missing_bun_does_not_fail() {
    let scratch = Scratch::new("ts-syntax-bare");
    let broken = broken_ts();
    let repo = fixture(&scratch, &[("a.ts", broken.as_str()), ("README.md", "# a\n")]);
    let done = run_tool(&repo, &["a.ts"], true);
    assert_eq!(
        done.status.code(),
        Some(0),
        "failed although bun is missing: {}",
        text(&done.stdout)
    );
    assert_eq!(
        text(&done.stdout),
        "— bun が無いので、TS の構文をチェックしていない（対象 1 ファイル）。インストールする: mise install bun\n"
    );
    let done = run_tool(&repo, &["a.ts", "--json"], true);
    assert_eq!(
        text(&done.stdout),
        "{\"checked\": 0, \"broken\": [], \"skipped\": \"bun が無い\"}\n"
    );
    // Do not fail when there is no target either (with bun, it says "no targets").
    let done = run_tool(&repo, &["README.md"], false);
    assert_eq!(done.status.code(), Some(0));
    // A path that does not exist is not a pass, also without bun.
    let done = run_tool(&repo, &["no-such.ts"], true);
    assert_eq!(done.status.code(), Some(1), "{}", text(&done.stdout));
}

/// `harness ts-syntax` in `repo` with the fake `bun` of `bin_dir` at the head of a PATH that otherwise holds only the system's tools; the environment is emptied, and the
/// git settings of the user are not read.
fn ts_syntax_with_bun_in(repo: &Path, bin_dir: &Path) -> Command {
    let mut command = Command::new(bin());
    command
        .arg("ts-syntax")
        .current_dir(repo)
        .stdin(Stdio::null())
        .env_clear()
        .envs(crate::common::profile_env())
        .env(common::LANG_ENV, common::LANG_JA)
        .env("PATH", format!("{}:/usr/bin:/bin", bin_dir.display()))
        .env("HOME", repo)
        .env("GIT_CONFIG_GLOBAL", "/dev/null");
    command
}

/// Even if bun finishes without reading standard input, the side that passes a list of file names exceeding the pipe
/// capacity (64KB) does not end silently by SIGPIPE, and ends after printing the summary (Before
/// the fix, it ended with 141 and printed nothing).
#[test]
fn bun_that_exits_without_reading_a_long_list() {
    let scratch = Scratch::new("ts-syntax-sigpipe");
    let repo = scratch.path.join("repo");
    write(&repo, "package.json", "{\"name\":\"probe\"}\n");
    for index in 0..3000 {
        write(
            &repo,
            &format!("src/module-with-a-long-name-number-{index}.ts"),
            "export const value = 1;\n",
        );
    }
    common::git(&repo, &["init", "-q", "."]);
    common::git(&repo, &["add", "--", "package.json", "src"]);
    let bin_dir = scratch.path.join("bin");
    common::fake_bin(&bin_dir, "bun", "exit 0");
    let done = ts_syntax_with_bun_in(&repo, &bin_dir).output().unwrap();
    assert_eq!(
        done.status.code(),
        Some(0),
        "{}{}",
        text(&done.stdout),
        text(&done.stderr)
    );
    assert_eq!(
        text(&done.stdout),
        "TypeScript の 3000 ファイルのうち、構文として読めないのは 0 ファイル（bun: PATH）\n"
    );
}

/// Even if bun outputs more than the pipe capacity (64KB), ts-syntax waits for the end while reading the output, so it
/// does not stall and prints the summary (Before the fix, the side that waited without reading and
/// bun blocked each other, and it did not progress until PARSE_TIMEOUT of 120 seconds). So that it does not wait long
/// if it returns to the form before the fix, it is cut off at 30 seconds and fails.
#[test]
fn bun_that_prints_more_than_the_pipe_holds() {
    let scratch = Scratch::new("ts-syntax-output");
    let repo = scratch.path.join("repo");
    write(&repo, "package.json", "{\"name\":\"probe\"}\n");
    write(&repo, "src/a.ts", "export const value = 1;\n");
    common::git(&repo, &["init", "-q", "."]);
    common::git(&repo, &["add", "--", "package.json", "src"]);
    let bin_dir = scratch.path.join("bin");
    common::fake_bin(
        &bin_dir,
        "bun",
        "head -c 200000 /dev/zero | tr '\\000' x\necho\necho '{\"broken\": []}'",
    );
    let mut child = ts_syntax_with_bun_in(&repo, &bin_dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = std::time::Instant::now() + common::EVENT_LIMIT;
    while child.try_wait().unwrap().is_none() {
        if std::time::Instant::now() > deadline {
            let _ = child.kill();
            panic!("ts-syntax does not finish (it is waiting without reading the output of bun)");
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let done = child.wait_with_output().unwrap();
    assert_eq!(
        done.status.code(),
        Some(0),
        "{}{}",
        text(&done.stdout),
        text(&done.stderr)
    );
    assert_eq!(
        text(&done.stdout),
        "TypeScript の 1 ファイルのうち、構文として読めないのは 0 ファイル（bun: PATH）\n"
    );
}
