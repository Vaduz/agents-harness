//! Building the test executables with `cargo test` and learning what it would run: the list comes from cargo's messages (`--message-format`), and the working
//! directory and environment of each come from the runner that cargo starts in its place (`super::record`). The two must name the same executables.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Instant;

use serde_json::Value;

use super::Request;
use super::child::{self, Stop};
use super::record::{self, Record};
use crate::languages::toolchain::toolchain;
use crate::{msg, process};

/// One test executable: the name shown for it, and how it is started.
pub struct Test {
    pub name: String,
    pub record: Record,
}

/// Why there is no list to run.
pub enum Unbuilt {
    /// The text says what went wrong, with cargo's own output where it has some.
    Failed(String),
    Stopped(Stop),
}

/// The test executables that the messages name (executable → `<kind> <target name>`).
fn listed(messages: &str) -> BTreeMap<PathBuf, String> {
    messages
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|message| message["reason"] == "compiler-artifact" && message["profile"]["test"] == true)
        .filter_map(|message| {
            let executable = PathBuf::from(message["executable"].as_str()?);
            let target = &message["target"];
            let name = format!("{} {}", target["kind"][0].as_str()?, target["name"].as_str()?);
            Some((executable, name))
        })
        .collect()
}

/// The two lists as one, in the order of the names; or the executables that only one of them holds.
fn joined(mut listed: BTreeMap<PathBuf, String>, records: Vec<Record>) -> Result<Vec<Test>, String> {
    let mut tests = Vec::new();
    let mut unlisted = Vec::new();
    for record in records {
        match listed.remove(&record.executable) {
            Some(name) => tests.push(Test { name, record }),
            None => unlisted.push(record.executable.display().to_string()),
        }
    }
    let unrun: Vec<String> = listed.into_values().collect();
    if tests.is_empty() || !unrun.is_empty() || !unlisted.is_empty() {
        return Err(msg!(
            "testrun.lists_differ",
            "cargo のメッセージが挙げるテストの実行ファイルと、cargo test が起動する実行ファイルが一致しない（起動されない: {unrun}。一覧に無い: {unlisted}）。\
             doc test のある target と、設定 target.<triple>.runner を持つ cargo の設定は、この形では実行できない",
            unrun = unrun.join(", "),
            unlisted = unlisted.join(", ")
        ));
    }
    tests.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(tests)
}

/// The `--config` value that names this harness as the runner of every target.
fn runner_config(recorder: &Path, dir: &Path) -> String {
    let words = [
        recorder.to_string_lossy().into_owned(),
        "__test-record".to_string(),
        dir.to_string_lossy().into_owned(),
    ];
    format!(
        "target.'cfg(all())'.runner={}",
        serde_json::to_string(&words).unwrap_or_default()
    )
}

/// The value of each name in `restore` as this process has it: the build sets them, and the tests are not to see that.
fn restored(env: &mut Vec<(OsString, OsString)>, restore: &[&str]) {
    for name in restore {
        env.retain(|(key, _)| key.as_os_str() != *name);
        if let Some(value) = std::env::var_os(name) {
            env.push(((*name).into(), value));
        }
    }
}

/// Builds in `work`, a private directory, and returns the executables to run.
pub fn build(request: &Request, work: &Path, deadline: Instant) -> Result<Vec<Test>, Unbuilt> {
    let io = |err: std::io::Error| Unbuilt::Failed(err.to_string());
    let records = work.join("records");
    fs::create_dir(&records).map_err(io)?;
    let (messages, errors) = (work.join("messages"), work.join("errors"));
    let mut command = toolchain("cargo");
    command
        .args([
            "test",
            "--workspace",
            "--no-fail-fast",
            "--message-format=json-render-diagnostics",
            "--config",
        ])
        .arg(runner_config(&request.recorder, &records));
    command.envs(request.env.iter().map(|(key, value)| (key, value)));
    process::git::remove_git_variables(&mut command);
    command
        .current_dir(request.root)
        .stdin(Stdio::null())
        .stdout(fs::File::create(&messages).map_err(io)?)
        .stderr(fs::File::create(&errors).map_err(io)?)
        .process_group(0);
    let mut cargo = command.spawn().map_err(io)?;
    let status = child::wait(&mut cargo, deadline).map_err(Unbuilt::Stopped)?;
    let messages = String::from_utf8_lossy(&fs::read(&messages).map_err(io)?).into_owned();
    if !status.success() {
        // What is not a message is the output of the doc tests, which cargo itself runs when the runner is not asked.
        let printed: Vec<&str> = messages.lines().filter(|line| !line.starts_with('{')).collect();
        return Err(Unbuilt::Failed(msg!(
            "testrun.build_failed",
            "cargo test が失敗した（{status}）\n{output}",
            status = status,
            output = format!(
                "{}{}",
                String::from_utf8_lossy(&fs::read(&errors).map_err(io)?),
                printed.join("\n")
            )
        )));
    }
    let mut records = record::read_all(&records).map_err(io)?;
    for record in &mut records {
        restored(&mut record.env, request.restore);
    }
    joined(listed(&messages), records).map_err(Unbuilt::Failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(kind: &str, name: &str, test: bool, executable: &str) -> String {
        format!(
            r#"{{"reason":"compiler-artifact","target":{{"kind":["{kind}"],"name":"{name}"}},"profile":{{"test":{test}}},"executable":{executable}}}"#
        )
    }

    fn record(executable: &str) -> Record {
        Record {
            executable: executable.into(),
            args: Vec::new(),
            cwd: "/".into(),
            env: Vec::new(),
        }
    }

    #[test]
    fn only_test_executables_of_the_messages_are_listed() {
        let messages = [
            message("test", "it", true, "\"/t/it\""),
            message("bin", "x", false, "\"/t/x\""),
            message("lib", "x", true, "null"),
            "Running tests/it.rs".to_string(),
        ]
        .join("\n");
        assert_eq!(
            listed(&messages),
            BTreeMap::from([("/t/it".into(), "test it".to_string())])
        );
    }

    #[test]
    fn the_two_lists_have_to_name_the_same_executables() {
        let two = || {
            BTreeMap::from([
                ("/t/b".into(), "test b".to_string()),
                ("/t/a".into(), "bin a".to_string()),
            ])
        };
        // Passing example: in the order of the names.
        let tests = joined(two(), vec![record("/t/b"), record("/t/a")]).ok().unwrap();
        assert_eq!(
            tests.iter().map(|test| test.name.as_str()).collect::<Vec<_>>(),
            ["bin a", "test b"]
        );
        // Failing examples: one that cargo did not start, one that the messages do not name, and nothing at all.
        let unrun = joined(two(), vec![record("/t/a")]).err().unwrap();
        assert!(unrun.contains("test b"), "{unrun}");
        let unlisted = joined(two(), vec![record("/t/a"), record("/t/b"), record("/tmp/doctest")])
            .err()
            .unwrap();
        assert!(unlisted.contains("/tmp/doctest"), "{unlisted}");
        assert!(joined(BTreeMap::new(), Vec::new()).is_err());
    }

    #[test]
    fn the_variables_of_the_build_are_put_back_as_this_process_has_them() {
        let mut env = vec![
            ("HARNESS_TEST_ONLY_IN_BUILD".into(), "1".into()),
            ("PATH".into(), "/changed".into()),
        ];
        restored(&mut env, &["HARNESS_TEST_ONLY_IN_BUILD", "PATH"]);
        assert_eq!(env, vec![(OsString::from("PATH"), std::env::var_os("PATH").unwrap())]);
    }
}
