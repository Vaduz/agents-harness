//! Decision table for the key check of `harness check` (→
//! docs/decisions/checks.md#鍵の形をした行は-commit-前の検査の固定の工程が止める). The rules have their own pairs in
//! src/checks/keys/rules/tests.rs; here real files go into a real index. Every value is built when the test runs: no
//! line of this file looks like a key.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use common::{ClosedMise, DerivedTree, Scratch, bin, git_unchecked, text, write, write_exec};

const CONFIG: &str = ".config/agent-harness.toml";
const PLAIN: &str = "[git.pre_commit]\nsteps = []\n";

/// An invented value: letters and digits, with no shape of a service.
fn value() -> String {
    "q7Rm2Xk9Wb4Tn8Yc3Hd6Jf1Lg5Ps0Vz".to_string()
}

fn line() -> String {
    format!("ACME_API_KEY={}\n", value())
}

/// A clone with one commit, the settings as given, and `tmp/` ignored.
fn fixture(scratch: &Scratch, name: &str, settings: &str) -> PathBuf {
    let repo = scratch.path.join(name);
    fs::create_dir_all(&repo).unwrap();
    git_unchecked(&repo, &["init", "-q", "-b", "main", "."]);
    git_unchecked(&repo, &["config", "user.email", "cases@example.invalid"]);
    git_unchecked(&repo, &["config", "user.name", "cases"]);
    write(&repo, CONFIG, settings);
    write(&repo, ".gitignore", "tmp/*\nlog/\n");
    write(&repo, "kept.txt", "first\n");
    git_unchecked(&repo, &["add", CONFIG, ".gitignore", "kept.txt"]);
    git_unchecked(&repo, &["commit", "-qm", "base"]);
    repo
}

fn add(repo: &Path, rel: &str, body: &str) {
    write(repo, rel, body);
    git_unchecked(repo, &["add", "-f", "--", rel]);
}

fn run_env(repo: &Path, args: &[&str], env: &[(&str, &str)]) -> Output {
    let mut command = Command::new(bin());
    command
        .arg("check")
        .args(args)
        .current_dir(repo)
        .env_clear()
        .envs(crate::common::profile_env())
        .env(common::LANG_ENV, common::LANG_JA)
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", repo)
        .envs(env.iter().copied());
    command.stdin(Stdio::null()).output().unwrap()
}

fn said(done: &Output) -> String {
    format!("{}{}", text(&done.stdout), text(&done.stderr))
}

/// Everything under `log/` of the clone.
fn logs(dir: &Path) -> String {
    let Ok(entries) = fs::read_dir(dir) else {
        return String::new();
    };
    entries
        .flatten()
        .map(|entry| {
            let path = entry.path();
            if path.is_dir() {
                logs(&path)
            } else {
                String::from_utf8_lossy(&fs::read(path).unwrap()).into_owned()
            }
        })
        .collect()
}

/// The check stops, names the place and the rule, and writes the value nowhere.
fn stopped(repo: &Path, place: &str) -> String {
    let done = run_env(repo, &[], &[]);
    let out = said(&done);
    assert_eq!(done.status.code(), Some(1), "{out}");
    assert!(out.contains(place), "{out}");
    assert!(
        !out.contains(&value()) && !logs(&repo.join("log")).contains(&value()),
        "{out}"
    );
    let json = said(&run_env(repo, &["--json"], &[]));
    assert!(!json.contains(&value()), "{json}");
    out
}

fn passes(repo: &Path) {
    let done = run_env(repo, &[], &[]);
    assert_eq!(done.status.code(), Some(0), "{}", said(&done));
}

#[test]
fn an_added_line_stops_and_a_removed_or_earlier_line_does_not() {
    let scratch = Scratch::new("keys-lines");
    // A file of tmp/, added with -f, with empty steps.
    let repo = fixture(&scratch, "tmp", PLAIN);
    add(&repo, "tmp/work/env.log", &format!("one\n{}", line()));
    stopped(&repo, "tmp/work/env.log の 2 行目: named-value");
    add(&repo, "tmp/work/env.log", "one\n");
    passes(&repo);
    // The line is there already: a change beside it and its removal pass.
    let repo = fixture(&scratch, "before", PLAIN);
    add(&repo, "env.txt", &line());
    git_unchecked(&repo, &["commit", "-qm", "earlier"]);
    add(&repo, "env.txt", &format!("{}more\n", line()));
    passes(&repo);
    add(&repo, "env.txt", "more\n");
    passes(&repo);
    // A log with a NUL byte, and a file that an attribute marks as binary.
    let repo = fixture(&scratch, "binary", PLAIN);
    add(&repo, ".gitattributes", "*.dat -diff\n");
    add(&repo, "a.log", &format!("\0\n{}", line()));
    add(&repo, "b.dat", &line());
    let out = stopped(&repo, "a.log の 2 行目");
    assert!(out.contains("b.dat の 1 行目"), "{out}");
}

// A commit of documents alone, with a step that would print the file: the finding starts no lane.
#[test]
fn a_finding_starts_no_lane_and_a_change_to_documents_is_read() {
    let scratch = Scratch::new("keys-lanes");
    let steps = "[git.pre_commit]\nsteps = [{ id = \"show\", cmd = \"cat note.md; false\", docs_only = true }]\n";
    let repo = fixture(&scratch, "docs", steps);
    add(&repo, "note.md", &line());
    let out = stopped(&repo, "note.md の 1 行目");
    assert!(out.contains("— default/show"), "{out}");
    add(&repo, "note.md", "a note\n");
    assert!(said(&run_env(&repo, &[], &[])).contains("a note"));
    let plan = said(&run_env(&repo, &["--plan"], &[]));
    assert!(plan.contains("'wiring-json', 'key-check'"), "{plan}");
}

#[test]
fn the_settings_turn_the_check_off() {
    let scratch = Scratch::new("keys-off");
    for (name, settings) in [
        ("key", "[git.pre_commit]\nkey_check = false\n"),
        ("all", "[git.pre_commit]\nenabled = false\n"),
    ] {
        let repo = fixture(&scratch, name, settings);
        add(&repo, "env.txt", &line());
        passes(&repo);
    }
}

#[test]
fn a_marker_lets_a_line_through_only_with_a_known_rule_and_a_reason() {
    let scratch = Scratch::new("keys-marker");
    let repo = fixture(&scratch, "marker", PLAIN);
    let marked = |marker: &str| format!("ACME_API_KEY={} # {marker}\n", value());
    add(
        &repo,
        "env.txt",
        &marked("harness:allow-key named-value: a value of a test"),
    );
    passes(&repo);
    for (marker, why) in [
        ("harness:allow-key named-value", "理由が無い"),
        ("harness:allow-key everything: a reason", "知らない名前"),
        (
            "harness:allow-key github-token: another rule",
            "env.txt の 1 行目: named-value",
        ),
    ] {
        add(&repo, "env.txt", &marked(marker));
        stopped(&repo, why);
    }
    // The value written as the rule name or in the reason of the marker is not printed either.
    add(&repo, "env.txt", &marked(&format!("harness:allow-key {}", value())));
    stopped(&repo, "env.txt の 1 行目");
}

#[test]
fn an_entry_of_the_settings_takes_effect_from_the_index_and_an_unusable_one_stops() {
    let scratch = Scratch::new("keys-entry");
    let repo = fixture(&scratch, "entry", PLAIN);
    let entry = |path: &str, rest: &str| {
        format!("[git.pre_commit]\nkey_check_allow = [{{ path = \"{path}\", rule = \"named-value\"{rest} }}]\n")
    };
    add(&repo, "env.json", &format!("{{\"API_KEY\": \"{}\"}}\n", value()));
    // Written but not staged: a reviewer would not see it.
    write(&repo, CONFIG, &entry("env.json", ", reason = \"test data\""));
    stopped(&repo, "env.json の 1 行目");
    git_unchecked(&repo, &["add", CONFIG]);
    passes(&repo);
    add(&repo, CONFIG, &entry("env.json", ""));
    let out = stopped(&repo, "1 件目: 理由が無い");
    assert!(out.contains("env.json の 1 行目"), "{out}");
    add(&repo, CONFIG, &entry("gone.json", ", reason = \"test data\""));
    stopped(&repo, "1 件目: path のファイルが commit の中身に無い");
}

#[test]
fn a_key_in_a_file_name_is_covered() {
    let scratch = Scratch::new("keys-name");
    let repo = fixture(&scratch, "name", PLAIN);
    let token = format!("ghp_{}{}", value(), value());
    add(&repo, &format!("{token}.txt"), &line());
    let out = stopped(&repo, "***.txt の 1 行目");
    assert!(!out.contains(&token), "{out}");
}

#[test]
fn a_git_that_fails_stops_the_commit_and_names_the_command_only() {
    let scratch = Scratch::new("keys-git");
    let repo = fixture(&scratch, "broken", PLAIN);
    write(&repo, "broken-index", &line());
    let index = repo.join("broken-index");
    let done = run_env(&repo, &[], &[("GIT_INDEX_FILE", index.to_str().unwrap())]);
    let out = said(&done);
    assert_eq!(done.status.code(), Some(1), "{out}");
    assert!(
        out.contains("`git diff` が失敗した") && !out.contains(&value()),
        "{out}"
    );
}

/// A pre-commit hook that runs the check of this binary.
fn hook(repo: &Path) {
    let body = format!(
        "#!/bin/sh\nexec env {}={} '{}' check hook\n",
        common::LANG_ENV,
        common::LANG_JA,
        bin().display()
    );
    write_exec(&repo.join(".git/hooks/pre-commit"), &body);
}

fn commit(repo: &Path, args: &[&str]) -> Output {
    let mut command = Command::new("git");
    command.arg("commit").args(args).current_dir(repo).stdin(Stdio::null());
    command.output().unwrap()
}

// `git commit -- <path>` builds a temporary index; a commit that concludes a merge is judged on what no parent has.
#[test]
fn a_real_commit_is_judged_on_what_it_adds() {
    let scratch = Scratch::new("keys-commit");
    let repo = fixture(&scratch, "partial", PLAIN);
    hook(&repo);
    // A derived repository is known by the version pin.
    write(&repo, ".agents/harness/harness-pin.toml", "");
    write(&repo, "kept.txt", &line());
    let done = commit(&repo, &["-m", "partial", "--", "kept.txt"]);
    let out = said(&done);
    assert!(
        !done.status.success() && out.contains("kept.txt の 1 行目") && !out.contains(&value()),
        "{out}"
    );
    write(&repo, "kept.txt", "clean\n");
    assert!(commit(&repo, &["-qm", "clean", "--", "kept.txt"]).status.success());

    // The other branch holds the line (committed with the check off), and the merge conflicts in another file.
    git_unchecked(&repo, &["switch", "-qc", "side"]);
    add(&repo, "brought.txt", &line());
    add(&repo, "kept.txt", "side\n");
    git_unchecked(&repo, &["commit", "-qm", "side", "--no-verify"]);
    git_unchecked(&repo, &["switch", "-q", "main"]);
    add(&repo, "kept.txt", "main\n");
    git_unchecked(&repo, &["commit", "-qm", "main", "--no-verify"]);
    let merge = Command::new("git")
        .args(["merge", "side"])
        .current_dir(&repo)
        .output()
        .unwrap();
    assert!(!merge.status.success(), "{}", said(&merge));
    add(&repo, "kept.txt", &format!("resolved\n{}", line()));
    let out = said(&commit(&repo, &["-qm", "merged"]));
    assert!(
        out.contains("kept.txt の 2 行目") && !out.contains("brought.txt"),
        "{out}"
    );
    add(&repo, "kept.txt", "resolved\n");
    let done = commit(&repo, &["-qm", "merged"]);
    assert!(done.status.success(), "{}", said(&done));
}

// A repository as `harness init` leaves it, with the settings as delivered and the delivered git hook.
#[test]
fn an_initialised_clone_stops_the_commit_and_passes_once_the_value_is_gone() {
    let Some(mise) = ClosedMise::new("keys-init") else {
        eprintln!("no mise: the case of an initialised clone was not run");
        return;
    };
    let tree = DerivedTree::init(&mise, env!("CARGO_PKG_VERSION"), &[], true);
    let commit = || {
        let mut command = Command::new("git");
        command
            .args(["-c", "user.name=cases", "-c", "user.email=cases@example.invalid"])
            .args(["commit", "-m", "work", "--", "work.log"])
            .current_dir(&tree.root)
            .stdin(Stdio::null())
            .env_clear()
            .envs(crate::common::profile_env())
            .env(common::LANG_ENV, common::LANG_JA)
            .envs(mise.env.iter().map(|(key, value)| (key, value)));
        command.output().unwrap()
    };
    add(&tree.root, "work.log", &line());
    let done = commit();
    let out = said(&done);
    assert!(!done.status.success(), "{out}");
    assert!(out.contains("work.log の 1 行目: named-value"), "{out}");
    assert!(
        !out.contains(&value()) && !logs(&tree.root.join("log")).contains(&value()),
        "{out}"
    );
    add(&tree.root, "work.log", "done\n");
    let done = commit();
    assert!(done.status.success(), "{}", said(&done));
}

// The loader of the settings warns about what it cannot read. None of it may quote the file.
#[test]
fn broken_settings_print_no_value() {
    let scratch = Scratch::new("keys-settings");
    for (name, settings) in [
        ("toml", format!("[git.pre_commit]\napi_key = {}\n", value())),
        ("unclosed", format!("[git.pre_commit]\napi_key = \"{}\n", value())),
        ("bool", format!("[git.pre_commit]\nkey_check = \"{}\"\n", value())),
        ("list", format!("[git.pre_commit]\nkey_check_allow = \"{}\"\n", value())),
        (
            "entry",
            format!("[git.pre_commit]\nkey_check_allow = [\"{}\"]\n", value()),
        ),
    ] {
        let repo = fixture(&scratch, name, PLAIN);
        add(&repo, CONFIG, &settings);
        for args in [&[][..], &["--json"][..], &["--plan"][..]] {
            let out = said(&run_env(&repo, args, &[]));
            assert!(!out.contains(&value()), "{name}: {out}");
        }
        assert!(!logs(&repo.join("log")).contains(&value()), "{name}");
    }
}
