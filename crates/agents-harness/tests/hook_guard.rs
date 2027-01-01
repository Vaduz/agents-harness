//! Decision table for guard (PreToolUse)
//! (→ docs/decisions/guard.md#guard-の正規表現の設定は-regex-crate-で読み読めない形は当たらない扱いにする).
//!
//! Launches `hook guard` with a payload JSON on stdin, and checks the JSON on stdout and the exit code. The rows are in
//! guard_table (it checks not only deny and ask, but also that valid forms pass through). The clone to be judged is
//! built in a temporary directory, and the user's git settings are not read.
//!
//! The rows run in both Japanese (`common::LANG_JA`) and English, to check that the decision does not change with the
//! language (→ docs/decisions/i18n.md#出力の文面は-msg-に移し機械が読む値は言語で変えない). In English, it also checks that no Japanese remains (that is, no translation is
//! missing) in the reasons of deny and ask and in the one line printed when the settings cannot be read
//! (`systemMessage`), outside the parts copied from the command and the settings.

mod common;
mod guard_table;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use common::hook::decision_of;
use common::parallel::failing_rows;
use common::{Scratch, bare_path, git_tree, run_isolated, text, write};
use guard_table::Owner;
use serde_json::{Value, json};

/// The language in which the decision table runs (the value of `common::LANG_ENV`).
const LANGS: [&str; 2] = [common::LANG_JA, "en"];

/// Launches guard in the clone `root` (cwd and CLAUDE_PROJECT_DIR are `root`). Returns (exit code, stdout).
fn guard(root: &Path, args: &[&str], payload: &Value) -> (Option<i32>, String) {
    guard_in(common::LANG_JA, root, args, payload)
}

/// Launches `guard` in the language `lang`.
fn guard_in(lang: &str, root: &Path, args: &[&str], payload: &Value) -> (Option<i32>, String) {
    guard_text(lang, root, args, &payload.to_string())
}

/// A form of `guard_in` that passes the payload as a string as it is (for payloads that cannot be written with `json!`).
fn guard_text(lang: &str, root: &Path, args: &[&str], payload: &str) -> (Option<i32>, String) {
    guard_env(lang, root, args, payload, &[])
}

/// A form of `guard_text` that adds the variables `extra` to the environment, which is otherwise cleared.
fn guard_env(lang: &str, root: &Path, args: &[&str], payload: &str, extra: &[(&str, &str)]) -> (Option<i32>, String) {
    let mut full = vec!["hook", "guard"];
    full.extend_from_slice(args);
    let mut env = vec![
        ("CLAUDE_PROJECT_DIR", root.display().to_string()),
        ("HOME", root.display().to_string()),
        ("PATH", bare_path(root)),
        (common::LANG_ENV, lang.to_string()),
    ];
    env.extend(extra.iter().map(|(key, value)| (*key, value.to_string())));
    let done = run_with_stdin(root, &full, &env, payload);
    (done.status.code(), text(&done.stdout))
}

/// Whether the character is Japanese (kana, kanji, full-width symbols).
fn japanese(ch: char) -> bool {
    matches!(ch, '\u{3040}'..='\u{30ff}' | '\u{4e00}'..='\u{9fff}' | '\u{ff00}'..='\u{ffef}')
}

/// The untranslated Japanese characters left in the reason and `systemMessage` of guard launched in English. The reason
/// copies part of the command and values of the settings (such as `DEV_HINT`), so characters present in `input` (the
/// command or path, and the placed settings) are not counted. Empty for output that is not JSON.
fn untranslated(stdout: &str, input: &str) -> String {
    let Ok(parsed) = serde_json::from_str::<Value>(stdout) else {
        return String::new();
    };
    [
        &parsed["hookSpecificOutput"]["permissionDecisionReason"],
        &parsed["systemMessage"],
    ]
    .iter()
    .filter_map(|value| value.as_str())
    .flat_map(str::chars)
    .filter(|ch| japanese(*ch) && !input.contains(*ch))
    .collect()
}

// How missing translations are counted. Failing example: the reason or systemMessage has Japanese
// that is not in the input. Passing examples: English only; only Japanese copied from the input (the command or the
// settings); no output, which contains no decision.
#[test]
fn untranslated_counts_only_japanese_not_from_the_input() {
    let reason = |text: &str| json!({"hookSpecificOutput": {"permissionDecisionReason": text}}).to_string();
    let warning = |text: &str| json!({"systemMessage": text}).to_string();
    assert_eq!(untranslated(&reason("禁止。Detected: x"), "x"), "禁止");
    assert_eq!(untranslated(&warning("設定を読めない"), ""), "設定を読めない");
    assert_eq!(untranslated(&reason("forbidden. Detected: x"), "x"), "");
    assert_eq!(
        untranslated(&reason("Use 起動. Detected: x"), "dev_hint = \"起動\""),
        ""
    );
    assert_eq!(untranslated(&warning("cannot read 設定.toml"), "/tmp/設定.toml"), "");
    assert_eq!(untranslated("", ""), "");
}

fn run_with_stdin(cwd: &Path, args: &[&str], env: &[(&str, String)], stdin: &str) -> std::process::Output {
    use std::process::Command;
    let mut command = Command::new(common::bin());
    command
        .args(args)
        .current_dir(cwd)
        .env_clear()
        .envs(crate::common::profile_env())
        .env(common::LANG_ENV, common::LANG_JA)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null");
    for (key, value) in env {
        command.env(key, value);
    }
    common::output_with_input(&mut command, stdin.as_bytes())
}

fn bash(command: &str) -> Value {
    json!({"tool_name": "Bash", "tool_input": {"command": command}})
}

/// A temporary git clone with the settings (an empty TOML) placed (it does not print the notice for missing settings).
fn tree(scratch: &Scratch) -> PathBuf {
    let root = git_tree(scratch, &[]);
    write(&root, ".config/agent-harness.toml", "");
    root
}

fn expect_rows(lang: &str, root: &Path, rows: &[(&str, &str)], args: &[&str]) {
    expect_rows_env(lang, root, rows, args, &[]);
}

fn expect_rows_env(lang: &str, root: &Path, rows: &[(&str, &str)], args: &[&str], env: &[(&str, &str)]) {
    let wrong = failing_rows(rows, |(expected, command)| {
        let command = command.replace("{REPO}", &root.display().to_string());
        let (code, stdout) = guard_env(lang, root, args, &bash(&command).to_string(), env);
        let actual = if code == Some(0) {
            decision_of(&stdout)
        } else {
            format!("error({code:?})")
        };
        let mut wrong = Vec::new();
        if actual != *expected {
            wrong.push(format!("{lang}: expected={expected} actual={actual}  {command}"));
        }
        let left = untranslated(&stdout, &command);
        if lang != common::LANG_JA && !left.is_empty() {
            wrong.push(format!("{lang}: untranslated characters {left:?}  {command}"));
        }
        wrong
    });
    assert!(wrong.is_empty(), "{} rows disagree:\n{}", wrong.len(), wrong.join("\n"));
}

// The helper the long tables run their rows on (`common::parallel::failing_rows`). Failing example: every failing row is reported, in the order of the table, and a row that panics neither stops the others nor goes unreported.
// Passing example: a table whose rows pass reports nothing.
#[test]
fn a_table_run_on_threads_reports_every_failing_row_in_order() {
    let rows: Vec<usize> = (0..100).collect();
    let seen = AtomicUsize::new(0);
    let wrong = failing_rows(&rows, |row| {
        seen.fetch_add(1, Ordering::SeqCst);
        assert_ne!(*row, 3, "boom");
        if row % 40 == 7 {
            vec![format!("bad {row}")]
        } else {
            Vec::new()
        }
    });
    assert_eq!(seen.load(Ordering::SeqCst), rows.len());
    assert!(
        wrong[0].starts_with("row 4 of the table panicked: ") && wrong[0].contains("boom"),
        "{wrong:?}"
    );
    assert_eq!(wrong[1..], ["bad 7", "bad 47", "bad 87"]);
    assert_eq!(failing_rows(&rows, |_| Vec::new()), Vec::<String>::new());
}

#[test]
fn generic_rows() {
    let scratch = Scratch::new("guard-generic");
    let root = tree(&scratch);
    assert!(
        guard_table::GENERIC.len() > 100,
        "the table is too small: {}",
        guard_table::GENERIC.len()
    );
    for lang in LANGS {
        expect_rows(lang, &root, guard_table::GENERIC, &[]);
        expect_rows(lang, &root, guard_table::CODEX_GENERIC, &["agent=codex"]);
    }
}

#[test]
fn the_cloud_install_commands_pass_in_a_plain_clone_and_in_one_that_uses_the_harness() {
    let scratch = Scratch::new("guard-cloud-install");
    let plain = tree(&scratch);
    let other = Scratch::new("guard-cloud-install-derived");
    let derived = tree(&other);
    write(
        &derived,
        common::CONF_D,
        "[tools]\n\"github:Vaduz/agents-harness\" = \"v3.1.0\"\n",
    );
    write(&derived, ".agents/harness/bin/bootstrap", "#!/bin/sh\n");
    for lang in LANGS {
        for root in [&plain, &derived] {
            expect_rows(lang, root, guard_table::CLOUD_INSTALL, &[]);
        }
    }
}

#[test]
fn file_tool_and_apply_patch_rows() {
    let scratch = Scratch::new("guard-files");
    let root = tree(&scratch);
    let repo = root.display().to_string();
    for lang in LANGS {
        for (expected, tool, key, path) in guard_table::FILES {
            let path = path.replace("{REPO}", &repo);
            let payload = json!({"tool_name": tool, "tool_input": {*key: path}});
            let stdout = guard_in(lang, &root, &[], &payload).1;
            assert_eq!(decision_of(&stdout), *expected, "{lang}: {tool} {path}");
            if lang != common::LANG_JA {
                assert_eq!(untranslated(&stdout, &path), "", "{lang}: {tool} {path}");
            }
        }
        for (expected, patch) in guard_table::CODEX_FILES {
            let patch = patch.replace("{REPO}", &repo);
            let payload = json!({"tool_name": "apply_patch", "tool_input": {"command": patch}});
            let stdout = guard_in(lang, &root, &["agent=codex"], &payload).1;
            assert_eq!(decision_of(&stdout), *expected, "{lang}: apply_patch {patch}");
            if lang != common::LANG_JA {
                assert_eq!(untranslated(&stdout, &patch), "", "{lang}: apply_patch {patch}");
            }
        }
    }
}

#[test]
fn config_rows_and_warning() {
    for (expected, agent, toml, command, label) in guard_table::TOML {
        let scratch = Scratch::new("guard-toml");
        let root = git_tree(&scratch, &[]);
        if let Some(toml) = toml {
            write(&root, ".config/agent-harness.toml", toml);
        }
        let args: Vec<&str> = if agent.is_empty() { Vec::new() } else { vec![*agent] };
        let payload =
            json!({"cwd": root.display().to_string(), "tool_name": "Bash", "tool_input": {"command": command}});
        let input = format!("{command}{}{}", toml.unwrap_or(""), root.display());
        for lang in LANGS {
            let (code, stdout) = guard_in(lang, &root, &args, &payload);
            assert_eq!(code, Some(0), "{lang}: {label}");
            assert_eq!(decision_of(&stdout), *expected, "{lang}: {label}");
            if lang != common::LANG_JA {
                assert_eq!(untranslated(&stdout, &input), "", "{lang}: {label}: {stdout}");
            }
            // When the settings cannot be read, print only 1 line to the person (the decision does not change). If they
            // can be read, print nothing.
            let broken = toml.is_none_or(|toml| toml.starts_with("[guard\n"));
            assert_eq!(
                stdout.contains("\"systemMessage\""),
                broken,
                "{lang}: {label}: {stdout}"
            );
        }
    }
}

/// What the owner marker says for the specification `owner` (`Owner::No` has no marker).
fn marker_body(owner: Owner, root: &Path) -> String {
    let pointing = |path: &Path| json!({"repoRoot": path.display().to_string()}).to_string();
    match owner {
        Owner::Yes | Owner::No => pointing(root),
        Owner::Other => pointing(&root.join("elsewhere")),
        Owner::NotJson => "{not json".to_string(),
        Owner::NotObject => "[]".to_string(),
        Owner::RootNotText => json!({"repoRoot": 5}).to_string(),
        Owner::NoRoot => "{}".to_string(),
        Owner::HomeIsThis => json!({"repoRoot": "~"}).to_string(),
        Owner::HomeIsElsewhere => json!({"repoRoot": "~/elsewhere"}).to_string(),
        Owner::LinkToThis => {
            let link = root.with_file_name("link-to-repo");
            std::os::unix::fs::symlink(root, &link).unwrap();
            pointing(&link)
        }
    }
}

#[test]
fn owner_rows() {
    for (expected, owner, toml, command, label) in guard_table::OWNER {
        let scratch = Scratch::new("guard-owner");
        let root = git_tree(&scratch, &[]);
        write(&root, ".config/agent-harness.toml", toml);
        let parsed: toml::Table = toml.parse().unwrap();
        let marker = parsed
            .get("guard")
            .and_then(|guard| guard.get("db_owner_marker"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if !marker.is_empty() && *owner != Owner::No {
            fs::write(root.join(".git").join(marker), marker_body(*owner, &root)).unwrap();
        }
        let payload =
            json!({"cwd": root.display().to_string(), "tool_name": "Bash", "tool_input": {"command": command}});
        // Whether it is the owner is looked up with git, so git is needed on the PATH (bare_path places only git).
        let input = format!("{command}{toml}");
        for lang in LANGS {
            let stdout = guard_in(lang, &root, &[], &payload).1;
            assert_eq!(decision_of(&stdout), *expected, "{lang}: {label}");
            if lang != common::LANG_JA {
                assert_eq!(untranslated(&stdout, &input), "", "{lang}: {label}: {stdout}");
            }
        }
    }
}

/// One row of `CONFIGURED`, in both languages, in a clone of its own.
fn configured_row((expected, agent, toml, command, label, words): &guard_table::Configured) {
    let scratch = Scratch::new("guard-configured");
    let root = git_tree(&scratch, &[]);
    write(&root, ".config/agent-harness.toml", toml);
    let args: Vec<&str> = if agent.is_empty() { Vec::new() } else { vec![*agent] };
    let input = format!("{command}{toml}");
    for lang in LANGS {
        let (code, stdout) = guard_in(lang, &root, &args, &bash(command));
        assert_eq!(code, Some(0), "{lang}: {label}");
        assert_eq!(decision_of(&stdout), *expected, "{lang}: {label}: {stdout}");
        let reason = serde_json::from_str::<Value>(&stdout)
            .ok()
            .and_then(|parsed| {
                parsed["hookSpecificOutput"]["permissionDecisionReason"]
                    .as_str()
                    .map(str::to_string)
            })
            .unwrap_or_default();
        for word in *words {
            match word.strip_prefix('!') {
                Some(absent) => assert!(
                    !reason.contains(absent),
                    "{lang}: {label}: {absent:?} is present: {reason}"
                ),
                None => assert!(reason.contains(word), "{lang}: {label}: {word:?} is missing: {reason}"),
            }
        }
        if lang != common::LANG_JA {
            assert_eq!(untranslated(&stdout, &input), "", "{lang}: {label}: {stdout}");
        }
    }
}

// Rules filled by settings, told apart by the rule that hit: the decision, then the words the reason must carry (the
// flag, the script, the value; a word with `!` in front must not be there) and, in English, no Japanese left outside the
// command and the settings.
#[test]
fn configured_rule_rows() {
    let wrong = failing_rows(guard_table::CONFIGURED, |row| {
        configured_row(row);
        Vec::new()
    });
    assert!(wrong.is_empty(), "{} rows disagree:\n{}", wrong.len(), wrong.join("\n"));
}

// The shapes of the input of the tools that write a file.
#[test]
fn file_input_shape_rows() {
    let scratch = Scratch::new("guard-shapes");
    let root = tree(&scratch);
    for (expected, tool, input) in guard_table::FILE_SHAPES {
        let tool_input: Value = serde_json::from_str(input).unwrap();
        let payload = json!({"tool_name": tool, "tool_input": tool_input});
        for lang in LANGS {
            let stdout = guard_in(lang, &root, &[], &payload).1;
            assert_eq!(decision_of(&stdout), *expected, "{lang}: {tool} {input}");
            if lang != common::LANG_JA {
                assert_eq!(untranslated(&stdout, input), "", "{lang}: {tool} {input}");
            }
        }
    }
}

// Where the clone cannot tell the owner. Failing example: git cannot be started (PATH has no git), so the marker is
// unknown and the clone is treated as the owner. Passing example: git runs and says this is not a repository, so there is
// nothing to protect.
#[test]
fn owner_when_git_cannot_answer() {
    let toml = "[guard]\ndb_paths = [\"db\"]\ndb_owner_marker = \"db-owner.json\"\n";
    let command = bash("git checkout -- db/app.sqlite3");
    let scratch = Scratch::new("guard-owner-git");
    let root = git_tree(&scratch, &[]);
    write(&root, ".config/agent-harness.toml", toml);
    let no_git = scratch.path.join("no-git-bin");
    fs::create_dir_all(&no_git).unwrap();
    let env = vec![
        ("CLAUDE_PROJECT_DIR", root.display().to_string()),
        ("HOME", root.display().to_string()),
        ("PATH", no_git.display().to_string()),
    ];
    let done = run_with_stdin(&root, &["hook", "guard"], &env, &command.to_string());
    assert_eq!(decision_of(&text(&done.stdout)), "deny", "cannot launch git");

    let plain = scratch.path.join("plain");
    fs::create_dir_all(&plain).unwrap();
    write(&plain, ".config/agent-harness.toml", toml);
    let (code, stdout) = guard(&plain, &[], &command);
    assert_eq!(
        (code, decision_of(&stdout).as_str()),
        (Some(0), "allow"),
        "not a repository"
    );
}

// A commit without a pathspec while a merge or a rebase is in progress: git refuses a partial commit then, so the rule does
// not apply. The clone looked at is the one `git -C` names, and without it the one the call runs in (found by walking up
// from its cwd). Failing example: the clone looked at is idle. Passing example: it is in progress, or no git directory is
// found.
#[test]
fn commit_without_pathspec_depends_on_the_clone_looked_at() {
    let scratch = Scratch::new("guard-sequence");
    let root = tree(&scratch);
    let other = scratch.path.join("other");
    fs::create_dir_all(&other).unwrap();
    common::git(&other, &["init", "-q", "."]);
    let plain = scratch.path.join("plain");
    fs::create_dir_all(&plain).unwrap();
    fs::create_dir_all(root.join("web/sub")).unwrap();
    let call = |cwd: &Path, command: &str| {
        let payload =
            json!({"cwd": cwd.display().to_string(), "tool_name": "Bash", "tool_input": {"command": command}});
        let mut seen = Vec::new();
        for lang in LANGS {
            seen.push(decision_of(&guard_in(lang, &root, &[], &payload).1));
        }
        assert!(seen.windows(2).all(|pair| pair[0] == pair[1]), "{seen:?}");
        seen.remove(0)
    };
    let commit = "git commit -m x";
    let other_commit = format!("git -C {} commit -m x", other.display());
    let sub = root.join("web/sub");
    assert_eq!(call(&root, commit), "deny", "neither is in progress");
    assert_eq!(
        call(&sub, commit),
        "deny",
        "stopped from a subdirectory too when nothing is in progress"
    );
    assert_eq!(call(&root, &other_commit), "deny");

    fs::write(root.join(".git/MERGE_HEAD"), "0").unwrap();
    assert_eq!(call(&root, commit), "allow", "during a merge");
    assert_eq!(call(&sub, commit), "allow", "found by walking up from a subdirectory");
    assert_eq!(
        call(&root, &other_commit),
        "deny",
        "the other clone that -C points to has nothing in progress"
    );
    assert_eq!(call(&root, "git commit -m x -- a.md"), "allow", "there is a pathspec");

    fs::remove_file(root.join(".git/MERGE_HEAD")).unwrap();
    fs::create_dir_all(other.join(".git/rebase-merge")).unwrap();
    assert_eq!(
        call(&root, commit),
        "deny",
        "only the clone that -C points to has an operation in progress"
    );
    assert_eq!(
        call(&root, &other_commit),
        "allow",
        "the clone that -C points to is in a rebase"
    );

    assert_eq!(call(&plain, commit), "allow", "no git directory is found");
}

/// A clone for the push rule: a git repository with the settings committed (`tasks`; with None, no settings file is committed), the origin address that reads as GitHub's, and the remote-tracking branch of the default branch (no network is needed to read these).
fn push_clone(scratch: &Scratch, name: &str, tasks: &str) -> PathBuf {
    push_clone_of(scratch, name, Some(tasks))
}

fn push_clone_of(scratch: &Scratch, name: &str, tasks: Option<&str>) -> PathBuf {
    let root = scratch.path.join(name);
    fs::create_dir_all(&root).unwrap();
    common::git(&root, &["init", "-q", "-b", "main", "."]);
    if let Some(tasks) = tasks {
        write(&root, ".config/agent-harness.toml", tasks);
        common::git(&root, &["add", "-f", "--", ".config/agent-harness.toml"]);
    }
    common::git(
        &root,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "settings",
        ],
    );
    common::git(&root, &["remote", "add", "origin", "https://github.com/o/repo.git"]);
    common::git(&root, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    root
}

/// Whether the command writes a push that is asked about wherever the default-branch rule does not deny it: a force push (a
/// flag or a `+` refspec), and a push that deletes a remote branch (`--delete`) or mirrors.
fn is_asked(command: &str) -> bool {
    command.contains(" +")
        || command.contains("--force")
        || command.contains(" -uf")
        || command.contains(" -f ")
        || command.contains("--delete")
        || command.contains("--mirror")
        || command.contains(" :")
        || command.contains(" -d ")
}

/// Pushes from a clone on the default branch `main` where the default-branch rule applies: every form that reaches it is denied, and a tag, a branch and the override are not.
const PUSH_ON_DEFAULT: &[(&str, &str)] = &[
    ("deny", "git push"),
    ("deny", "git push origin"),
    ("deny", "git push origin main"),
    ("deny", "git push origin HEAD"),
    ("deny", "git push -u origin HEAD:main"),
    ("deny", "git push origin issue-1:refs/heads/main"),
    ("deny", "git push --delete origin main"),
    ("deny", "git push --all origin"),
    ("deny", "git push origin +main"),
    ("deny", "git push origin +HEAD:main"),
    ("deny", "git push --force origin main"),
    ("deny", "git push -f origin main"),
    ("deny", "git push -uf origin main"),
    ("deny", "git push origin issue-1 main"),
    ("allow", "git push origin issue-1"),
    ("allow", "git push --tags"),
    ("allow", "git push origin v1:refs/tags/v1"),
    ("allow", "git push --help"),
    ("allow", "git fetch origin main"),
    ("allow", "AGENT_GUARD_OK=1 git push origin main"),
    // The override lifts the deny of the default-branch rule, not the question about a force push.
    ("ask", "AGENT_GUARD_OK=1 git push origin +main"),
    ("ask", "AGENT_GUARD_OK=1 git push --force origin main"),
    ("ask", "AGENT_GUARD_OK=1 git push -uf origin main"),
    // A force push to a branch keeps asking.
    ("ask", "git push origin +issue-1"),
    ("ask", "git push --force origin issue-1"),
    // A push that deletes a branch of the remote or mirrors: to the default branch it is denied first (above); to another branch the rule that does not deny it asks, and the override keeps the question.
    ("ask", "git push origin :issue-1"),
    ("ask", "git push --delete origin issue-1"),
    ("ask", "git push -d origin issue-1"),
    ("ask", "AGENT_GUARD_OK=1 git push --delete origin issue-1"),
    ("ask", "AGENT_GUARD_OK=1 git push --delete origin main"),
    ("ask", "AGENT_GUARD_OK=1 git push --mirror"),
    ("deny", "git push origin :main"),
    ("deny", "git push -d origin main"),
    ("deny", "git push --mirror"),
    // A dry run on the default branch goes to it as a push does, and is denied; `-n` is not a deletion.
    ("deny", "git push -n"),
    ("allow", "git push origin HEAD:issue-1"),
];

/// The same from a clone on a branch of its own (`issue-1`): a bare push goes to that branch, and only a push that names the default branch is denied.
const PUSH_ON_BRANCH: &[(&str, &str)] = &[
    ("allow", "git push"),
    ("allow", "git push -u origin issue-1"),
    ("allow", "git push origin HEAD"),
    ("deny", "git push origin HEAD:main"),
    ("deny", "git push origin main"),
    ("deny", "git push origin +main"),
    ("deny", "git push --force origin main"),
    ("deny", "git push -uf origin main"),
    ("ask", "git push origin +issue-1"),
    ("ask", "git push --force origin issue-1"),
    ("ask", "git push --delete origin issue-1"),
    ("ask", "git push origin :issue-1"),
    ("deny", "git push --delete origin main"),
    ("deny", "git push origin :main"),
    ("deny", "git push --mirror"),
    ("allow", "git push -n"),
    ("allow", "git push origin HEAD:issue-1"),
];

/// The rows of `PUSH_ON_DEFAULT` that the default-branch rule alone denies: they pass where the rule does not apply.
fn denied_by_the_default_branch_rule_alone() -> Vec<(&'static str, &'static str)> {
    PUSH_ON_DEFAULT
        .iter()
        .filter(|(expected, command)| *expected == "deny" && !is_asked(command))
        .map(|(_, command)| ("allow", *command))
        .collect()
}

/// Forced and deleting pushes where the default-branch rule does not apply: asked about, in every spelling.
const PUSH_ASKED_ELSEWHERE: &[(&str, &str)] = &[
    ("ask", "git push origin +main"),
    ("ask", "git push --force origin main"),
    ("ask", "git push -uf origin main"),
    ("ask", "git push --delete origin main"),
    ("ask", "git push origin :main"),
    ("ask", "git push --delete origin issue-1"),
    ("ask", "git push --mirror"),
];

#[test]
fn a_push_to_the_default_branch_is_denied_from_a_worker_clone_in_the_pr_flow_and_passes_everywhere_else() {
    let scratch = Scratch::new("guard-push");
    let organizer = push_clone(&scratch, "repo", "[tasks]\nflow = \"pr\"\n");
    let worker = push_clone(&scratch, "repo2", "[tasks]\nflow = \"pr\"\n");
    let push_flow_worker = push_clone(&scratch, "repo3", "[tasks]\nflow = \"push\"\n");
    let unset_worker = push_clone(&scratch, "repo4", "");
    // Passing example of the table: the same pushes from the Organizer's clone and from a clone of the push flow.
    for lang in LANGS {
        expect_rows(lang, &worker, PUSH_ON_DEFAULT, &[]);
        let passing = denied_by_the_default_branch_rule_alone();
        expect_rows(lang, &organizer, &passing, &[]);
        expect_rows(lang, &push_flow_worker, &passing, &[]);
        // Where the default-branch rule does not apply, a force push is still a force push.
        expect_rows(lang, &organizer, PUSH_ASKED_ELSEWHERE, &[]);
        expect_rows(lang, &push_flow_worker, PUSH_ASKED_ELSEWHERE, &[]);
        // A clone that writes nothing about the flow works in the PR flow (the default), so it is denied as the Worker that writes `pr` is.
        expect_rows(lang, &unset_worker, PUSH_ON_DEFAULT, &[]);
    }
    // On a branch of its own.
    common::git(&worker, &["switch", "-q", "-c", "issue-1"]);
    for lang in LANGS {
        expect_rows(lang, &worker, PUSH_ON_BRANCH, &[]);
    }
    // `-C` names the clone the push is for: the Organizer's session pushing for itself passes, and one that pushes for the Worker's clone is denied.
    let for_worker = format!("git -C {} push origin main", worker.display());
    let for_organizer = format!("git -C {} push origin main", organizer.display());
    for lang in LANGS {
        let ask = |root: &Path, command: &str| decision_of(&guard_in(lang, root, &[], &bash(command)).1);
        assert_eq!(ask(&organizer, &for_worker), "deny");
        assert_eq!(ask(&worker, &for_organizer), "allow");
    }
}

// A cloud session has the repository cloned alone, so the clone never counts as a Worker's. Failing examples: with `CLAUDE_CODE_REMOTE=true` and the PR flow, every form that the rule stops for a Worker's clone, and the text names the commands that work there.
// Passing examples: the same clone without the variable or with another value of it, the push flow, a repository with no settings file committed, and a branch, a tag and the override (rows of the tables).
// The border: a settings file committed without the key is the PR flow, no file is no flow, and what is read is the committed file.
#[test]
fn a_push_to_the_default_branch_is_denied_in_a_cloud_session_in_the_pr_flow() {
    let scratch = Scratch::new("guard-push-cloud");
    let lone = push_clone(&scratch, "repo", "[tasks]\nflow = \"pr\"\n");
    let other = Scratch::new("guard-push-cloud-push");
    let push_flow = push_clone(&other, "repo", "[tasks]\nflow = \"push\"\n");
    let cloud = [("CLAUDE_CODE_REMOTE", "true")];
    let passing = denied_by_the_default_branch_rule_alone();
    for lang in LANGS {
        expect_rows_env(lang, &lone, PUSH_ON_DEFAULT, &[], &cloud);
        expect_rows_env(lang, &push_flow, &passing, &[], &cloud);
        expect_rows_env(lang, &push_flow, PUSH_ASKED_ELSEWHERE, &[], &cloud);
        for outside in [&[][..], &[("CLAUDE_CODE_REMOTE", "1")][..]] {
            expect_rows_env(lang, &lone, &passing, &[], outside);
            expect_rows_env(lang, &lone, PUSH_ASKED_ELSEWHERE, &[], outside);
        }
        let push = bash("git push origin HEAD:main").to_string();
        let (_, reason) = guard_env(lang, &lone, &[], &push, &cloud);
        assert!(reason.contains("repos/{owner}/{repo}/pulls"), "{lang}: {reason}");
    }
    let (unset_dir, bare_dir) = (
        Scratch::new("guard-push-cloud-unset"),
        Scratch::new("guard-push-cloud-bare"),
    );
    let unset = push_clone(&unset_dir, "repo", "");
    let no_file = push_clone_of(&bare_dir, "repo", None);
    // A file that is only in the working tree is not committed, and an uncommitted edit of a committed one does not lift the rule.
    write(&no_file, ".config/agent-harness.toml", "[tasks]\nflow = \"pr\"\n");
    write(&lone, ".config/agent-harness.toml", "[tasks]\nflow = \"push\"\n");
    for lang in LANGS {
        expect_rows_env(lang, &unset, PUSH_ON_DEFAULT, &[], &cloud);
        expect_rows_env(lang, &lone, PUSH_ON_DEFAULT, &[], &cloud);
        expect_rows_env(lang, &no_file, &passing, &[], &cloud);
        expect_rows_env(lang, &no_file, PUSH_ASKED_ELSEWHERE, &[], &cloud);
    }
    common::git(&lone, &["switch", "-q", "-c", "issue-1"]);
    for lang in LANGS {
        expect_rows_env(lang, &lone, PUSH_ON_BRANCH, &[], &cloud);
    }
}

/// The words `docs/development.md` writes in front of a command on a machine that runs as root. The runner of `cloud-check` and the Worker's prompts are held to the same words by a test of the runner.
fn prefix_for_root() -> &'static str {
    let instructions = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/development.md"));
    let line = instructions.lines().find(|line| line.starts_with("setpriv "));
    let (prefix, _) = line
        .expect("the form in docs/development.md")
        .split_once(" -- ")
        .expect("`--` ends the options of setpriv");
    prefix
}

/// Commands behind the form for a machine that runs as root, from a cloud session on the default branch in the PR flow.
const BEHIND_PREFIX_FOR_ROOT: &[(&str, &str)] = &[
    ("deny", "git add -A"),
    ("deny", "git commit -m x"),
    ("deny", "git commit -a -m x"),
    ("ask", "git push --force origin issue-1"),
    ("deny", "git push --force"),
    ("deny", "git push origin HEAD:main"),
    ("deny", "git push origin main"),
    ("allow", "git push origin issue-1"),
    ("allow", "git commit -q -F tmp/m.txt -- a.md"),
    ("allow", "src/agents_harness/bin/bootstrap check --harness"),
];

// The guard reads what the documents tell a session that runs as root to write: each command behind the prefix is judged as the bare command is.
// Failing examples: staging everything, a commit without paths, a force push and a push to the default branch. Passing examples: a commit of a path, the checks, and a push of a branch.
#[test]
fn the_guard_reads_the_commands_behind_the_documented_form_for_root() {
    let scratch = Scratch::new("guard-root-form");
    let lone = push_clone(&scratch, "repo", "[tasks]\nflow = \"pr\"\n");
    let rows: Vec<(&str, String)> = BEHIND_PREFIX_FOR_ROOT
        .iter()
        .map(|(expected, command)| (*expected, format!("{} -- {command}", prefix_for_root())))
        .collect();
    let rows: Vec<(&str, &str)> = rows
        .iter()
        .map(|(expected, command)| (*expected, command.as_str()))
        .collect();
    for lang in LANGS {
        expect_rows_env(lang, &lone, &rows, &[], &[("CLAUDE_CODE_REMOTE", "true")]);
        // The prefix covers its own command only: what is joined after it is read as it is.
        let joined = format!("{} -- git status && git add -A", prefix_for_root());
        assert_eq!(decision_of(&guard_in(lang, &lone, &[], &bash(&joined)).1), "deny");
    }
}

/// One `gh api` call (without `gh api`) reduced to what its copies have to share: the endpoint, the flags and the names of the fields. Placeholders (`<branch>`, `issue-<Issue number>`) and the values of the fields are
/// dropped, except the `@` that reads a value from a file.
fn call_shape(call: &str) -> String {
    // A placeholder can hold spaces (`<default branch>`), so it goes before the call is split into words.
    let mut plain = String::new();
    let mut inside = false;
    for ch in call.chars() {
        match ch {
            '<' => inside = true,
            '>' if inside => {
                inside = false;
                plain.push('_');
            }
            _ if !inside => plain.push(ch),
            _ => {}
        }
    }
    let words: Vec<String> = plain
        .split_whitespace()
        .map(|word| match word.split_once('=') {
            Some((name, value)) => format!("{name}={}", if value.starts_with('@') { "@" } else { "" }),
            None => word.to_string(),
        })
        .collect();
    words.join(" ")
}

/// The shapes of the `gh api` calls written as inline code in `text` that hold `marker`.
fn rest_calls(text: &str, marker: &str) -> Vec<String> {
    text.lines()
        .flat_map(|line| line.split('`').skip(1).step_by(2))
        .filter_map(|span| span.strip_prefix("gh api "))
        .filter(|call| call.contains(marker))
        .map(call_shape)
        .collect()
}

// A cloud session posts through the REST API, and the forms are written again where they are read: the denial text and the `fix-issue` skill with its seeds. `multi-agent.md` is the source, and a copy that changes alone fails here.
// Failing examples: another endpoint, another or a missing field, a value that is no longer read from a file. Passing example: another placeholder as the value of a field or in the endpoint.
#[test]
fn the_copies_of_the_rest_forms_agree_with_the_document_they_come_from() {
    let opening = "repos/{owner}/{repo}/pulls -f title='<title>' -f head=<branch> -f base=<base> -F body=@<file>";
    for other in [
        opening.replace("/pulls", "/pull"),
        opening.replace("-f base=<base> ", ""),
        opening.replace("head=", "branch="),
        opening.replace("body=@", "body="),
    ] {
        assert_ne!(call_shape(&other), call_shape(opening), "{other}");
    }
    let same = opening
        .replace("<branch>", "issue-<Issue number>")
        .replace("<base>", "<default branch>");
    assert_eq!(call_shape(&same), call_shape(opening));

    let harness = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/agents_harness");
    let read = |relative: &str| fs::read_to_string(harness.join(relative)).unwrap();
    let source = read("docs/multi-agent.md");
    let documents = [
        "locales/en/docs/multi-agent.md",
        "skills/fix-issue/SKILL.md",
        "template/.agents/skills/fix-issue/SKILL.md.seed",
        "locales/en/template/.agents/skills/fix-issue/SKILL.md.seed",
    ];
    for marker in ["head=", "/comments -"] {
        let expected = rest_calls(&source, marker);
        assert_eq!(expected.len(), 1, "{marker}: {expected:?}");
        for relative in documents {
            assert_eq!(rest_calls(&read(relative), marker), expected, "{relative}: {marker}");
        }
    }
    // The denial text, as the hook writes it in each language.
    let scratch = Scratch::new("guard-rest-forms");
    let lone = push_clone(&scratch, "repo", "");
    let expected = rest_calls(&source, "head=");
    let push = bash("git push origin main").to_string();
    for lang in LANGS {
        let (_, stdout) = guard_env(lang, &lone, &[], &push, &[("CLAUDE_CODE_REMOTE", "true")]);
        let output: Value = serde_json::from_str(&stdout).unwrap();
        let reason = output["hookSpecificOutput"]["permissionDecisionReason"]
            .as_str()
            .unwrap();
        assert_eq!(rest_calls(reason, "head="), expected, "{lang}: {reason}");
    }
}

// Also decides payloads that serde_json cannot read but Python's json.load reads. Rows that match and rows that
// do not match are kept in pairs. The contract of silently passing payloads that cannot be read (empty stdin, `[]`) is
// checked by answers_are_the_python_json.
#[test]
fn raw_payload_rows() {
    let scratch = Scratch::new("guard-raw");
    let root = tree(&scratch);
    // Nesting depth: if it exceeds serde_json's limit (128) but is within pyjson's limit (1,000), decide; if it exceeds
    // that, pass without deciding (no abnormal exit. Python 3.12 reads up to 9,997, so only depths 1,001 to 9,997 give
    // a different answer).
    let nested = |depth: usize| {
        format!(
            "{{\"x\": NaN, \"y\": {}{}, \"tool_name\": \"Bash\", \"tool_input\": {{\"command\": \"git add -A\"}}}}",
            "[".repeat(depth),
            "]".repeat(depth)
        )
    };
    let mut rows: Vec<(&str, String, &str)> = guard_table::RAW
        .iter()
        .map(|(expected, payload, label)| (*expected, payload.to_string(), *label))
        .collect();
    rows.push(("deny", nested(200), "深さ 200 の入れ子"));
    rows.push(("allow", nested(1000), "深さの上限を超える入れ子"));
    for lang in LANGS {
        for (expected, payload, label) in &rows {
            let (code, stdout) = guard_text(lang, &root, &[], payload);
            assert_eq!(code, Some(0), "{lang}: {label}");
            assert_eq!(decision_of(&stdout), *expected, "{lang}: {label}");
            if lang != common::LANG_JA {
                assert_eq!(untranslated(&stdout, payload), "", "{lang}: {label}: {stdout}");
            }
        }
    }
}

#[test]
fn reads_the_config_of_the_cwd_tree() {
    let scratch = Scratch::new("guard-root-cwd");
    let base = scratch.path.clone();
    let linked = base.join("linked");
    fs::create_dir_all(linked.join("sub")).unwrap();
    fs::create_dir_all(base.join("other")).unwrap();
    common::git(&linked, &["init", "-q", "."]);
    write(&linked, ".config/agent-harness.toml", "[git]\nforbid_add_all = false\n");
    for (cwd, project, expected, label) in guard_table::ROOT_CWD {
        let dir = base.join(cwd);
        let mut env = vec![("HOME", base.display().to_string()), ("PATH", bare_path(&base))];
        if !project.is_empty() {
            env.push(("CLAUDE_PROJECT_DIR", base.join(project).display().to_string()));
        }
        let payload =
            json!({"cwd": dir.display().to_string(), "tool_name": "Bash", "tool_input": {"command": "git add -A"}});
        let done = run_with_stdin(&dir, &["hook", "guard"], &env, &payload.to_string());
        assert_eq!(decision_of(&text(&done.stdout)), *expected, "{label}");
    }
}

#[test]
fn answers_are_the_python_json() {
    let scratch = Scratch::new("guard-json");
    let root = tree(&scratch);
    // The wording of deny and the shape of the JSON (the same as Python's json.dump. Characters outside ASCII are
    // written as \uXXXX).
    let (code, stdout) = guard(&root, &[], &bash("git add -A"));
    assert_eq!(code, Some(0));
    let parsed: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(
        parsed,
        json!({"hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "permissionDecision": "deny",
            "permissionDecisionReason": "git で全部まとめてステージすることは禁止（無関係なファイルが混ざる）。検出した引数: -A 。触ったパスを指定して `git add <path> <path>` を実行する。",
        }})
    );
    assert!(
        stdout.is_ascii() && stdout.starts_with("{\"hookSpecificOutput\": {\"hookEventName\": \"PreToolUse\", "),
        "{stdout}"
    );
    // ask is ask in Claude, and in Codex a reason is added and it becomes deny.
    let reason = "force push は共有履歴を壊しうる。実行してよいか確認する。";
    let ask: Value = serde_json::from_str(&guard(&root, &[], &bash("git push --force origin main")).1).unwrap();
    assert_eq!(ask["hookSpecificOutput"]["permissionDecision"], "ask");
    assert_eq!(ask["hookSpecificOutput"]["permissionDecisionReason"], reason);
    let codex: Value =
        serde_json::from_str(&guard(&root, &["agent=codex"], &bash("git push --force origin main")).1).unwrap();
    assert_eq!(
        codex["hookSpecificOutput"]["permissionDecisionReason"],
        format!(
            "{reason} Codex の PreToolUse は ask を扱わないので、この呼び出しは止めた。必要なら、ユーザが自分で実行する。"
        )
    );
    // If nothing matches, print nothing. A payload that cannot be read also passes silently. JSON that is not an object
    // ends with 1.
    assert_eq!(guard(&root, &[], &bash("git status")), (Some(0), String::new()));
    let done = run_isolated(&root, &["hook", "guard"], &[]);
    assert_eq!(
        (done.status.code(), text(&done.stdout)),
        (Some(0), String::new()),
        "empty stdin"
    );
    let env = vec![("HOME", root.display().to_string()), ("PATH", bare_path(&root))];
    assert_eq!(
        run_with_stdin(&root, &["hook", "guard"], &env, "[]").status.code(),
        Some(1)
    );
}

// When launched in English, the decision and the shape of the JSON are the same, and the reason is in English. The
// passing example (a Japanese environment) is answers_are_the_python_json.
#[test]
fn answers_in_english() {
    let scratch = Scratch::new("guard-json-en");
    let root = tree(&scratch);
    let reason_of = |args: &[&str], command: &str| -> (String, String) {
        let (code, stdout) = guard_in("en", &root, args, &bash(command));
        assert_eq!(code, Some(0), "{command}");
        let parsed: Value = serde_json::from_str(&stdout).unwrap();
        (
            parsed["hookSpecificOutput"]["permissionDecision"]
                .as_str()
                .unwrap_or("")
                .to_string(),
            parsed["hookSpecificOutput"]["permissionDecisionReason"]
                .as_str()
                .unwrap_or("")
                .to_string(),
        )
    };
    assert_eq!(
        reason_of(&[], "git add -A"),
        (
            "deny".to_string(),
            "Staging everything at once with git is forbidden (unrelated files get mixed in). Run \
             `git add <path> <path>` with the paths you changed. Detected argument: -A"
                .to_string()
        )
    );
    let reason = "A force push can break shared history. Confirm whether it may be run.";
    assert_eq!(
        reason_of(&[], "git push --force origin main"),
        ("ask".to_string(), reason.to_string())
    );
    assert_eq!(
        reason_of(&["agent=codex"], "git push --force origin main"),
        (
            "deny".to_string(),
            format!(
                "{reason} Codex's PreToolUse does not handle ask, so this call was stopped. If it is needed, the user runs it themself."
            )
        )
    );
}

// The sentence about the rest of the command (→ docs/decisions/guard.md). Failing example: a refusal of a command with
// several parts that says nothing about the other parts. Passing example: a refusal of a single command (quoted
// separators, a heredoc body and `2>&1` do not make parts), and a refusal of a file tool.
#[test]
fn a_refusal_of_a_command_with_several_parts_says_that_none_of_them_ran() {
    let scratch = Scratch::new("guard-parts");
    let root = tree(&scratch);
    let reason = |lang: &str, args: &[&str], payload: &Value| -> String {
        let stdout = guard_in(lang, &root, args, payload).1;
        let parsed: Value = serde_json::from_str(&stdout).unwrap_or_else(|_| panic!("no refusal: {payload}"));
        parsed["hookSpecificOutput"]["permissionDecisionReason"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let denied = [
        ("ja", "このコマンドは、どの部分も実行されていない"),
        ("en", "No part of this command ran"),
    ];
    let asked = [
        ("ja", "承認されなければ、このコマンドはどの部分も実行されない"),
        ("en", "If this call is not approved, no part of this command runs"),
    ];
    // (command, agent arguments, whether it has several parts, whether the answer is a confirmation)
    let rows: &[(&str, &[&str], bool, bool)] = &[
        ("printf x > note.txt && git commit -m x", &[], true, false),
        ("echo x > m.txt\ngit commit -F m.txt", &[], true, false),
        ("MSG=x; git commit -m \"$MSG\"", &[], true, false),
        ("cat > m <<'EOF'\ntext\nEOF\ngit add -A", &[], true, false),
        ("true && git add -A", &[], true, false),
        ("true && git push --force origin main", &["agent=codex"], true, false),
        ("true && git push --force origin main", &[], true, true),
        ("git commit -m x", &[], false, false),
        ("git commit -F - <<'EOF'\na; b && c\nsecond\nEOF", &[], false, false),
        ("git commit -m 'a && b'", &[], false, false),
        ("git add -A 2>&1", &[], false, false),
        ("git add -A;", &[], false, false),
        ("git push --force origin main", &["agent=codex"], false, false),
        ("git push --force origin main", &[], false, true),
    ];
    for &(command, args, several, confirmation) in rows {
        for (index, (lang, _)) in denied.iter().enumerate() {
            let text = reason(lang, args, &bash(command));
            let (with, without) = if confirmation {
                (asked[index].1, denied[index].1)
            } else {
                (denied[index].1, asked[index].1)
            };
            assert_eq!(text.contains(with), several, "{lang}: {command:?} {args:?}: {text}");
            assert!(!text.contains(without), "{lang}: {command:?} {args:?}: {text}");
        }
    }
    // The sentence is on a line of its own: the reason before it ends in text quoted from the command.
    for (lang, sentence) in denied {
        let text = reason(lang, &[], &bash("true && git add -A"));
        assert!(text.contains(&format!("\n{sentence}")), "{lang}: {text}");
    }
    // A refused write of a file tool has no command and no parts.
    let write = json!({"tool_name": "Write", "tool_input": {
        "file_path": root.join(".config/mise/conf.d/agents-harness.toml").to_string_lossy(),
        "content": "a\nb; c"
    }});
    for (index, (lang, _)) in denied.iter().enumerate() {
        let text = reason(lang, &[], &write);
        assert!(!text.contains(denied[index].1), "{lang}: {text}");
    }
}

// An allowed `gh` write leaves one record of its body for the watch, outside the clone. Passing examples: the record, with nothing said. Failing examples: a denied command and one that only reads leave none; a state directory that cannot be written
// denies nothing and prints nothing.
#[test]
fn an_allowed_gh_write_leaves_a_record_and_a_state_that_cannot_be_written_changes_nothing() {
    let scratch = Scratch::new("guard-written");
    let root = git_tree(&scratch, &[]);
    write(&root, ".config/agent-harness.toml", "");
    let state = scratch.path.join("state");
    let records = || fs::read_dir(state.join("agents-harness/github-news/written")).map_or(0, Iterator::count);
    let run = |command: &str, state: &Path| {
        let payload = bash(command).to_string();
        let state = state.display().to_string();
        guard_env(common::LANG_JA, &root, &[], &payload, &[("XDG_STATE_HOME", &state)])
    };
    assert_eq!(run("gh issue view 1", &state), (Some(0), String::new()));
    let (_, denied) = run("git add -A && gh issue comment 1 --body hello", &state);
    assert_eq!(decision_of(&denied), "deny", "{denied}");
    assert_eq!(records(), 0);
    assert_eq!(run("gh issue comment 1 --body hello", &state), (Some(0), String::new()));
    assert_eq!(records(), 1);
    let blocked = scratch.path.join("blocked");
    fs::write(&blocked, "").unwrap();
    assert_eq!(
        run("gh issue comment 1 --body hello", &blocked),
        (Some(0), String::new())
    );
}
