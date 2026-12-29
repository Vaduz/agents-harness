//! Starting `cargo clippy` with the limits, and reading the two lints that measure a function.
//!
//! `clippy::too_many_lines` and `clippy::too_many_arguments` report a function over the threshold, with the measured
//! value in the message (`this function has too many lines (84/60)`). The thresholds are given in a settings file for clippy that a
//! temporary directory holds (`CLIPPY_CONF_DIR`), made from the one the package has, so the package's other settings are
//! kept. A lint that the source silences with `#[allow]` is not reported, as clippy works.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde_json::Value;

use crate::languages::size::Limits;
use crate::languages::toolchain::{output_of, toolchain};
use crate::size::finding::{Finding, Kind};
use crate::size::measure::Context;
use crate::tempdir::TempDir;
use crate::{msg, private_dir, process, sha256};

/// The upper limit of one `cargo clippy` run.
const CLIPPY_TIMEOUT: Duration = Duration::from_mins(30);
/// How many lines of the errors are shown when the run fails.
const FAILURE_TAIL: usize = 40;

/// Why the functions could not be measured.
pub(super) enum Trouble {
    /// A tool is missing. The line says so, with the command that installs it. This is not a failure.
    Missing(String),
    /// The run failed. The lines say why.
    Failed(Vec<String>),
}

/// The keys of the clippy settings file that this run sets.
const LINES_KEY: &str = "too-many-lines-threshold";
const ARGUMENTS_KEY: &str = "too-many-arguments-threshold";

/// The text of the clippy settings file for one run: the package's own lines, except the two thresholds, then the two thresholds.
fn conf_text(existing: &str, limits: &Limits) -> String {
    let mut lines: Vec<String> = existing
        .lines()
        .filter(|line| {
            let key = line.split('=').next().unwrap_or("").trim();
            key != LINES_KEY && key != ARGUMENTS_KEY
        })
        .map(str::to_string)
        .collect();
    if let Some(limit) = limits.function_lines {
        lines.push(format!("{LINES_KEY} = {limit}"));
    }
    if let Some(limit) = limits.arguments {
        lines.push(format!("{ARGUMENTS_KEY} = {limit}"));
    }
    lines.join("\n") + "\n"
}

/// The directory that holds the clippy settings file for `text`. Its name follows the text, so that the same limits give the same
/// path (cargo keeps its result for the same environment) and different limits do not share a file.
fn conf_dir(text: &str) -> std::io::Result<(PathBuf, Option<TempDir>)> {
    conf_dir_in(&private_dir::user_temp(), text)
}

/// `conf_dir` under `root`. When `root` or the directory in it is not this user's alone, the run gets a directory of its own instead (returned so that it lives
/// until clippy has ended): the check goes on, and only cargo's kept result is lost.
fn conf_dir_in(root: &Path, text: &str) -> std::io::Result<(PathBuf, Option<TempDir>)> {
    let named = root.join(format!("size-{}", &sha256::hex(text.as_bytes())[..16]));
    let (dir, own) = if private_dir::ensure_nested(&named).is_ok() {
        (named, None)
    } else {
        let own = TempDir::new("agents-harness-size-")?;
        (own.path.clone(), Some(own))
    };
    let file = dir.join("clippy.toml");
    if private_dir::read_own_file(&file, private_dir::own_uid()).as_deref() != Some(text) {
        private_dir::replace_file(&file, text.as_bytes())?;
    }
    Ok((dir, own))
}

/// The function name in the first line of a span that starts a function (`pub fn name(` gives `name`).
fn function_name(span: &Value) -> String {
    let lines = span.get("text").and_then(Value::as_array).cloned().unwrap_or_default();
    for line in lines {
        let text = line.get("text").and_then(Value::as_str).unwrap_or("");
        let mut words = text
            .split(|ch: char| !(ch.is_alphanumeric() || ch == '_' || ch == '#'))
            .filter(|word| !word.is_empty());
        while let Some(word) = words.next() {
            if word == "fn" {
                return words.next().unwrap_or("").to_string();
            }
        }
    }
    String::new()
}

/// The value in the message of a lint: `this function has too many lines (84/60)` gives 84.
fn measured_value(message: &str) -> Option<usize> {
    let inside = message.rsplit_once('(')?.1;
    inside.split_once('/')?.0.trim().parse().ok()
}

/// The findings in the JSON lines `cargo clippy --message-format=json` printed. `prefix` is the directory the run was
/// started in, relative to the repository root, and is put in front of the paths clippy reports (relative to the
/// workspace). Anything that is not the two lints is ignored.
pub(super) fn parse_messages(stdout: &str, prefix: &str) -> Vec<Finding> {
    let mut found = Vec::new();
    for line in stdout.lines() {
        let Ok(row) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let Some(message) = row.get("message") else {
            continue;
        };
        let kind = match message.pointer("/code/code").and_then(Value::as_str) {
            Some("clippy::too_many_lines") => Kind::FunctionLines,
            Some("clippy::too_many_arguments") => Kind::Arguments,
            _ => continue,
        };
        let spans = message.get("spans").and_then(Value::as_array);
        let Some(span) = spans.and_then(|spans| {
            spans
                .iter()
                .find(|span| span.get("is_primary").and_then(Value::as_bool) == Some(true))
        }) else {
            continue;
        };
        let (Some(file), Some(at), Some(value)) = (
            span.get("file_name").and_then(Value::as_str),
            span.get("line_start").and_then(Value::as_u64),
            message.get("message").and_then(Value::as_str).and_then(measured_value),
        ) else {
            continue;
        };
        let path = if prefix.is_empty() {
            file.to_string()
        } else {
            format!("{prefix}/{file}")
        };
        let finding = Finding {
            path,
            kind,
            name: function_name(span),
            line: usize::try_from(at).unwrap_or(0),
            value,
        };
        if !found.contains(&finding) {
            found.push(finding);
        }
    }
    found
}

/// The last lines of the errors in the JSON lines, as the compiler wrote them.
fn error_tail(stdout: &str, stderr: &str) -> Vec<String> {
    let mut lines: Vec<String> = stdout
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter_map(|row| {
            let message = row.get("message")?;
            (message.get("level")?.as_str()? == "error")
                .then(|| message.get("rendered")?.as_str().map(str::to_string))?
        })
        .flat_map(|text| text.lines().map(str::to_string).collect::<Vec<_>>())
        .collect();
    if lines.is_empty() {
        lines = stderr.lines().map(str::to_string).collect();
    }
    let skip = lines.len().saturating_sub(FAILURE_TAIL);
    lines.split_off(skip)
}

fn failed(why: String, detail: Vec<String>) -> Trouble {
    let mut lines = vec![format!("✗ rust: {why}")];
    lines.extend(detail);
    Trouble::Failed(lines)
}

/// Runs clippy in `root/dir` and returns the findings of the files in `counted`.
fn run_in(context: &Context, dir: &str, counted: &BTreeSet<&str>) -> Result<Vec<Finding>, Trouble> {
    run_with(context, dir, counted, toolchain("cargo"), CLIPPY_TIMEOUT)
}

/// `run_in` with the command that stands for `cargo` and the upper limit given, so that a test can put a fake `cargo` in.
fn run_with(
    context: &Context,
    dir: &str,
    counted: &BTreeSet<&str>,
    mut command: Command,
    timeout: Duration,
) -> Result<Vec<Finding>, Trouble> {
    let work = if dir.is_empty() {
        context.root.to_path_buf()
    } else {
        context.root.join(dir)
    };
    let existing = ["clippy.toml", ".clippy.toml"]
        .iter()
        .find_map(|name| std::fs::read_to_string(work.join(name)).ok())
        .unwrap_or_default();
    let (conf, _own_conf) = conf_dir(&conf_text(&existing, &context.limits)).map_err(|err| {
        failed(
            msg!(
                "size.rust.conf_failed",
                "clippy の設定ファイルを書けない: {err}",
                err = err
            ),
            Vec::new(),
        )
    })?;
    command
        .args(["clippy", "--workspace", "--message-format=json"])
        .args(&context.args)
        .args(["--", "-W", "clippy::too_many_lines", "-W", "clippy::too_many_arguments"])
        .env("CLIPPY_CONF_DIR", &conf)
        .current_dir(&work)
        .stdin(std::process::Stdio::null());
    process::git::remove_git_variables(&mut command);
    match process::timed::run_prepared_group(&mut command, timeout) {
        Err(process::Failure::Timeout) => Err(failed(
            msg!(
                "size.rust.clippy_timeout",
                "clippy が {seconds} 秒で終わらなかった",
                seconds = timeout.as_secs()
            ),
            Vec::new(),
        )),
        Err(process::Failure::Spawn(err)) => Err(failed(
            msg!("size.rust.clippy_spawn", "clippy を起動できない: {err}", err = err),
            Vec::new(),
        )),
        Ok(raw) if raw.code != Some(0) => {
            let tail = error_tail(
                &String::from_utf8_lossy(&raw.stdout),
                &String::from_utf8_lossy(&raw.stderr),
            );
            Err(failed(
                msg!(
                    "size.rust.clippy_failed",
                    "clippy が失敗した（終了コード {code}）ので、関数の行数と引数は判定していない",
                    code = raw.code.map_or("signal".to_string(), |code| code.to_string())
                ),
                tail,
            ))
        }
        Ok(raw) => Ok(parse_messages(&String::from_utf8_lossy(&raw.stdout), dir)
            .into_iter()
            .filter(|found| counted.contains(found.path.as_str()))
            .collect()),
    }
}

/// Whether `cargo clippy` starts here.
fn available(root: &Path) -> bool {
    let mut command = toolchain("cargo");
    command.args(["clippy", "--version"]);
    output_of(root, command).is_some()
}

/// The length and the arguments of the functions of the counted files, from clippy run in each of `dirs`.
pub(super) fn measure(context: &Context, dirs: &[String], counted: &BTreeSet<&str>) -> Result<Vec<Finding>, Trouble> {
    if dirs.is_empty() {
        return Ok(Vec::new());
    }
    if !available(context.root) {
        return Err(Trouble::Missing(format!(
            "— {}",
            msg!(
                "size.rust.clippy_missing",
                "rust: cargo clippy が無いので、関数の行数と引数を測っていない。インストールする: rustup component add clippy"
            )
        )));
    }
    let mut all = Vec::new();
    for dir in dirs {
        all.extend(run_in(context, dir, counted)?);
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lint(code: &str, message: &str, file: &str, line: u64, source: &str) -> String {
        serde_json::json!({
            "reason": "compiler-message",
            "message": {
                "code": {"code": code},
                "level": "warning",
                "message": message,
                "spans": [{"is_primary": true, "file_name": file, "line_start": line, "text": [{"text": source}]}],
            }
        })
        .to_string()
    }

    /// Passing example: the two lints give a finding each, with the name, the line and the measured value, and the
    /// directory the run started in is put in front of the path. Failing example: another lint, a line that is not JSON and a
    /// message with no value give nothing.
    #[test]
    fn reads_the_two_lints_and_nothing_else() {
        let stdout = [
            lint(
                "clippy::too_many_lines",
                "this function has too many lines (84/60)",
                "src/a.rs",
                433,
                "pub fn check_pretooluse(w: &Wiring) -> Vec<Row> {",
            ),
            lint(
                "clippy::too_many_arguments",
                "this function has too many arguments (6/5)",
                "src/b.rs",
                79,
                "    fn r#match(a: u8) {",
            ),
            lint(
                "clippy::needless_return",
                "unneeded `return`",
                "src/a.rs",
                3,
                "return 1;",
            ),
            lint("clippy::too_many_lines", "no value here", "src/a.rs", 9, "fn x() {"),
            "Compiling something".to_string(),
            "{\"reason\":\"compiler-artifact\"}".to_string(),
        ]
        .join("\n");
        let found = parse_messages(&stdout, "rust");
        assert_eq!(
            found,
            [
                Finding {
                    path: "rust/src/a.rs".to_string(),
                    kind: Kind::FunctionLines,
                    name: "check_pretooluse".to_string(),
                    line: 433,
                    value: 84
                },
                Finding {
                    path: "rust/src/b.rs".to_string(),
                    kind: Kind::Arguments,
                    name: "r#match".to_string(),
                    line: 79,
                    value: 6
                },
            ]
        );
        assert_eq!(parse_messages(&stdout, "")[0].path, "src/a.rs");
    }

    /// Passing example: the same function reported twice (a library and a binary that share a file) is one finding.
    #[test]
    fn a_function_reported_twice_is_one_finding() {
        let one = lint(
            "clippy::too_many_lines",
            "this function has too many lines (84/60)",
            "src/a.rs",
            4,
            "fn f() {",
        );
        assert_eq!(parse_messages(&format!("{one}\n{one}"), "").len(), 1);
    }

    /// Passing example: the thresholds are written after the package's own lines. Failing example: a threshold the package
    /// already wrote is dropped (a key twice would be an error), and an item that is not judged writes no threshold.
    #[test]
    fn writes_the_thresholds_after_the_packages_own_lines() {
        let limits = Limits {
            file_lines: Some(300),
            function_lines: Some(60),
            arguments: None,
        };
        let existing = "msrv = \"1.80\"\ntoo-many-lines-threshold = 200\ntoo-many-arguments-threshold=9\n";
        assert_eq!(
            conf_text(existing, &limits),
            "msrv = \"1.80\"\ntoo-many-lines-threshold = 60\n"
        );
        assert_eq!(
            conf_text(
                "",
                &Limits {
                    arguments: Some(5),
                    ..limits
                }
            ),
            "too-many-lines-threshold = 60\ntoo-many-arguments-threshold = 5\n"
        );
    }

    /// The same text gives the same directory, a different text another one, and the directory holds the text.
    #[test]
    fn the_directory_follows_the_text() {
        let a = conf_dir("too-many-lines-threshold = 61\n").unwrap().0;
        assert_eq!(a, conf_dir("too-many-lines-threshold = 61\n").unwrap().0);
        assert_ne!(a, conf_dir("too-many-lines-threshold = 62\n").unwrap().0);
        assert_eq!(
            std::fs::read_to_string(a.join("clippy.toml")).unwrap(),
            "too-many-lines-threshold = 61\n"
        );
    }

    /// The errors are shown as the compiler wrote them, and the standard error when there is no error message.
    #[test]
    fn shows_the_errors_or_else_the_standard_error() {
        let error =
            serde_json::json!({"message": {"level": "error", "rendered": "error: boom\n  --> a.rs\n"}}).to_string();
        assert_eq!(error_tail(&error, "ignored"), ["error: boom", "  --> a.rs"]);
        assert_eq!(error_tail("", "no manifest\n"), ["no manifest"]);
    }

    /// A `Context` for a run in `root`, with the limits that the fake `cargo` runs below are given.
    fn context<'a>(root: &'a Path, tracked: &'a [String], limits: Limits, args: Vec<String>) -> Context<'a> {
        Context {
            root,
            tracked,
            extensions: &[".rs"],
            limits,
            args,
        }
    }

    const LIMITS: Limits = Limits {
        file_lines: Some(300),
        function_lines: Some(60),
        arguments: Some(5),
    };

    /// A fake `cargo` that is a script with `body`, in a fresh directory. Returns the directory and the command that starts it.
    fn fake_cargo(name: &str, body: &str) -> (crate::tempdir::TempDir, Command) {
        let dir = crate::tempdir::TempDir::new(name).expect("temporary directory");
        let exe = dir.path.join("cargo");
        process::test_exec::write_exec(&exe, &format!("#!/bin/sh\n{body}\n"));
        let mut command = Command::new(exe);
        process::test_exec::term_default(&mut command);
        (dir, command)
    }

    fn counted<'a>(paths: &[&'a str]) -> BTreeSet<&'a str> {
        paths.iter().copied().collect()
    }

    fn failed_lines(result: Result<Vec<Finding>, Trouble>) -> Vec<String> {
        match result {
            Err(Trouble::Failed(lines)) => lines,
            Err(Trouble::Missing(line)) => panic!("Missing: {line}"),
            Ok(found) => panic!("passed although it could not measure: {found:?}"),
        }
    }

    /// Passing example: a clippy that ends with 0 gives the findings of the counted files only, is started in `root/dir` with the
    /// arguments of the run and the settings directory, and a run with no lint gives nothing. Failing example: a finding of a file that is
    /// not counted is dropped.
    #[test]
    fn a_clippy_that_ends_with_0_gives_the_findings_of_the_counted_files() {
        let root = crate::tempdir::TempDir::new("size-clippy-ok").expect("temporary directory");
        std::fs::create_dir(root.path.join("rust")).unwrap();
        let record = root.path.join("record");
        let a = lint(
            "clippy::too_many_lines",
            "this function has too many lines (84/60)",
            "src/a.rs",
            4,
            "fn f() {",
        );
        let b = lint(
            "clippy::too_many_arguments",
            "this function has too many arguments (6/5)",
            "src/b.rs",
            9,
            "fn g() {",
        );
        let body = format!(
            "echo \"$*\" > '{record}'\npwd >> '{record}'\ncat \"$CLIPPY_CONF_DIR/clippy.toml\" >> '{record}'\ncat <<'EOF'\n{a}\n{b}\nEOF",
            record = record.display()
        );
        let (_cargo_dir, command) = fake_cargo("size-clippy-ok-bin", &body);
        let tracked = Vec::new();
        let context = context(&root.path, &tracked, LIMITS, vec!["--all-targets".to_string()]);
        let found = run_with(
            &context,
            "rust",
            &counted(&["rust/src/a.rs"]),
            command,
            Duration::from_secs(30),
        )
        .ok()
        .expect("measured");
        assert_eq!(
            found,
            [Finding {
                path: "rust/src/a.rs".to_string(),
                kind: Kind::FunctionLines,
                name: "f".to_string(),
                line: 4,
                value: 84
            }]
        );
        let record = std::fs::read_to_string(&record).unwrap();
        let mut lines = record.lines();
        assert_eq!(
            lines.next(),
            Some(
                "clippy --workspace --message-format=json --all-targets -- -W clippy::too_many_lines -W clippy::too_many_arguments"
            )
        );
        assert!(
            std::fs::canonicalize(lines.next().unwrap()).unwrap()
                == std::fs::canonicalize(root.path.join("rust")).unwrap(),
            "{record}"
        );
        assert_eq!(
            lines.collect::<Vec<_>>(),
            ["too-many-lines-threshold = 60", "too-many-arguments-threshold = 5"]
        );
        // With no directory, it runs in the root, and a run with no lint gives nothing.
        let (_cargo_dir, command) = fake_cargo("size-clippy-quiet-bin", "echo '{\"reason\":\"compiler-artifact\"}'");
        let context = Context {
            args: Vec::new(),
            ..context
        };
        let none = run_with(&context, "", &counted(&["src/a.rs"]), command, Duration::from_secs(30));
        assert!(none.ok().expect("measured").is_empty());
    }

    /// Failing example: a clippy that ends with other than 0 is not "no findings". It is a failure that says the exit code and
    /// shows the compiler's errors, and a clippy that a signal ends has no exit code. Passing example: the same fake that ends with 0
    /// gives a result (the test above).
    #[test]
    fn a_clippy_that_ends_with_other_than_0_is_a_failure_and_not_a_pass() {
        let root = crate::tempdir::TempDir::new("size-clippy-exit").expect("temporary directory");
        let tracked = Vec::new();
        let context = context(&root.path, &tracked, LIMITS, Vec::new());
        let error = serde_json::json!({"message": {"level": "error", "rendered": "error: boom\n  --> a.rs\n"}});
        let (_cargo_dir, command) = fake_cargo("size-clippy-exit-bin", &format!("printf '%s\\n' '{error}'\nexit 101"));
        let lines = failed_lines(run_with(
            &context,
            "",
            &counted(&["a.rs"]),
            command,
            Duration::from_secs(30),
        ));
        assert!(lines[0].starts_with("✗ rust:") && lines[0].contains("101"), "{lines:?}");
        assert_eq!(lines[1..], ["error: boom", "  --> a.rs"]);
        // No error message in the output: the standard error is shown.
        let (_cargo_dir, command) = fake_cargo("size-clippy-stderr-bin", "echo 'no manifest' >&2\nexit 1");
        let lines = failed_lines(run_with(&context, "", &counted(&[]), command, Duration::from_secs(30)));
        assert!(lines[0].contains('1'), "{lines:?}");
        assert_eq!(lines[1..], ["no manifest"]);
        // A signal ends it: no exit code.
        let (_cargo_dir, command) = fake_cargo("size-clippy-signal-bin", "kill -9 $$");
        let lines = failed_lines(run_with(&context, "", &counted(&[]), command, Duration::from_secs(30)));
        assert!(lines[0].contains("signal"), "{lines:?}");
    }

    /// Failing example: a clippy that does not end in time is a failure that names the limit (the group it started is stopped; → `timed`),
    /// and a clippy that cannot be started is a failure that gives the reason. Neither is a pass.
    #[test]
    fn a_clippy_that_does_not_end_or_does_not_start_is_a_failure_and_not_a_pass() {
        let root = crate::tempdir::TempDir::new("size-clippy-cannot").expect("temporary directory");
        let tracked = Vec::new();
        let context = context(&root.path, &tracked, LIMITS, Vec::new());
        let (_cargo_dir, command) = fake_cargo("size-clippy-slow-bin", "sleep 30");
        let lines = failed_lines(run_with(
            &context,
            "",
            &counted(&[]),
            command,
            Duration::from_millis(300),
        ));
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].starts_with("✗ rust:"), "{lines:?}");
        let lines = failed_lines(run_with(
            &context,
            "",
            &counted(&[]),
            Command::new(root.path.join("no-such-cargo")),
            Duration::from_secs(30),
        ));
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].starts_with("✗ rust:"), "{lines:?}");
    }

    /// Failing example: when the settings file cannot be placed, clippy is not started and the run is a failure. (The directory's name follows the text, so a
    /// directory where the file goes stops it.)
    #[test]
    fn settings_that_cannot_be_placed_are_a_failure() {
        let limits = Limits {
            function_lines: Some(7771),
            ..LIMITS
        };
        let root = crate::tempdir::TempDir::new("size-clippy-conf").expect("temporary directory");
        let named = private_dir::user_temp().join(format!(
            "size-{}",
            &sha256::hex(conf_text("", &limits).as_bytes())[..16]
        ));
        private_dir::ensure_nested(&named).expect("should be able to create this user's directory");
        let blocker = named.join("clippy.toml");
        let _ = std::fs::remove_file(&blocker);
        std::fs::create_dir_all(&blocker).unwrap();
        let tracked = Vec::new();
        let context = context(&root.path, &tracked, limits, Vec::new());
        let ran = root.path.join("ran");
        let (_cargo_dir, command) = fake_cargo("size-clippy-conf-bin", &format!("touch '{}'", ran.display()));
        let lines = failed_lines(run_with(&context, "", &counted(&[]), command, Duration::from_secs(30)));
        std::fs::remove_dir(&blocker).unwrap();
        assert!(lines[0].starts_with("✗ rust:"), "{lines:?}");
        assert!(!ran.exists(), "clippy was started");
    }

    /// The settings directory is used only when it and its parent are this user's alone. Otherwise the run gets a directory of its own, and nothing is written
    /// through what is there.
    #[test]
    fn a_settings_directory_that_is_not_this_users_alone_is_not_written() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let scratch = crate::tempdir::TempDir::new("size-clippy-trust-").expect("temporary directory");
        let base = &scratch.path;
        let name = format!("size-{}", &sha256::hex(b"text")[..16]);
        // Passing: the directory is made 0700 under the root and used again.
        let good = base.join("good");
        for _ in 0..2 {
            let (dir, own) = conf_dir_in(&good, "text").expect("should be able to place it");
            assert_eq!((dir.clone(), own.is_none()), (good.join(&name), true));
            assert_eq!(std::fs::read_to_string(dir.join("clippy.toml")).unwrap(), "text");
        }
        // Failing: the root is a link to a directory of ours, the root is open, the directory is a link.
        let victim = base.join("victim");
        std::fs::create_dir_all(victim.join(&name)).unwrap();
        std::fs::write(victim.join(&name).join("clippy.toml"), "mine").unwrap();
        let linked_root = base.join("linked-root");
        symlink(&victim, &linked_root).unwrap();
        let open_root = base.join("open-root");
        std::fs::create_dir(&open_root).unwrap();
        std::fs::set_permissions(&open_root, std::fs::Permissions::from_mode(0o777)).unwrap();
        let linked_leaf = base.join("linked-leaf");
        private_dir::ensure_private(&linked_leaf).unwrap();
        symlink(victim.join(&name), linked_leaf.join(&name)).unwrap();
        for root in [linked_root, open_root, linked_leaf] {
            let (dir, own) = conf_dir_in(&root, "text").expect("should be able to place it");
            assert!(own.is_some() && !dir.starts_with(&root), "{}", root.display());
            assert_eq!(std::fs::read_to_string(dir.join("clippy.toml")).unwrap(), "text");
        }
        assert_eq!(
            std::fs::read_to_string(victim.join(&name).join("clippy.toml")).unwrap(),
            "mine"
        );
    }
}
