//! The automatic upgrade at session start (`auto_update()` and its parts → docs/distribution.md#バージョンアップ, "the
//! automatic upgrade to the latest"; → docs/decisions/sync.md#バージョンはセッションの開始時に最新の-release-へ自動でバージョンアップし届いたファイルだけを-commit-する).
//!
//! The user's decision (2026-09-30): always use the latest version. The session-start-tools hook launches this. If
//! there is a new Release and the files the harness touches are clean, it upgrades with `sync --to <latest>` and
//! commits only the files that changed, naming them explicitly (it does not push). The user's decision of 2026-12-07 limits this to the push flow:
//! in the PR flow no clone upgrades at session start, and the Organizer brings a new Release in through a PR (→
//! docs/decisions/sync.md#pr-の形ではセッションの開始時に自動ではバージョンアップせずorganizer-が-pr-で取り込む).
//!
//! `update` (the part after deciding to upgrade) is the stages of `Upgrade` in order, and the stage that returns a
//! notice ends the upgrade with it: `refusal_before_files` (off, git operation in progress) →
//! `refusal_dirty` → `refusal_sync` (the upgrading sync) → `stage` (`git add`) → `commit` → `committed` (delete the
//! record, notice of the success). A failure of `stage` and `commit` goes through `commit_failed` (the record in the
//! git-dir and the notice).
//!
//! The upgrading `sync --to <latest>` is launched with the executable that is running now, not with the clone's
//! bootstrap (`githooks::ENTRY`). Even without going through the delivered bootstrap, `sync --to` hands over to the
//! executable in the location of the latest version, so the result is the same (also when the executable running now is
//! not the one in the location of the pinned version; the Organizer and the owner of sync confirmed this).
//!
//! The children (a caller names a child itself: `auto::update::auto_update`):
//! - `touched`: the git state the decision reads (an operation in progress) and the paths the harness touches.
//! - `record`: the record of why a commit could not be made (inside the git-dir), and the notice from the previous session.
//! - `stop`: the time limits, and launching the upgrading sync within them.
//! - `locks`: deleting the locks that a commit stopped with SIGKILL left.
//! - `origin`: the pin that origin holds (an upgrade does not go on when it is newer than the pin of this clone).
//! - `flow`: which flow upgrades, and the notices of the flow that does not.
//! - `update`: the decision to upgrade, and the stages of `Upgrade` before the commit (`refusal_*`).
//! - `commit`: the stages of `Upgrade` that make the commit (`stage`, `commit`, `committed`, `commit_failed`).
//!
//! This file holds what `update` and `commit` share: `Upgrade` and the notices (`Notice`, `both`, `forced_note`,
//! `last_said`, `last_line`), the result of the upgrading sync (`Synced`), and the time to wait for git.

use std::path::Path;

use crate::agents::sync::list_separator;
use crate::i18n::Lang;
use crate::{githooks, msg, pytext};

mod commit;
#[cfg(test)]
mod fixture;
mod flow;
mod locks;
mod origin;
mod record;
mod revert;
mod stop;
mod touched;
pub mod update;

/// Time to wait for git (seconds).
const GIT_TIMEOUT: u64 = 60;

/// How the upgrading sync ended. The output is stdout and stderr mixed in the order they arrived.
enum Synced {
    /// It ended within the limit (when it could not be launched, exit code 1 and the reason).
    Exited(i32, String),
    /// It hit the limit (`limit` seconds) and was stopped together with the processes under it.
    /// `forced` is whether SIGKILL was needed.
    Stopped { limit: u64, forced: bool, output: String },
}

/// A note that it did not end on SIGTERM and was stopped with SIGKILL (continues the previous sentence).
fn forced_note() -> String {
    msg!("sync.auto.forced", "。SIGTERM で終わらず SIGKILL で停止した")
}

/// The two notices `update` returns: (notice to the model, one line for the person).
type Notice = (String, String);

/// A notice whose text is the same for the model and the person.
fn both(note: String) -> Notice {
    (note.clone(), note)
}

/// The last non-blank line of an output (it shows how far the upgrading sync got).
fn last_said(output: &str) -> Option<String> {
    pytext::splitlines(output)
        .into_iter()
        .rfind(|line| !line.trim().is_empty())
        .map(str::to_string)
}

/// The last line of an output, or "unknown" if there is none (the reason shown for a failed git command).
fn last_line(output: &str) -> String {
    pytext::splitlines(output.trim())
        .last()
        .map_or(msg!("sync.auto.unknown", "不明"), std::string::ToString::to_string)
}

/// How to upgrade by hand after the automatic upgrade was put back: the steps that also work when the failure came from
/// seeds that are behind. It does not tell the reasons apart (the running executable is the old version and cannot judge
/// the new seeds).
fn manual_steps(latest: &str) -> String {
    msg!(
        "sync.auto.manual_steps",
        "手動でバージョンアップするときは、harness sync --to {latest} を実行し、「次にすること」が template apply を挙げていたら実行してから commit する。commit 前のチェックが失敗するときは、表示された内容を直す",
        latest = latest
    )
}

/// What to do first when the files of an upgrade stay staged. The sync of the new version names what is left, such as
/// seeds that are behind (it prints "next steps" for uncommitted records even when no distributed file differs).
fn staged_steps() -> String {
    msg!(
        "sync.auto.staged_steps",
        "まず {entry} sync を実行して「次にすること」に従う（seed が古ければ template apply を挙げる）",
        entry = githooks::ENTRY
    )
}

/// Up to 4 of `paths` joined, and the count of the rest (for the notices that list paths).
fn few(paths: &[String]) -> String {
    let mut shown = paths
        .iter()
        .take(4)
        .cloned()
        .collect::<Vec<_>>()
        .join(&list_separator());
    if paths.len() > 4 {
        shown.push_str(&msg!("sync.auto.more", " ほか {count} 件", count = paths.len() - 4));
    }
    shown
}

/// What the stages of `update` share: the clone, the versions, the language of the text kept in the repository, the
/// two phrases that every notice of a stop starts and ends with, and the grace (seconds) between SIGTERM and SIGKILL when
/// the commit is stopped (`new` gives `STOP_GRACE`; only a unit test gives a shorter one).
struct Upgrade<'a> {
    root: &'a Path,
    fixed: &'a str,
    latest: &'a str,
    lang: Lang,
    /// The language of the commit message: `[language] github` when it is written, else `lang`.
    commit_lang: Lang,
    head: String,
    manual: String,
    grace: u64,
}

impl<'a> Upgrade<'a> {
    /// The upgrade as the record names it: `<fixed> → <latest>`.
    fn step(&self) -> String {
        format!("{} → {}", self.fixed, self.latest)
    }

    fn new(root: &'a Path, fixed: &'a str, latest: &'a str, lang: Lang) -> Self {
        Upgrade {
            root,
            fixed,
            latest,
            lang,
            commit_lang: crate::i18n::language::github_in(root).unwrap_or(lang),
            head: msg!(
                "sync.auto.head",
                "ハーネスの新しい Release {latest} がある（固定は {fixed}）",
                latest = latest,
                fixed = fixed
            ),
            manual: msg!(
                "sync.auto.manual",
                "harness sync --to {latest} でバージョンアップする",
                latest = latest
            ),
            grace: stop::STOP_GRACE,
        }
    }
}
