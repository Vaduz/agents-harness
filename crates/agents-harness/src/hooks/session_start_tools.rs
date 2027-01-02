//! At the start of a session, installs the enabled linter tools that are not in mise, and raises the harness to the
//! latest Release (SessionStart →
//! src/agents_harness/docs/languages.md#ツールのインストール).
//!
//! A SessionStart hook (matcher: startup|resume). It is kept separate from
//! `crates/agents-harness/src/hooks/session_start.rs` because the waiting time differs by orders of magnitude. That one
//! is a hook that is expected to finish in 15 seconds, while an installation can take minutes.
//!
//! What it installs is `mise install <tool> …`, naming only the linter tools that the decision found enabled. A bare
//! `mise install` is not used (it would also install the tools written in the project's `.config/mise.toml`). No
//! version is passed. The version is decided by the declaration side (the harness's mise settings, and the project's
//! settings when it overrides them), and adding `@<version>` here would trample the project-side override.
//!
//! Whether to install is decided only by whether the tool is in mise. If being on PATH counted as "sufficient", a
//! version preinstalled on the machine would run as it is and the declared version would not be used
//! (→ src/agents_harness/docs/languages.md#拡張子ごとの-linter).
//!
//! There are three conditions under which it does nothing: `[linters] install = false`, mise is not on PATH, and all
//! the enabled tools are already in mise. The last one does not start an installation, so the second and later session
//! starts do not wait.
//!
//! It does not block. For the installation it returns only one line for humans and puts nothing in the model's context (there
//! is no point in putting the installer's output at the start of every session). The exception is a cloud session, whose
//! person does not watch it: what the start could not prepare (a tool, the command of `[node] install`, a row of the phase)
//! also goes into the context, one line each and with the command to run by hand where there is one. A start that goes
//! well adds nothing (→ docs/decisions/hooks.md#クラウドのセッションの開始で準備できなかった分はエージェントにも伝える).
//!
//! In a cloud session (`CLAUDE_CODE_REMOTE=true`) api.github.com answers only for the attached repositories, so the tools the
//! harness declares are installed through mise's versions host (`languages::tools::install`). The bootstrap also passes the
//! seconds it spent, which come off the budget of this hook, and the marks that `session-start` and `session-start-remote`
//! could not reach the harness in a new container: this hook then runs `[node] install` for the second within what is left, and
//! gives the context of the first as its own (→
//! docs/decisions/hooks.md#クラウドの新しいコンテナで-session-start-が始められなかった分は-session-start-tools-が出す).
//!
//! The coverage tools of the languages that are present (cargo-llvm-cov, and the llvm-tools component of the toolchain that the
//! clone uses; `[coverage] install`) are installed in the same way (→
//! src/agents_harness/docs/code-checks.md#カバレッジのツールと実行). The component is added with rustup, so it changes the toolchain.
//!
//! One more thing: it raises the harness to the latest Release (the user's decision; →
//! docs/decisions/sync.md#バージョンはセッションの開始時に最新の-release-へ自動でバージョンアップし届いたファイルだけを-commit-する).
//! This is done before installing linters (so that the tools are installed by the declaration of the raised version).
//! When there is a new Release and the files the harness touches are clean, it raises with `harness sync --to <latest>` and commits
//! with only the changed files named explicitly (no push). The decision and the way of raising are in one place,
//! `auto_update` in `crates/agents-harness/src/agents/sync/auto/update.rs`. When it raised and when it did not (off, dirty, in
//! the middle of a git operation), the steps for restart and sync --to are also put into the model's context (because
//! they are what that session does next).
//!
//! In a clone that chose Sudachi for the document search, it also installs the dictionary (→
//! docs/decisions/search.md#辞書は-sudachi-を選んだリポジトリでだけ-mise-の指定の形で入れる).
//!
//! Yet another thing: in a new clone, it points the git hook location (core.hooksPath) to the tracked location (the
//! user's decision). A clone does not carry core.hooksPath, so unless someone writes it, the pre-commit check does
//! not run. The decision on whether it may be pointed is in one place, `crates/agents-harness/src/githooks.rs`, and it
//! writes only when the same conditions as sync are met. It prints one line for humans only when it wrote. When it
//! does not write, it stays silent (the reason and the steps are given by doctor check C12; printing them at the start
//! of every session would get them skipped over).
//!
//! The pointing is done at the very beginning of this hook, before the automatic raise (→
//! docs/decisions/hooks.md#corehookspath-は導入後の-session-start-tools-が書く).
//! This hook starts after bootstrap has installed mise and the pinned version, and its timeout is long enough to wait for an
//! installation, so it can point even in the first session where an installation is needed. Before that change,
//! `crates/agents-harness/src/hooks/session_start.rs` did the pointing, and when the installation exceeded its short
//! timeout it was cut off, and on a machine without mise it did not even start (bootstrap installs mise only in this
//! hook and in the CLI), so the pointing did not happen until the second session. Among the hooks, only this hook does
//! the pointing (with two, they would run git config at the same time and one would fail on `.git/config.lock`, or the
//! notice would appear on two lines). The sync of the automatic raise also points core.hooksPath, but if it has been
//! pointed beforehand, the decision is Set and it is not written twice. The commit of the automatic raise goes through
//! the hook that was pointed to (the pre-commit check).
//!
//! In a session where this hook could not launch the harness (no mise or curl, no network, and so on), when the user
//! later gets the installation through, for example by installing mise, the installation command that guard lets
//! through (bootstrap's `install`) is passed to the harness's `install`, and the pointing is done by the same decision
//! (`githooks::ensure`) (→
//! docs/decisions/sync.md#bootstrap-の-install-も-harness-へ渡す).
//! Even in a session in the harness repository where it could not launch because there was no build, bootstrap's
//! `install`, which guard lets through, builds first and then passes to the harness's `install`, and the pointing is
//! done by the same decision.

use std::ffi::OsString;
use std::time::{Duration, Instant};

use super::util::{self, Advisory};
use crate::agents::sync::auto::update::auto_update;
use crate::phases::cli::execute::Level;
use crate::phases::cli::real::run_with;
use crate::phases::core::plan::Context;
use crate::phases::core::spec::Phase;
use crate::pin::mise::in_cloud_session;
use crate::{coverage, githooks, languages, msg, sudachi_dict};

/// Seconds allowed for the installation (shorter than the timeout of the wiring).
const INSTALL_TIMEOUT: u64 = 540;
/// Seconds allowed for the whole hook. The installation limit is shortened by the time already spent on the automatic
/// raise.
const HOOK_BUDGET: u64 = 570;
/// Minimum seconds kept for the installation.
const INSTALL_FLOOR: u64 = 30;
/// The seconds the bootstrap spent before it launched this hook or `session-start-remote` (set in a cloud session only, where it
/// installs mise and the declared tools and builds). They count against the timeout of the hook, so they are taken off its budget.
const BOOTSTRAP_SECONDS_ENV: &str = "AGENTS_HARNESS_BOOTSTRAP_SECONDS";
/// The start of the paths of the marks that a hook has not reached the harness; the name of the hook ends the path. The
/// bootstrap holds it, and sets it only in a cloud session whose harness was not there at the start (so that a mark a cached
/// container keeps is not read as one of this start).
const MISSED_ENV: &str = "AGENTS_HARNESS_MISSED";

/// The seconds left of `HOOK_BUDGET` after the ones the bootstrap says it spent. `session-start-remote`, which has the same
/// timeout in the wiring, takes its limit from here too.
fn budget_after(spent: Option<&str>) -> u64 {
    HOOK_BUDGET.saturating_sub(spent.and_then(|text| text.parse().ok()).unwrap_or(0))
}

/// Removes the mark of `hook` and says whether it was there.
fn take_mark(marks: Option<&OsString>, hook: &str) -> bool {
    marks.filter(|start| !start.is_empty()).is_some_and(|start| {
        let mut path = start.clone();
        path.push(hook);
        std::fs::remove_file(path).is_ok()
    })
}

/// The seconds this hook or `session-start-remote` has for its work, after what the bootstrap spent.
pub(super) fn hook_budget() -> u64 {
    budget_after(std::env::var(BOOTSTRAP_SECONDS_ENV).ok().as_deref())
}

pub fn main() -> i32 {
    let advisory = Advisory::load();
    let payload = util::read_payload();
    let Some(root) = util::repo_root(&payload) else {
        return 0;
    };
    let started = Instant::now();
    let total = hook_budget();
    let pointed = githooks::ensure(&root);
    // The automatic raise (the sync that raises, and the commit including the pre-commit check) is finished within the
    // budget that leaves the minimum for the installation (→
    // docs/decisions/sync.md#自動のバージョンアップの-commit-の上限は-hook-の予算の残りにし停止した理由を記録する).
    let deadline = started + Duration::from_secs(total.saturating_sub(INSTALL_FLOOR));
    let (mut context, updated) = auto_update(&root, deadline);
    let mut messages: Vec<String> = [pointed, updated]
        .into_iter()
        .filter(|message| !message.is_empty())
        .collect();
    // What the start could not prepare. Each is also in `messages`, for the person; in a cloud session the agent gets these too.
    let mut failures: Vec<String> = Vec::new();
    if languages::linters::install_enabled() {
        // What needs reinstalling is "a tool not in mise". Even if it is on PATH, it is installed unless it is the
        // declared version.
        let active: Vec<String> = languages::linters::active(&root)
            .into_iter()
            .map(str::to_string)
            .collect();
        let missing = languages::tools::missing_tools(&root, &active);
        if !missing.is_empty() {
            let spent = started.elapsed().as_secs();
            let budget = INSTALL_FLOOR.max(INSTALL_TIMEOUT.min(total.saturating_sub(spent)));
            let (ok, message) = languages::tools::install(&root, &missing, budget);
            if !message.is_empty() {
                if !ok {
                    failures.push(message.clone());
                }
                messages.push(message);
            }
        }
    }
    if languages::coverage::install_enabled() {
        // The tools of the languages that are present (→ src/agents_harness/docs/code-checks.md#カバレッジのツールと実行). What is
        // already there is not installed again, so the second and later session starts do not wait for an installation.
        for spec in languages::coverage::active(&root) {
            let spent = started.elapsed().as_secs();
            let budget = INSTALL_FLOOR.max(INSTALL_TIMEOUT.min(total.saturating_sub(spent)));
            for line in coverage::measure::install(&root, spec, budget) {
                note(line, &mut messages, &mut failures);
            }
        }
    }
    // In a new cloud container `session-start-remote` ran before the harness could be launched: do its part, now that the tools are
    // there, within what is left of the budget.
    let marks = std::env::var_os(MISSED_ENV);
    if take_mark(marks.as_ref(), "session-start-remote") {
        let left = total.saturating_sub(started.elapsed().as_secs());
        let line = super::session_start_remote::install_within(&root, left);
        if !line.is_empty() {
            note(Err(line), &mut messages, &mut failures);
        }
    }
    // The dictionary of the document search, where the clone chose Sudachi. It has its own short limit, so that a slow
    // download does not use up the phase's budget.
    if let Some(line) = sudachi_dict::at_session_start(&root, total.saturating_sub(started.elapsed().as_secs())) {
        note(line, &mut messages, &mut failures);
    }
    let (warnings, not_run) = session_phase(&root, total.saturating_sub(started.elapsed().as_secs()));
    messages.extend(warnings);
    failures.extend(not_run);
    // The same for `session-start`: say what it would have said, ahead of the rest.
    if take_mark(marks.as_ref(), "session-start") {
        let (missed, for_person) = super::session_start::at_start(&advisory, &root, &payload);
        context = lines([missed, context]);
        if !for_person.is_empty() {
            messages.push(for_person);
        }
    }
    if in_cloud_session() {
        context = lines(std::iter::once(context).chain(failures));
    }
    if context.is_empty() && messages.is_empty() {
        return 0;
    }
    util::finish(util::emit("SessionStart", &context, &messages.join("\n"), ""))
}

/// The parts that say something, one after another.
fn lines(parts: impl IntoIterator<Item = String>) -> String {
    parts
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Keeps the line of one preparation for the person, and a failed one also for `failures`.
fn note(line: Result<String, String>, messages: &mut Vec<String>, failures: &mut Vec<String>) {
    if let Err(failed) = &line {
        failures.push(failed.clone());
    }
    messages.push(line.unwrap_or_else(|failed| failed));
}

/// The `session_start` phase, last, within what is left of the budget of the hook: the commands the settings at HEAD of this clone name, run in this clone. What is returned is the warnings only (a command that fails, a
/// session beside this one, a mistake in the settings); a start that goes well says nothing (→ docs/decisions/phases.md#決まった時点フェーズに回すコマンドを設定に書き確認なしで回す). They come twice:
/// whole for the person, and for the agent the first line of each, without the output, and with the command of a row that
/// failed.
fn session_phase(root: &std::path::Path, budget_seconds: u64) -> (Vec<String>, Vec<String>) {
    let context = Context {
        phase: Phase::SessionStart,
        clone: root.to_path_buf(),
        settings_root: root.to_path_buf(),
        worker: None,
        issue: None,
        budget_seconds: Some(budget_seconds),
    };
    let mut warnings = Vec::new();
    let mut short: Vec<String> = Vec::new();
    run_with(&context, false, &mut |level, text| match level {
        Level::Info => {}
        Level::Warn => {
            short.push(text.lines().next().unwrap_or_default().to_string());
            warnings.push(text);
        }
        Level::ByHand => {
            if let Some(failed) = short.last_mut() {
                *failed = msg!(
                    "session_start_tools.by_hand",
                    "{failed}。手動で実行する: {command}",
                    failed = failed,
                    command = text
                );
            }
        }
    });
    (warnings, short)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_of_the_bootstrap_is_taken_off_the_budget() {
        // Passing examples: the seconds are subtracted, and never go below zero.
        assert_eq!(budget_after(Some("140")), HOOK_BUDGET - 140);
        assert_eq!(budget_after(Some("9999")), 0);
        // Failing examples: unset and unreadable values take nothing off.
        assert_eq!(budget_after(None), HOOK_BUDGET);
        assert_eq!(budget_after(Some("-1")), HOOK_BUDGET);
    }

    #[test]
    fn a_mark_is_taken_once_for_its_hook() {
        let base = crate::tempdir::TempDir::new("missed").expect("scratch");
        let start = base.path.join("missed-").into_os_string();
        std::fs::write(base.path.join("missed-session-start"), "").expect("mark");
        // Failing examples: no start of a path, an empty one, and the mark of another hook.
        assert!(!take_mark(None, "session-start"));
        assert!(!take_mark(Some(&OsString::new()), "session-start"));
        assert!(!take_mark(Some(&start), "session-start-remote"));
        // Passing example: its own mark, once.
        assert!(take_mark(Some(&start), "session-start"));
        assert!(!take_mark(Some(&start), "session-start"));
    }

    // Passing example: the budget stays under the timeout of both wirings, since a hook the host cuts off tells nothing.
    // Failing example: a wiring that names neither hook would leave nothing to compare.
    #[test]
    fn the_budget_ends_before_the_host_cuts_a_start_hook_off() {
        let wiring = crate::data::text("wiring/claude-settings.json").expect("the bundled wiring");
        let wiring: serde_json::Value = serde_json::from_str(wiring).expect("json");
        for name in ["session-start-tools", "session-start-remote"] {
            let timeout = wiring["hooks"]["SessionStart"]
                .as_array()
                .into_iter()
                .flatten()
                .flat_map(|block| block["hooks"].as_array().into_iter().flatten())
                .find(|hook| {
                    hook["command"]
                        .as_str()
                        .is_some_and(|line| line.ends_with(&format!(" {name}")))
                })
                .and_then(|hook| hook["timeout"].as_u64());
            assert!(
                timeout.is_some_and(|timeout| HOOK_BUDGET + 30 <= timeout),
                "{name}: {timeout:?}"
            );
        }
    }

    // The bootstrap writes the names of the two variables; this fails when the two sides differ.
    #[test]
    fn the_bootstrap_sets_the_variables_this_hook_reads() {
        let bootstrap = crate::data::text("bin/bootstrap").expect("the bundled bootstrap");
        for name in [BOOTSTRAP_SECONDS_ENV, MISSED_ENV] {
            assert!(
                bootstrap.contains(&format!("{name}=")),
                "the bootstrap does not set {name}"
            );
        }
    }
}
