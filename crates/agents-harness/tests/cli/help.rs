//! Decision table for the table of subcommands that `--help` prints: every subcommand once under a group in both languages,
//! every one implemented, and a closed standard output that does not panic.

use std::io::Read;
use std::process::{Command, Stdio};

use crate::common::{self, bin, repo_root, run_in, text};

/// The groups of a `--help` output under `header`: each group line (two spaces and a name ending with a colon) with the subcommand names of the rows under it (four spaces).
/// A row before any group line goes under the group `""`.
fn listed_groups(output: &str, header: &str) -> Vec<(String, Vec<String>)> {
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    let Some(rest) = output.split(&format!("{header}\n")).nth(1) else {
        return groups;
    };
    for line in rest.lines() {
        if line.is_empty() {
            continue;
        }
        if !line.starts_with("  ") {
            break;
        }
        if let Some(row) = line.strip_prefix("    ") {
            if groups.is_empty() {
                groups.push((String::new(), Vec::new()));
            }
            let name = row.split_whitespace().next().unwrap_or("").to_string();
            groups.last_mut().unwrap().1.push(name);
        } else if let Some(name) = line.trim().strip_suffix(':') {
            groups.push((name.to_string(), Vec::new()));
        }
    }
    groups
}

/// The problem of the grouping, as text: a row with no group, a group with no subcommand, and a subcommand that appears more than once. None when it is sound.
fn group_problem(groups: &[(String, Vec<String>)]) -> Option<String> {
    let mut seen: Vec<&str> = Vec::new();
    for (group, names) in groups {
        if group.is_empty() {
            return Some(format!("グループに入っていない行: {names:?}"));
        }
        if names.is_empty() {
            return Some(format!("下位コマンドの無いグループ: {group}"));
        }
        for name in names {
            if seen.contains(&name.as_str()) {
                return Some(format!("2 回出る下位コマンド: {name}"));
            }
            seen.push(name);
        }
    }
    None
}

#[test]
fn help_shows_every_command_once_under_a_group_in_both_languages() {
    // Passing example: in Japanese and in English, `--help` lists the subcommands under groups, each once, the same groups with the same
    // subcommands in the same order. Failing examples: a row with no group, a group with nothing under it, and a subcommand in two groups.
    let root = repo_root();
    let ja = listed_groups(&text(&run_in(&root, &["--help"]).stdout), "下位コマンド:");
    let english = Command::new(bin())
        .arg("--help")
        .current_dir(&root)
        .stdin(Stdio::null())
        .env(common::LANG_ENV, "en")
        .output()
        .expect("cannot start");
    let en = listed_groups(&text(&english.stdout), "Subcommands:");
    assert!(ja.len() >= 4, "{ja:?}");
    assert_eq!(group_problem(&ja), None);
    assert_eq!(group_problem(&en), None);
    assert_eq!(ja.len(), en.len(), "{ja:?} {en:?}");
    for ((_, ja_names), (_, en_names)) in ja.iter().zip(&en) {
        assert_eq!(ja_names, en_names);
    }
    let group = |name: &str, names: &[&str]| (name.to_string(), names.iter().map(ToString::to_string).collect());
    let sound = vec![group("a", &["x", "y"]), group("b", &["z"])];
    assert_eq!(group_problem(&sound), None);
    assert!(
        group_problem(&[group("", &["x"])])
            .unwrap()
            .contains("グループに入っていない")
    );
    assert!(
        group_problem(&[group("a", &[])])
            .unwrap()
            .contains("下位コマンドの無い")
    );
    assert!(
        group_problem(&[group("a", &["x"]), group("b", &["x"])])
            .unwrap()
            .contains("2 回出る")
    );
}

#[test]
fn every_command_is_ported() {
    // Every subcommand in the table is implemented (it does not end with 2 and the "未実装" message. The 4 bun ones are included). `--help` prints the description of the command (for the bun ones, of the checker) and ends with 0.
    let root = repo_root();
    let listed = text(&run_in(&root, &["--help"]).stdout);
    let names: Vec<String> = listed_groups(&listed, "下位コマンド:")
        .into_iter()
        .flat_map(|(_, names)| names)
        .collect();
    assert!(names.len() > 20, "cannot read the subcommand table: {names:?}");
    for name in &names {
        let done = run_in(&root, &[name.as_str(), "--help"]);
        assert!(
            !text(&done.stderr).starts_with("未実装: "),
            "{name}: {}",
            text(&done.stderr)
        );
        assert_eq!(done.status.code(), Some(0), "{name}: {}", text(&done.stderr));
    }
    // Passing example: version and hook give 0. An unknown subcommand gives 2, not the "未実装" message.
    assert_eq!(run_in(&root, &["version"]).status.code(), Some(0));
    assert_eq!(run_in(&root, &["hook", "guard"]).status.code(), Some(0));
    let unknown = run_in(&root, &["no-such"]);
    assert_eq!(unknown.status.code(), Some(2));
    assert!(text(&unknown.stderr).starts_with("知らない下位コマンド: no-such"));
}

#[test]
fn closed_stdout_does_not_panic() {
    let mut child = Command::new(bin())
        .arg("--help")
        .env(common::LANG_ENV, common::LANG_JA)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("cannot start");
    drop(child.stdout.take());
    let mut stderr = String::new();
    child
        .stderr
        .take()
        .expect("stderr")
        .read_to_string(&mut stderr)
        .expect("cannot read stderr");
    let status = child.wait().expect("does not finish");
    assert!(
        !stderr.contains("panicked"),
        "panicked because standard output was closed: {stderr}"
    );
    // It ends by the default of SIGPIPE (signal 13), or it was closed after writing finished (0).
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        assert!(status.signal() == Some(13) || status.code() == Some(0), "{status:?}");
    }
}
