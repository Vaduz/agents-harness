//! Decision tables for the automatic update at session start
//! (→ docs/decisions/sync.md#バージョンはセッションの開始時に最新の-release-へ自動でバージョンアップし届いたファイルだけを-commit-する). Each table holds failing and
//! passing examples in pairs
//! (→ src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ).
//!
//! The built executable is launched as `hook session-start-tools` from the clone root, in the environment of a closed
//! mise (`ClosedMise` in common), and is given a payload (cwd) on standard input. The tests look at the JSON the hook
//! prints (additionalContext for the model and systemMessage for the person), the pins in conf.d, HEAD and the contents
//! of the commit, and whether the working tree is dirty. The clone is delivered with the sync of the built executable,
//! committed, and given a git identity. The built binary is placed in the locations (v0.0.1 to v0.0.5), and the
//! latest version is simulated with the wrapper mise (`fake_latest`). Installing linters is turned off in the settings
//! (that is another job of this hook, and a closed mise cannot install them). On a machine without mise, each group
//! prints one line and is skipped.
//!
//! How the update is launched and compared:
//! - The update `sync --to <latest>` is launched with the executable that is running now (the top of
//!   src/agents/sync/auto.rs). The executable in the location is the built binary under its own path (`ClosedMise::install`), which differs
//!   from the executable running now, so `sync --to` is handed off to the sync of that location.
//! - The delivered bootstrap is not used. For that reason core.hooksPath of the clone points not to the delivered
//!   githooks but to a location outside the clone (a pre-commit that records that it was called). The failing example
//!   for the pre-commit check makes this pre-commit fail (the group of commits that go through the delivered bootstrap
//!   is in tests/harness_only.rs).
//! - The notice is compared as a whole text, not by whether it contains a fixed word.

mod common;

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use common::{CONF_D, ClosedMise, DerivedTree, bin, fake_bin, text, write};
use serde_json::{Value, json};

/// Settings with linter installation turned off, the repository language set to ja, and the push flow (the only flow that upgrades at session start). The language is written so that
/// the comparison of commit messages and delivered documents does not depend on the code's default language (it became en in v2.0.0).
const UPDATE_CONFIG: &str =
    "[linters]\ninstall = false\n\n[language]\nrepository = \"ja\"\n\n[tasks]\nflow = \"push\"\n";
/// Settings with the repository language set to en (otherwise the same as `UPDATE_CONFIG`).
const EN_CONFIG: &str = "[linters]\ninstall = false\n\n[language]\nrepository = \"en\"\n\n[tasks]\nflow = \"push\"\n";
const CONFIG: &str = ".config/agent-harness.toml";
const SETTINGS: &str = ".claude/settings.json";
const HARNESS_CARGO: &str = "[package]\nname = \"agents-harness\"\nversion = \"0.0.2\"\n";
/// Versions placed in the locations. The clone's pin is the first one.
const VERSIONS: [&str; 5] = ["v0.0.1", "v0.0.2", "v0.0.3", "v0.0.4", "v0.0.5"];
/// The head used when notifying without updating, and the manual steps (pin v0.0.1, latest v0.0.2).
const NEWER: &str = "ハーネスの新しい Release v0.0.2 がある（固定は v0.0.1）。";
const MANUAL: &str = "harness sync --to v0.0.2 でバージョンアップする";

fn skipped() {
    eprintln!("no mise, so the auto-upgrade set is not run");
}

/// The hook's answer (the notice to the model, the one line to the person, and standard output and standard error
/// output as they are).
struct Said {
    context: String,
    message: String,
    stdout: String,
    stderr: String,
}

/// A clone on which to try the automatic update (`<scratch>/tree`) and a closed mise. The clone is committed and has a
/// git identity, and core.hooksPath points to `<scratch>/githooks` outside the clone.
struct Update {
    mise: ClosedMise,
    root: PathBuf,
}

impl Update {
    /// A clone that is synced and delivered at pin v0.0.1 after writing the settings of `config`, with a README added
    /// and committed. The settings are written first because the language of the delivery follows the language in the
    /// settings (if written later, the update's sync would rewrite the delivered documents).
    fn new(label: &str, config: &str) -> Option<Update> {
        let mise = ClosedMise::new(label)?;
        for version in VERSIONS {
            mise.install(version);
        }
        // Place the location before delivering (the pin v0.0.1 differs from the version of the built executable, and a
        // plain sync passes only when the executable in the pinned version's location claims to be the version running
        // now).
        let root = {
            let tree = DerivedTree::build(&mise, VERSIONS[0]);
            write(&tree.root, CONFIG, config);
            let done = tree.run(None, &["sync"]);
            assert!(
                done.status.success(),
                "delivery failed: {}{}",
                text(&done.stdout),
                text(&done.stderr)
            );
            tree.root.clone()
        };
        write(&root, "README.md", "# probe\n");
        let update = Update { mise, root };
        update.pre_commit("exit 0");
        let hooks = update.hooks_dir().display().to_string();
        for args in [
            vec!["config", "user.name", "probe"],
            vec!["config", "user.email", "probe@example.invalid"],
            vec!["config", "commit.gpgsign", "false"],
            vec!["add", "--", "."],
            vec!["-c", "core.hooksPath=/dev/null", "commit", "-q", "-m", "組む"],
            // Redirect from the delivered githooks that sync pointed to, to the location outside the clone (the
            // delivered bootstrap is not launched).
            vec!["config", "core.hooksPath", hooks.as_str()],
        ] {
            common::git(&update.root, &args);
        }
        assert_eq!(update.status(), "", "the prepared clone is dirty");
        Some(update)
    }

    fn hooks_dir(&self) -> PathBuf {
        self.mise.scratch.path.join("githooks")
    }

    fn hook_log(&self) -> PathBuf {
        self.mise.scratch.path.join("pre-commit.log")
    }

    /// Place the pre-commit in the location that core.hooksPath points to. When called, it appends one line to the
    /// record and then continues with `body`.
    fn pre_commit(&self, body: &str) {
        fake_bin(
            &self.hooks_dir(),
            "pre-commit",
            &format!("echo called >> '{}'\n{body}", self.hook_log().display()),
        );
    }

    /// The number of times pre-commit was called.
    fn pre_commit_calls(&self) -> usize {
        fs::read_to_string(self.hook_log()).map_or(0, |log| log.lines().count())
    }

    /// Launch the session-start-tools hook from the clone root in the environment of a closed mise. The exit code is
    /// always 0. The display language is ja.
    fn hook(&self) -> Said {
        self.hook_in(common::LANG_JA)
    }

    /// `hook` with the display language (`AGENTS_HARNESS_LANG`) set to `display`.
    fn hook_in(&self, display: &str) -> Said {
        // Put the socket location of other sessions outside the clone (not counted).
        let runtime = self.mise.scratch.path.join("runtime");
        fs::create_dir_all(&runtime).expect("XDG_RUNTIME_DIR");
        let mut command = Command::new(bin());
        command
            .args(["hook", "session-start-tools"])
            .current_dir(&self.root)
            .env_clear()
            .envs(crate::common::profile_env())
            .env(common::LANG_ENV, display);
        // fake_latest changes PATH, so it is read again each time it is launched.
        for (key, value) in &self.mise.env {
            command.env(key, value);
        }
        command
            .env("XDG_RUNTIME_DIR", &runtime)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null");
        let payload = json!({"cwd": self.root.display().to_string()}).to_string();
        let done = common::output_with_input(&mut command, payload.as_bytes());
        let stdout = text(&done.stdout);
        let stderr = text(&done.stderr);
        assert_eq!(
            done.status.code(),
            Some(0),
            "the hook does not exit with 0: {stdout}{stderr}"
        );
        let body: Value = if stdout.trim().is_empty() {
            Value::Null
        } else {
            serde_json::from_str(&stdout)
                .unwrap_or_else(|err| panic!("cannot read the JSON of the hook ({err}): {stdout}"))
        };
        Said {
            context: body["hookSpecificOutput"]["additionalContext"]
                .as_str()
                .unwrap_or("")
                .to_string(),
            message: body["systemMessage"].as_str().unwrap_or("").to_string(),
            stdout,
            stderr,
        }
    }

    /// The output of git (with leading and trailing whitespace removed).
    fn git(&self, args: &[&str]) -> String {
        text(&common::git(&self.root, args).stdout).trim().to_string()
    }

    /// The non-empty lines of the output of git.
    fn lines(&self, args: &[&str]) -> Vec<String> {
        self.git(args)
            .lines()
            .filter(|line| !line.is_empty())
            .map(str::to_string)
            .collect()
    }

    /// `git status --porcelain -uall` as it is (leading whitespace is also significant, so it is not removed).
    fn status(&self) -> String {
        text(&common::git(&self.root, &["status", "--porcelain", "-uall"]).stdout)
    }

    fn head(&self) -> String {
        self.git(&["rev-parse", "HEAD"])
    }

    /// The pinned version in conf.d (the value of `"<tool>" = "<version>"`).
    fn pinned(&self) -> String {
        common::pinned_version_strict(&self.root)
    }
}

// --- Update and commit ---------------------------------------------------------------------------------------------

#[test]
fn updates_and_commits_only_the_harness_files() {
    let Some(mut update) = Update::new("auto-update", UPDATE_CONFIG) else {
        skipped();
        return;
    };
    // mise latest answers with the leading v removed. The pin, the commit message, and the notice are aligned to the
    // form of the tag name (with the v) (the group with an answer that has the v is "Three that
    // notify without updating" below).
    update.mise.fake_latest("0.0.2");
    // An uncommitted change outside the harness (README) does not stop the update and is not pulled into the commit
    // (the pair of "dirtiness of files the harness touches" below).
    write(&update.root, "README.md", "# ユーザの作業中の変更\n");
    let head = update.head();
    let said = update.hook();
    // Passing example: if a Release newer than the pin exists and the files the harness touches are clean, it updates
    // and commits.
    assert_eq!(
        update.pinned(),
        "v0.0.2",
        "does not upgrade to the new Release: {}{}",
        said.stdout,
        said.stderr
    );
    assert_ne!(update.head(), head, "upgraded but does not commit: {}", said.stdout);
    assert_eq!(
        update.git(&["log", "-1", "--format=%s"]),
        "chore: ハーネスを v0.0.2 にバージョンアップする（v0.0.1 から。セッションの開始時の自動のバージョンアップ）"
    );
    assert_eq!(
        update.lines(&["show", "--name-only", "--format=", "HEAD"]),
        vec![CONF_D.to_string()],
        "the upgrade commit is not only the changed file (conf.d)"
    );
    // README stays as an uncommitted change. No other dirtiness or staged changes remain.
    assert_eq!(
        update.status(),
        " M README.md\n",
        "uncommitted changes outside the harness were taken into the commit or removed, or something else was dirtied"
    );
    // The commit goes through the clone's git hook (the pre-commit check).
    assert_eq!(
        update.pre_commit_calls(),
        1,
        "the commit does not go through the git hook of the clone"
    );
    let sha = update.git(&["rev-parse", "--short", "HEAD"]);
    assert_eq!(
        said.context,
        format!(
            "ハーネスを v0.0.2 にバージョンアップして commit した（v0.0.1 から。commit {sha}。push はしていない）。\
             .agents/harness/bin/bootstrap restart --resume で再起動する。Organizer は全 Worker の再起動を確認する"
        ),
        "the notice to the model after the upgrade differs"
    );
    assert_eq!(
        said.message,
        format!(
            "ハーネスを v0.0.2 にバージョンアップして commit した（{sha}。push はしていない）。.agents/harness/bin/bootstrap restart --resume で再起動する"
        ),
        "the one line to the person after the upgrade differs"
    );
    // Failing example: if the pin equals the latest, it stays quiet.
    let head = update.head();
    let said = update.hook();
    assert_eq!(said.stdout, "", "notified although the pin equals the latest");
    assert_eq!(update.head(), head, "committed although the pin equals the latest");
    // Failing example: if the pin is newer than the latest (the latest looks old because of the age filter, or the tag
    // was updated to explicitly), it stays quiet without downgrading.
    update.mise.fake_latest("0.0.1");
    let said = update.hook();
    assert_eq!(said.stdout, "", "notified with a pin newer than the latest");
    assert_eq!(update.pinned(), "v0.0.2", "lowered a pin newer than the latest");
    assert_eq!(update.head(), head, "committed with a pin newer than the latest");
    assert_eq!(update.pre_commit_calls(), 1);
}

#[test]
fn bare_pin_is_rewritten_only_by_a_newer_release() {
    // A pin written in the form without v by the automatic update of the previous version (the form of 1.0.2). When
    // only the spelling differs for the same version, it is not rewritten, and the update to the next version aligns it
    // to the form of the tag name (with v).
    let Some(mut update) = Update::new("auto-update-bare", UPDATE_CONFIG) else {
        skipped();
        return;
    };
    write(&update.root, CONF_D, &common::pin_line("0.0.1"));
    for args in [
        vec!["add", "--", CONF_D],
        vec!["-c", "core.hooksPath=/dev/null", "commit", "-q", "-m", "v の無い固定"],
    ] {
        common::git(&update.root, &args);
    }
    // Passing example: if the latest is the same version as the pin, it stays quiet and does not rewrite even if the
    // spelling differs.
    update.mise.fake_latest("0.0.1");
    let head = update.head();
    let said = update.hook();
    assert_eq!(
        said.stdout, "",
        "notified for a pin of the same version that differs only in spelling"
    );
    assert_eq!(
        update.pinned(),
        "0.0.1",
        "rewrote a pin of the same version that differs only in spelling"
    );
    assert_eq!(update.head(), head);
    // Failing example: an update to a newer version is written with v. The target version in the commit message also
    // has v.
    update.mise.fake_latest("0.0.2");
    let said = update.hook();
    assert_eq!(update.pinned(), "v0.0.2", "{}{}", said.stdout, said.stderr);
    assert_eq!(
        update.git(&["log", "-1", "--format=%s"]),
        "chore: ハーネスを v0.0.2 にバージョンアップする（0.0.1 から。セッションの開始時の自動のバージョンアップ）"
    );
    assert_eq!(
        update.lines(&["show", "--name-only", "--format=", "HEAD"]),
        vec![CONF_D.to_string()]
    );
    assert_eq!(update.status(), "", "dirty or staged changes remain after the upgrade");
}

// --- Three that notify without updating ----------------------------------------------------------------------------
// The passing example that pairs with these is updates_and_commits_only_the_harness_files above (the same clone shape,
// and it updates when the setting is on, no git operation is in progress, and the files the harness touches are clean).

/// The common shape of the groups that notify without updating. After preparing the clone with `prepare`, it launches
/// the hook. It checks that the pin and HEAD do not move, that no commit is attempted, and that the reason for not
/// updating (`reason`) and the manual steps (sync --to) are notified to both the model and the person.
fn refuses(label: &str, config: &str, prepare: fn(&Update), reason: &str) {
    let Some(mut update) = Update::new(label, config) else {
        skipped();
        return;
    };
    update.mise.fake_latest("v0.0.2");
    prepare(&update);
    let head = update.head();
    let said = update.hook();
    assert_eq!(
        update.pinned(),
        "v0.0.1",
        "{label}: upgraded: {}{}",
        said.stdout,
        said.stderr
    );
    assert_eq!(update.head(), head, "{label}: committed");
    assert_eq!(update.pre_commit_calls(), 0, "{label}: attempted a commit");
    assert_eq!(
        said.context,
        format!("{NEWER}{reason}{MANUAL}"),
        "{label}: does not report the reason for not upgrading and sync --to"
    );
    assert_eq!(
        said.message, said.context,
        "{label}: the line to the person differs from the notice to the model"
    );
}

#[test]
fn refuses_when_a_harness_file_is_dirty() {
    refuses(
        "auto-update-dirty",
        UPDATE_CONFIG,
        |update| {
            let mut body = fs::read_to_string(update.root.join(SETTINGS)).expect("settings.json");
            body.push('\n');
            write(&update.root, SETTINGS, &body);
        },
        "ハーネスが触るファイルに commit していない変更がある（.claude/settings.json）ので、バージョンアップしない。片付けてから ",
    );
}

#[test]
fn refuses_during_a_merge() {
    refuses(
        "auto-update-merge",
        UPDATE_CONFIG,
        |update| {
            let git_dir = update.root.join(update.git(&["rev-parse", "--git-dir"]));
            fs::write(git_dir.join("MERGE_HEAD"), format!("{}\n", "0".repeat(40))).expect("MERGE_HEAD");
        },
        "git の操作の途中（MERGE_HEAD）なのでバージョンアップしない。終えてから ",
    );
}

#[test]
fn refuses_when_auto_update_is_off() {
    refuses(
        "auto-update-off",
        &format!("{UPDATE_CONFIG}[harness]\nauto_update = false\n"),
        |_update| {},
        "[harness] auto_update = false なので自動ではバージョンアップしない。",
    );
}

#[test]
fn pr_flow_only_tells_and_leaves_the_clone_as_it_is() {
    // The default flow (no [tasks] flow written). The push flow of the same fixture upgrades (`updates_and_commits_only_the_harness_files`).
    let Some(mut update) = Update::new(
        "auto-update-pr",
        "[linters]\ninstall = false\n\n[language]\nrepository = \"ja\"\n",
    ) else {
        skipped();
        return;
    };
    update.mise.fake_latest("v0.0.2");
    for branch in [None, Some("issue-1")] {
        if let Some(branch) = branch {
            common::git(&update.root, &["checkout", "-q", "-b", branch]);
        }
        let head = update.head();
        let said = update.hook();
        assert_eq!(update.pinned(), "v0.0.1", "{}{}", said.stdout, said.stderr);
        assert_eq!(update.head(), head, "committed in the PR flow");
        assert_eq!(
            update.status(),
            "",
            "wrote to the working tree or the stage in the PR flow"
        );
        assert_eq!(update.pre_commit_calls(), 0);
        assert!(
            said.context
                .starts_with(&format!("{NEWER}PR の形（設定 [tasks] flow）では")),
            "{}",
            said.context
        );
        assert_eq!(said.message, said.context);
    }
}

// --- Update of a clone that writes the language -------------------------------------------------------

#[test]
fn updates_keep_the_written_language() {
    // A clone with repository = "ja" written in the settings updates to v2.0.0 and commits, and the language of the
    // delivered documents stays ja.
    let Some(mut update) = Update::new("auto-update-language-ja", UPDATE_CONFIG) else {
        skipped();
        return;
    };
    update.mise.fake_latest("v2.0.0");
    update.mise.install("v2.0.0");
    let said = update.hook();
    assert_eq!(
        update.pinned(),
        "v2.0.0",
        "does not upgrade: {}{}",
        said.stdout,
        said.stderr
    );
    assert!(
        said.context
            .starts_with("ハーネスを v2.0.0 にバージョンアップして commit した（v0.0.1 から。"),
        "{}",
        said.context
    );
    let record = fs::read_to_string(update.root.join(".agents/harness/harness-pin.toml")).expect("record");
    assert!(record.contains("language = \"ja\""), "{record}");
}

// --- Two that stay quiet -------------------------------------------------------------------------------------------
// The passing example that pairs with these is likewise updates_and_commits_only_the_harness_files (the latest is
// known, and a derived repository updates).

/// The common shape of the groups that stay quiet. After setting the latest to `latest` (empty means unknown) and
/// preparing the clone with `prepare`, it launches the hook. It checks that nothing is printed and that the pin and HEAD
/// do not move.
fn stays_quiet(label: &str, latest: &str, prepare: fn(&Update)) {
    let Some(mut update) = Update::new(label, UPDATE_CONFIG) else {
        skipped();
        return;
    };
    update.mise.fake_latest(latest);
    prepare(&update);
    let head = update.head();
    let said = update.hook();
    assert_eq!(said.stdout, "", "{label}: notified: {}", said.stderr);
    assert_eq!(update.pinned(), "v0.0.1", "{label}: upgraded");
    assert_eq!(update.head(), head, "{label}: committed");
    assert_eq!(update.pre_commit_calls(), 0, "{label}: attempted a commit");
}

#[test]
fn stays_quiet_when_the_latest_is_unknown() {
    stays_quiet("auto-update-unknown", "", |_update| {});
}

#[test]
fn stays_quiet_when_the_latest_is_a_prerelease() {
    // A prerelease version cannot be used for pinning, so it does not update even if the latest is a prerelease. The pair that updates with a latest that is not a prerelease is
    // `updates_and_commits_only_the_harness_files`.
    stays_quiet("auto-update-prerelease", "v1.0.0-rc.1", |_update| {});
}

#[test]
fn stays_quiet_in_the_harness_repo() {
    stays_quiet("auto-update-harness", "v0.0.2", |update| {
        write(&update.root, common::HARNESS_MARKER, HARNESS_CARGO);
    });
}

// --- Cannot commit -------------------------------------------------------------------------------------------------

#[test]
fn failed_commit_puts_the_update_back() {
    let Some(mut update) = Update::new("auto-update-commit", UPDATE_CONFIG) else {
        skipped();
        return;
    };
    // Failing example: if the pre-commit check fails, the whole upgrade (everything the real `sync --to` wrote and staged) is put back,
    // the clone is as it was before the session started (nothing is staged, and the working tree is clean, so `git pull` is not stopped), and
    // it notifies (the passing example that pairs with this is updates_and_commits_only_the_harness_files, where the check passes and it
    // commits).
    update.pre_commit("echo 検査が落ちた >&2\nexit 1");
    update.mise.fake_latest("v0.0.3");
    let head = update.head();
    assert_eq!(update.status(), "", "precondition: the clone is clean before the start");
    // An origin that another clone has pushed a commit to after this clone was made (the commit the Worker takes in at the start of work).
    let origin = update.mise.scratch.path.join("origin.git");
    let other = update.mise.scratch.path.join("other");
    let (origin_text, other_text) = (origin.display().to_string(), other.display().to_string());
    let branch = update.git(&["branch", "--show-current"]);
    common::git(&update.root, &["clone", "-q", "--bare", ".", origin_text.as_str()]);
    common::git(&update.root, &["remote", "add", "origin", origin_text.as_str()]);
    common::git(&update.root, &["fetch", "-q", "origin"]);
    common::git(&update.root, &["branch", "-u", &format!("origin/{branch}")]);
    common::git(
        &update.root,
        &["clone", "-q", origin_text.as_str(), other_text.as_str()],
    );
    write(&other, "README.md", "# 別の clone が push した\n");
    for args in [
        vec!["add", "--", "README.md"],
        vec![
            "-c",
            "user.name=other",
            "-c",
            "user.email=other@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=/dev/null",
            "commit",
            "-q",
            "-m",
            "別の clone の commit",
            "--",
            "README.md",
        ],
        vec!["push", "-q", "origin", "HEAD"],
    ] {
        common::git(&other, &args);
    }
    let said = update.hook();
    assert_eq!(update.head(), head, "committed although the pre-commit check failed");
    assert_eq!(
        update.pinned(),
        "v0.0.1",
        "not put back: {}{}",
        said.stdout,
        said.stderr
    );
    assert_eq!(
        update.status(),
        "",
        "staged or working tree changes remain after putting back (they stop git pull)"
    );
    assert_eq!(
        update.pre_commit_calls(),
        1,
        "the commit does not go through the git hook of the clone"
    );
    assert_eq!(
        said.context,
        "ハーネスを v0.0.3 に自動でバージョンアップしようとした（v0.0.1 から）が、commit できなかった（検査が落ちた）ため、バージョンアップした変更はステージごと戻した。clone はバージョンアップの前の状態で、git pull を妨げない（理由の全文は .git/agents-harness-auto-update.log）。同じバージョンは次のセッションの開始では試さず、知らせるだけにする（新しい Release が出たら、また試す）。手動でバージョンアップするときは、harness sync --to v0.0.3 を実行し、「次にすること」が template apply を挙げていたら実行してから commit する。commit 前のチェックが失敗するときは、表示された内容を直す",
        "does not report that the commit failed and that the change was put back"
    );
    assert_eq!(said.message, said.context);
    // The reason stays in the record in the git-dir (marked as put back), and the working tree is not dirtied.
    let record = update.root.join(".git/agents-harness-auto-update.log");
    assert!(
        fs::read_to_string(&record)
            .is_ok_and(|text| text.contains("\n戻した: はい\n") && text.ends_with("出力:\n検査が落ちた\n")),
        "no record of why the commit failed"
    );
    // The next session with the same version tells and does not raise: the check before the commit is not run again, and the clone stays clean.
    let said = update.hook();
    assert!(
        said.context.starts_with(
            "ハーネスの新しい Release v0.0.3 がある（固定は v0.0.1）。前の自動のバージョンアップ（v0.0.1 → v0.0.3。"
        ) && said
            .context
            .contains("同じバージョンは自動では試さない（新しい Release が出たら、また試す。"),
        "{}",
        said.context
    );
    assert_eq!(said.message, said.context);
    assert_eq!(update.pre_commit_calls(), 1, "attempted a commit with the same version");
    assert_eq!(update.status(), "");
    // `git pull --ff-only` (what the Worker runs at the start of work) goes through: nothing staged and nothing dirty is left to stop it.
    common::git(&update.root, &["pull", "-q", "--ff-only"]);
    assert_ne!(update.head(), head, "could not pull in the commit of origin");
    let head = update.head();
    // A newer Release is tried again (and fails again here, so the record is for the newer one).
    update.mise.fake_latest("v0.0.4");
    let said = update.hook();
    assert_eq!(
        update.pre_commit_calls(),
        2,
        "did not try the new Release: {}",
        said.context
    );
    assert!(
        said.context
            .starts_with("ハーネスを v0.0.4 に自動でバージョンアップしようとした（v0.0.1 から）が、"),
        "{}",
        said.context
    );
    assert_eq!(update.status(), "");
    // With the check passing, the same newer version is not tried because of the record; a new Release that passes commits and
    // deletes the record.
    update.pre_commit("exit 0");
    update.mise.fake_latest("v0.0.5");
    let said = update.hook();
    assert_ne!(
        update.head(),
        head,
        "did not commit with a passing check: {}",
        said.context
    );
    assert!(!record.exists(), "the record remains although the commit succeeded");
}

// --- Language of text left in the repository -------------------------------------------------

#[test]
fn repository_texts_follow_the_repository_language() {
    // A clone whose settings language is en. The display language (environment) is ja. The commit message and the note
    // at the head of the record are in the settings language (English), and the notice is in the display language
    // (Japanese). The field names in the record do not change with the language, so the next session with display
    // language ja can read that record. The group for a clone whose settings language is ja is
    // updates_and_commits_only_the_harness_files above and failed_commit_puts_the_update_back.
    let Some(mut update) = Update::new("auto-update-en", EN_CONFIG) else {
        skipped();
        return;
    };
    update.mise.fake_latest("0.0.2");
    let said = update.hook();
    assert_eq!(update.pinned(), "v0.0.2", "{}{}", said.stdout, said.stderr);
    assert_eq!(
        update.git(&["log", "-1", "--format=%s"]),
        "chore: update the harness to v0.0.2 (from v0.0.1; automatic update at session start)",
        "in a clone whose settings language is en, the commit message is not in English"
    );
    let sha = update.git(&["rev-parse", "--short", "HEAD"]);
    assert_eq!(
        said.message,
        format!(
            "ハーネスを v0.0.2 にバージョンアップして commit した（{sha}。push はしていない）。.agents/harness/bin/bootstrap restart --resume で再起動する"
        ),
        "the notice is not in the display language (ja)"
    );
    // A record of a failed commit (the upgrade is put back): the note at the head is in English, and the field names stay in Japanese.
    update.pre_commit("echo 検査が落ちた >&2\nexit 1");
    update.mise.fake_latest("v0.0.3");
    let said = update.hook();
    assert_eq!(
        update.pinned(),
        "v0.0.2",
        "not put back: {}{}",
        said.stdout,
        said.stderr
    );
    let record = fs::read_to_string(update.root.join(".git/agents-harness-auto-update.log")).expect("record");
    assert!(
        record.starts_with(
            "# Record of an automatic harness update that ended without a commit. Written by the \
             automatic update at session start;\n# without the 「戻した」 (reverted) line, removed at the start of the next session once the paths below are \
             clean; with it (the upgrade was put back), kept until a commit is made, so that the same version is not tried again.\n時刻: "
        ) && record.contains(&format!(
            "\nバージョンアップ: v0.0.2 → v0.0.3\n理由: commit できなかった（検査が落ちた）\n戻した: はい\nパス:\n  {CONF_D}\n出力:\n"
        )) && record.ends_with("出力:\n検査が落ちた\n"),
        "{record}"
    );
    // The next session (display language ja) reads the record with the English note at the head and tells without raising.
    let said = update.hook();
    assert!(
        said.context.starts_with(
            "ハーネスの新しい Release v0.0.3 がある（固定は v0.0.2）。前の自動のバージョンアップ（v0.0.2 → v0.0.3。"
        ) && said
            .context
            .contains("）が commit できなかった（検査が落ちた）ため、変更を戻してある。"),
        "{}",
        said.context
    );
}

#[test]
fn display_language_does_not_change_the_commit_message() {
    // The failing-example side: for a clone whose settings language is ja, even if the display language (environment) is
    // set to en, the commit message stays in Japanese (it does not change with the environment). The pair is
    // repository_texts_follow_the_repository_language, where the settings are en and the display is ja, giving English.
    let Some(mut update) = Update::new("auto-update-ja-env-en", UPDATE_CONFIG) else {
        skipped();
        return;
    };
    update.mise.fake_latest("0.0.2");
    let said = update.hook_in("en");
    assert_eq!(update.pinned(), "v0.0.2", "{}{}", said.stdout, said.stderr);
    assert_eq!(
        update.git(&["log", "-1", "--format=%s"]),
        "chore: ハーネスを v0.0.2 にバージョンアップする（v0.0.1 から。セッションの開始時の自動のバージョンアップ）",
        "the commit message changed with the display language"
    );
}
