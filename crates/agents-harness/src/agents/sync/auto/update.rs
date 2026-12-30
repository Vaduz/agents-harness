//! The decision to upgrade (`auto_update()`) and the stages of `Upgrade` up to the commit (the reasons to refuse, and the
//! upgrading sync).

use std::path::Path;
use std::time::Instant;

use super::flow::upgrade_by_flow;
use super::origin::newer_pin;
use super::record::{pending, reverted_for};
use super::revert::Snapshot;
use super::stop::{STOP_GRACE, UPDATE_TIMEOUT, run_limit, run_sync};
use super::touched::{changed, harness_paths, touched_paths};
use super::{Notice, Synced, Upgrade, both, few, forced_note, last_said, manual_steps};
use crate::agents::sync::list_separator;
use crate::agents::sync::seeds::APPLY_STEP;
use crate::config::{self, defaults};
use crate::i18n;
use crate::process::git::operations_in_progress;
use crate::tasks::io::github::committed_setting;
use crate::{msg, pin};

/// The way to launch the upgrading sync (the default is `run_sync`; unit tests replace it).
pub(super) type SyncRunner<'a> = &'a dyn Fn(&Path, &str) -> Synced;

fn quiet() -> (String, String) {
    (String::new(), String::new())
}

/// `[harness] auto_update` (default true).
fn auto_enabled() -> bool {
    let values = config::section::values("harness", &defaults::defaults("harness"));
    config::typed::truthy(&values, "AUTO_UPDATE")
}

/// The notice for a version pin that has a conflict mark: what it is, and what the agent may do (the pin file itself is
/// not rewritten by the agent: guard blocks it, also for `git checkout` and `git restore`).
fn pin_conflict_notice(root: &Path) -> String {
    msg!(
        "sync.auto.pin_conflict",
        "バージョンの固定のファイル（{pin}）に衝突のマーカー（<<<<<<<）があり、TOML として読めない（mise もこのファイルを Invalid TOML と警告する）。{ways}。abort で戻したときは Organizer に伝える。終えたら harness version で固定を確認する",
        pin = pin::CONF_D,
        ways = pin::files::conflict_ways(root, pin::files::Marked::Pin)
    )
}

/// The notice for a record of delivered files that has a conflict mark.
fn record_conflict_notice(root: &Path) -> String {
    msg!(
        "sync.auto.record_conflict",
        "前に配布した一覧のファイル（{pin_file}）に衝突のマーカー（<<<<<<<）があるので、自動ではバージョンアップしない。{ways}",
        pin_file = pin::PATH,
        ways = pin::files::conflict_ways(root, pin::files::Marked::Record)
    )
}

/// At session start, upgrade to the latest Release and commit. Returns (notice to the model, one line for the person).
///
/// It upgrades only in the push flow (`[tasks] flow` as committed). In the PR flow, and when the flow cannot be read, every clone only gives a notice
/// (`flow::upgrade_by_flow`; → docs/decisions/sync.md#pr-の形ではセッションの開始時に自動ではバージョンアップせずorganizer-が-pr-で取り込む). What follows is the push flow.
///
/// When it does nothing (the harness repository, no pin, the latest cannot be determined, the latest is not newer than
/// the pin), both are empty. When it is off, when a git operation is in progress, or when a file the harness touches
/// has uncommitted changes, it does not upgrade and gives a notice. The commit goes through the clone's git hook (the
/// checks before a commit). If it cannot commit, the upgrade is put back with its staging (`revert`), the reason is put in
/// the record in the git-dir (marked as put back), and the notice says it; if it cannot be put back, the files stay staged
/// and the notice says what is left. A session whose `<fixed> → <latest>` is the same as a put-back record's does not upgrade again, and tells it
/// (`refusal_repeat`; a newer Release is tried again). If the previous session's record (one that was not put back) exists and its paths
/// are still uncommitted, it does not upgrade and gives that notice.
///
/// If the pin on the default branch of origin (fetched first, within a limit) is newer than the pin of this clone, it does not upgrade, stages
/// nothing, and tells to take origin in (the upgrade would conflict on the pin line when origin is taken in; →
/// docs/decisions/sync.md#自動のバージョンアップは-origin-の固定がこの-clone-の固定より新しければ上げず取り込むことを知らせる). If the pin file has a conflict mark, it gives the notice of what to do (→
/// docs/decisions/sync.md#固定のファイルに衝突の印が在っても-bootstrap-は固定したバージョンを起動しguard-は止める規則のまま動く). A record of
/// delivered files with a conflict mark also gets only a notice.
///
/// `deadline` is the time by which the upgrading sync and the commit (including the grace for stopping) must end. The
/// hook decides it from its own budget.
pub fn auto_update(root: &Path, deadline: Instant) -> (String, String) {
    if config::repo_root::declares_harness(root) || !root.join(pin::PATH).is_file() {
        return quiet();
    }
    if pin::files::has_conflict_mark(root) {
        return both(pin_conflict_notice(root));
    }
    if pin::files::record_has_conflict_mark(root) {
        return both(record_conflict_notice(root));
    }
    if let Some(note) = pending(root) {
        return (note.clone(), note);
    }
    let Some(fixed) = pin::files::read_version(root).filter(|fixed| !fixed.is_empty()) else {
        return quiet();
    };
    let Ok(latest) = pin::mise::latest(root) else {
        return quiet();
    };
    // If the latest is a prerelease, do not upgrade (it cannot be used for the pin; mise latest does not normally
    // return a prerelease; →
    // docs/decisions/sync.md#prerelease-のバージョンは固定に使えずsync-と-init-が拒む).
    if !pin::version::newer(&latest, &fixed) || pin::version::prerelease_refusal(&latest).is_some() {
        return quiet();
    }
    let sync_limit = UPDATE_TIMEOUT.min(run_limit(deadline, Instant::now(), STOP_GRACE));
    let sync = |root: &Path, latest: &str| run_sync(root, latest, sync_limit);
    let upgrade = Upgrade::new(root, &fixed, &latest, i18n::language::repository());
    upgrade_by_flow(&upgrade, committed_setting(root), auto_enabled(), &sync, deadline)
}

/// The part of `auto_update` after deciding to upgrade: first the pin on origin (`refusal_origin`), then `update`. It is its own function so that a
/// test can give the upgrading sync.
pub(super) fn upgrade_unless_origin_is_newer(
    upgrade: &Upgrade,
    enabled: bool,
    run_sync: SyncRunner,
    deadline: Instant,
) -> Notice {
    if enabled && operations_in_progress(upgrade.root).is_empty() {
        // The record of a revert is read before origin is fetched, so that a session that only tells it does not wait for the network.
        if let Some(notice) = upgrade.refusal_repeat() {
            return notice;
        }
        if let Some(notice) = upgrade.refusal_origin(newer_pin(upgrade.root, upgrade.fixed)) {
            return notice;
        }
    }
    update(upgrade, enabled, run_sync, deadline)
}

/// The decision after deciding to upgrade (a new Release exists), and the part that upgrades and commits. The commit's
/// limit is decided from `deadline` (`run_limit`). `upgrade.lang` is the language of the text that stays in the repository (the
/// header note of the record), decided from `[language] repository` in the settings, and `upgrade.commit_lang` that of the
/// commit message (`[language] github` when it is written). Neither is changed by the environment. The notice is in the display language.
///
/// The body is the stages of `Upgrade` in order; a stage that returns a notice ends the upgrade with that notice.
pub(super) fn update(upgrade: &Upgrade, enabled: bool, run_sync: SyncRunner, deadline: Instant) -> Notice {
    let root = upgrade.root;
    if let Some(notice) = upgrade.refusal_before_files(enabled) {
        return notice;
    }
    let before = harness_paths(root);
    if let Some(notice) = upgrade.refusal_dirty(&changed(root, &before)) {
        return notice;
    }
    // What a revert needs, kept before the sync writes anything.
    let snapshot = Snapshot::take(root);
    let synced = run_sync(root, upgrade.latest);
    // The "next steps" of the new version say it; this running version cannot judge the new seeds.
    let seeds_behind = matches!(&synced, Synced::Exited(_, output) if output.contains(APPLY_STEP));
    if let Some(notice) = upgrade.refusal_sync(synced) {
        return notice;
    }
    let touched = touched_paths(root, before);
    if touched.is_empty() {
        return quiet();
    }
    upgrade.finish(&touched, &snapshot, deadline, seeds_behind)
}

impl Upgrade<'_> {
    /// Stage 1: the reasons not to launch the sync that do not depend on the files: the setting being off, and a git
    /// operation in progress. They are looked at in this order.
    fn refusal_before_files(&self, enabled: bool) -> Option<Notice> {
        if !enabled {
            return Some(both(msg!(
                "sync.auto.disabled",
                "{head}。[harness] auto_update = false なので自動ではバージョンアップしない。{manual}",
                head = self.head,
                manual = self.manual
            )));
        }
        let busy = operations_in_progress(self.root);
        if !busy.is_empty() {
            return Some(both(msg!(
                "sync.auto.in_progress",
                "{head}。git の操作の途中（{operations}）なのでバージョンアップしない。終えてから {manual}",
                head = self.head,
                operations = busy.join(&list_separator()),
                manual = self.manual
            )));
        }
        None
    }

    /// The notice for when the pin on origin (`origin`: the branch and its pinned version, from `origin::newer_pin`) is newer than the pin of this
    /// clone: it does not upgrade, stages nothing, and tells to take origin in (then the pin is origin's). An upgrade here would go to
    /// a version that may be older than origin's, and would change the same pin line that origin changed, so taking origin in would
    /// conflict. None if `origin` is None.
    fn refusal_origin(&self, origin: Option<(String, String)>) -> Option<Notice> {
        let (branch, theirs) = origin?;
        Some(both(msg!(
            "sync.auto.origin_newer",
            "{head}。origin の {branch} の固定は {theirs} で、この clone の固定より新しいので、ここではバージョンアップしない（バージョンアップすると、pull するときに固定の行が衝突する）。git pull --ff-only を実行する（できなければ git pull --rebase）。pull すれば固定は origin のものになる",
            head = self.head,
            branch = branch,
            theirs = theirs
        )))
    }

    /// The notice for when the previous session put back the same upgrade (`<fixed> → <latest>`) because its commit could not be made (the
    /// record in the git-dir says so; → docs/decisions/sync.md#自動のバージョンアップが-commit-できなかったときは変更をステージごと戻し同じバージョンは次のセッションで試さない).
    /// It does not try again, and tells it, so that every session does not raise and put back the same files. A newer Release is another step, so it is tried
    /// again. None when there is no such record.
    fn refusal_repeat(&self) -> Option<Notice> {
        let (record, shown) = reverted_for(self.root, &self.step())?;
        Some(both(msg!(
            "sync.auto.repeat",
            "{head}。前の自動のバージョンアップ（{step}。{at}）が {reason}ため、変更を戻してある。同じバージョンは自動では試さない（新しい Release が出たら、また試す。理由の全文は {shown}）。{steps}",
            head = self.head,
            step = record.step,
            at = record.at,
            reason = record.reason,
            shown = shown,
            steps = manual_steps(self.latest)
        )))
    }

    /// Stage 2: the notice for uncommitted changes in the files the harness touches (`dirty`; none if it is empty). It
    /// shows up to 4 paths and the count of the rest.
    fn refusal_dirty(&self, dirty: &[String]) -> Option<Notice> {
        if dirty.is_empty() {
            return None;
        }
        let shown = few(dirty);
        Some(both(msg!(
            "sync.auto.dirty",
            "{head}。ハーネスが触るファイルに commit していない変更がある（{shown}）ので、バージョンアップしない。片付けてから {manual}",
            head = self.head,
            shown = shown,
            manual = self.manual
        )))
    }

    /// Stage 3: the notice for how the upgrading sync ended (none if it exited with 0).
    fn refusal_sync(&self, synced: Synced) -> Option<Notice> {
        match synced {
            Synced::Exited(0, _) => None,
            Synced::Exited(code, output) => Some(both(msg!(
                "sync.auto.sync_failed",
                "{head}。自動でバージョンアップしようとしたが sync --to が終了コード {code} で終わった（{said}）。{manual}",
                head = self.head,
                code = code,
                said = last_said(&output).unwrap_or_else(|| msg!("sync.auto.no_output", "出力なし")),
                manual = self.manual
            ))),
            // The last output before the stop shows how far it got (in the middle of installing with mise, or in the
            // middle of the handed-over sync).
            Synced::Stopped { limit, forced, output } => {
                let said = last_said(&output).map_or(
                    msg!("sync.auto.no_output_before_stop", "停止する前の出力は無い"),
                    |line| {
                        msg!(
                            "sync.auto.last_output",
                            "停止する前の最後の出力: {line}",
                            line = line.trim()
                        )
                    },
                );
                let how = if forced { forced_note() } else { String::new() };
                Some(both(msg!(
                    "sync.auto.sync_timed_out",
                    "{head}。自動でバージョンアップしようとしたが sync --to が {limit} 秒（上限）で終わらなかった（{said}）。sync --to と\
                     その下のプロセス（mise install・渡し直した新しいバージョンの sync）はプロセスグループごと停止した{how}。{manual}",
                    head = self.head,
                    limit = limit,
                    said = said,
                    how = how,
                    manual = self.manual
                )))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::sync::auto::fixture::{Repo, far};
    use crate::agents::sync::auto::last_line;
    use crate::i18n::Lang;
    use std::fs;

    fn never(_root: &Path, _latest: &str) -> Synced {
        panic!("started sync in a situation where it must not upgrade")
    }

    #[test]
    fn updates_and_commits_only_harness_files() {
        let repo = Repo::new();
        let head = repo.git(&["rev-parse", "HEAD"]);
        // Changes outside the harness that are uncommitted are not swept in.
        repo.write("README.md", "# ユーザの作業中の変更\n");
        let (context, message) = update(
            &Upgrade::new(&repo.root, "v0.0.1-probe", "v0.0.2-probe", Lang::Ja),
            true,
            &Repo::bump,
            far(),
        );
        let sha = repo.git(&["rev-parse", "--short", "HEAD"]);
        assert_ne!(repo.git(&["rev-parse", "HEAD"]), head);
        assert_eq!(repo.git(&["show", "--name-only", "--format=", "HEAD"]), pin::CONF_D);
        assert_eq!(
            repo.git(&["log", "-1", "--format=%s"]),
            "chore: ハーネスを v0.0.2-probe にバージョンアップする（v0.0.1-probe から。セッションの開始時の自動のバージョンアップ）"
        );
        assert_eq!(repo.git(&["diff", "--name-only"]), "README.md");
        assert_eq!(
            context,
            format!(
                "ハーネスを v0.0.2-probe にバージョンアップして commit した（v0.0.1-probe から。commit {sha}。push はしていない）。\
                 .agents/harness/bin/bootstrap restart --resume で再起動する。Organizer は全 Worker の再起動を確認する"
            )
        );
        assert_eq!(
            message,
            format!(
                "ハーネスを v0.0.2-probe にバージョンアップして commit した（{sha}。push はしていない）。.agents/harness/bin/bootstrap restart --resume で再起動する"
            )
        );
        // If nothing changed after upgrading (sync ended with 0 and wrote nothing), stay silent.
        let quiet_run = |_root: &Path, _latest: &str| Synced::Exited(0, String::new());
        assert_eq!(
            update(
                &Upgrade::new(&repo.root, "v0.0.2-probe", "v0.0.3-probe", Lang::Ja),
                true,
                &quiet_run,
                far()
            ),
            quiet()
        );
    }

    /// The manual step that every refusal ends with.
    const MANUAL: &str = "harness sync --to v0.0.2-probe でバージョンアップする";
    /// The head of every refusal.
    const HEAD: &str = "ハーネスの新しい Release v0.0.2-probe がある（固定は v0.0.1-probe）";

    /// The notice of `update` for the clone `repo`, with the upgrading sync given by `sync`.
    fn refused(repo: &Repo, auto_update: bool, sync: &dyn Fn(&Path, &str) -> Synced) -> (String, String) {
        update(
            &Upgrade::new(&repo.root, "v0.0.1-probe", "v0.0.2-probe", Lang::Ja),
            auto_update,
            sync,
            far(),
        )
    }

    #[test]
    fn refuses_when_auto_update_is_off() {
        let repo = Repo::new();
        let (context, message) = refused(&repo, false, &never);
        assert_eq!(
            context,
            format!("{HEAD}。[harness] auto_update = false なので自動ではバージョンアップしない。{MANUAL}")
        );
        assert_eq!(message, context);
    }

    #[test]
    fn refuses_during_a_git_operation() {
        let repo = Repo::new();
        let git_dir = repo.git(&["rev-parse", "--git-dir"]);
        fs::write(repo.root.join(git_dir).join("MERGE_HEAD"), "0".repeat(40)).unwrap();
        let (context, _) = refused(&repo, true, &never);
        assert_eq!(
            context,
            format!("{HEAD}。git の操作の途中（MERGE_HEAD）なのでバージョンアップしない。終えてから {MANUAL}")
        );
    }

    // Dirty files the harness touches (when there are more than 4, written as a count). The second half rewrites the
    // record in the same clone, so the first half's dirty `.claude/settings.json` is one of the counted files.
    #[test]
    fn refuses_with_the_dirty_harness_files() {
        let repo = Repo::new();
        repo.write(".agents/hooks.json", "{\"x\": 1}\n");
        repo.write(".claude/settings.json", "{}\n");
        let (context, _) = refused(&repo, true, &never);
        assert_eq!(
            context,
            format!(
                "{HEAD}。ハーネスが触るファイルに commit していない変更がある（.agents/hooks.json・.claude/settings.json）ので、バージョンアップしない。片付けてから {MANUAL}"
            )
        );
        let many: Vec<String> = (1..=6).map(|n| format!("x{n}.txt")).collect();
        let listed: Vec<String> = many.iter().map(|rel| format!("  \"{rel}\",\n")).collect();
        repo.write(pin::PATH, &format!("delivered = [\n{}]\n", listed.concat()));
        for rel in &many {
            repo.write(rel, "x\n");
        }
        let (context, _) = refused(&repo, true, &never);
        // The record was rewritten, so the dirty files are 8: the record, the merged wiring, and the 6 listed in the
        // record.
        assert!(
            context.contains("（.agents/harness/harness-pin.toml・.claude/settings.json・x1.txt・x2.txt ほか 4 件）"),
            "{context}"
        );
    }

    // The upgrading sync failed. Add the last non-empty line.
    #[test]
    fn refuses_when_the_sync_fails() {
        let repo = Repo::new();
        let failing = |_root: &Path, _latest: &str| Synced::Exited(3, "a\n\n  最後の行  \n\n".to_string());
        let (context, _) = refused(&repo, true, &failing);
        assert_eq!(
            context,
            format!(
                "{HEAD}。自動でバージョンアップしようとしたが sync --to が終了コード 3 で終わった（  最後の行  ）。{MANUAL}"
            )
        );
        let silent = |_root: &Path, _latest: &str| Synced::Exited(1, String::new());
        let (context, _) = refused(&repo, true, &silent);
        assert!(context.contains("終了コード 1 で終わった（出力なし）"), "{context}");
    }

    // The upgrading sync hit the limit. Add the range that was stopped and the last non-empty line before the stop.
    #[test]
    fn refuses_when_the_sync_hits_the_limit() {
        let repo = Repo::new();
        let stopped = |_root: &Path, _latest: &str| Synced::Stopped {
            limit: 290,
            forced: false,
            output: "バージョンの固定\n  入れている\n\n".to_string(),
        };
        let (context, message) = refused(&repo, true, &stopped);
        assert_eq!(
            context,
            format!(
                "{HEAD}。自動でバージョンアップしようとしたが sync --to が 290 秒（上限）で終わらなかった（停止する前の最後の出力: 入れている）。\
                 sync --to とその下のプロセス（mise install・渡し直した新しいバージョンの sync）はプロセスグループごと停止した。{MANUAL}"
            )
        );
        assert_eq!(message, context);
        let forced = |_root: &Path, _latest: &str| Synced::Stopped {
            limit: 1,
            forced: true,
            output: String::new(),
        };
        let (context, _) = refused(&repo, true, &forced);
        assert_eq!(
            context,
            format!(
                "{HEAD}。自動でバージョンアップしようとしたが sync --to が 1 秒（上限）で終わらなかった（停止する前の出力は無い）。sync --to と\
                 その下のプロセス（mise install・渡し直した新しいバージョンの sync）はプロセスグループごと停止した。SIGTERM で\
                 終わらず SIGKILL で停止した。{MANUAL}"
            )
        );
    }

    // A conf.d with a conflict mark: the notice tells what to do, before asking mise (an unreadable pin would otherwise make
    // the run stay silent). The passing example: the same clone with a readable pin does not give this notice.
    #[test]
    fn tells_what_to_do_when_the_pin_has_a_conflict_mark() {
        let repo = Repo::new();
        assert!(
            !auto_update(&repo.root, far()).0.contains("衝突のマーカー"),
            "gives the conflict mark notice although the pin is readable"
        );
        repo.write(
            pin::CONF_D,
            "[tools]\n<<<<<<< HEAD\n\"github:Vaduz/agents-harness\" = \"v0.0.2-probe\"\n=======\n\"github:Vaduz/agents-harness\" = \"v0.0.3-probe\"\n>>>>>>> origin/main\n",
        );
        let (context, message) = auto_update(&repo.root, far());
        assert_eq!(context, message);
        // With nothing in progress the file is written anew; in a rebase the rebase is left.
        for want in [
            "（.config/mise/conf.d/agents-harness.toml）に衝突のマーカー",
            "sync --to <tag>",
        ] {
            assert!(context.contains(want), "{want}: {context}");
        }
        fs::create_dir_all(repo.root.join(".git/rebase-merge")).unwrap();
        let (context, _) = auto_update(&repo.root, far());
        for want in ["git rebase --skip", "git rebase --abort"] {
            assert!(context.contains(want), "{want}: {context}");
        }
        assert!(!context.contains("sync --to <tag>"), "{context}");
    }

    // A record with a conflict mark: only the notice, before mise is asked, and nothing is written. The pin is readable.
    #[test]
    fn tells_what_to_do_when_the_record_has_a_conflict_mark() {
        let repo = Repo::new();
        assert!(!auto_update(&repo.root, far()).0.contains("衝突のマーカー"));
        repo.write(
            pin::PATH,
            "<<<<<<< HEAD\ndelivered = []\n=======\ndelivered = []\n>>>>>>> side\n",
        );
        let (context, message) = auto_update(&repo.root, far());
        assert_eq!(context, message);
        for want in [pin::PATH, "衝突のマーカー", "sync --to "] {
            assert!(context.contains(want), "{want}: {context}");
        }
    }

    /// The notices and the number of commits of `upgrade_unless_origin_is_newer` for the clone `repo` (upgrading from v0.0.1-probe to
    /// v0.0.2-probe, with the sync stand-in `Repo::bump`).
    fn upgraded(repo: &Repo) -> (Notice, String) {
        let notice = upgrade_unless_origin_is_newer(
            &Upgrade::new(&repo.root, "v0.0.1-probe", "v0.0.2-probe", Lang::Ja),
            true,
            &Repo::bump,
            far(),
        );
        (notice, repo.git(&["rev-list", "--count", "HEAD"]))
    }

    // The pin on origin is newer than the pin of this clone: the upgrade neither commits nor stages, and tells to take origin in. The
    // clone has not fetched, so only the fetch before reading can know the new pin.
    #[test]
    fn does_not_upgrade_when_the_pin_on_origin_is_newer() {
        let repo = Repo::new();
        let origin = repo.with_origin();
        repo.advance_origin_pin(&origin, "v0.0.3-probe");
        let known = repo.git(&["show", &format!("origin/main:{}", pin::CONF_D)]);
        assert!(
            !known.contains("v0.0.3-probe"),
            "the local origin/main knows the new pin before the fetch"
        );
        let head = repo.git(&["rev-parse", "HEAD"]);
        let ((context, message), commits) = upgraded(&repo);
        assert_eq!(commits, "1");
        assert_eq!(repo.git(&["rev-parse", "HEAD"]), head);
        assert_eq!(
            repo.git(&["status", "--porcelain"]),
            "",
            "staged changes or modified files remain"
        );
        assert_eq!(
            context,
            format!(
                "{HEAD}。origin の main の固定は v0.0.3-probe で、この clone の固定より新しいので、ここではバージョンアップしない（バージョンアップすると、pull するときに固定の行が衝突する）。git pull --ff-only を実行する（できなければ git pull --rebase）。pull すれば固定は origin のものになる"
            )
        );
        assert_eq!(message, context);
        // The fetch has put the new pin in the local origin/main. When origin cannot be reached any more, that is read.
        repo.git(&["remote", "set-url", "origin", "/nonexistent/origin.git"]);
        let ((context, _), commits) = upgraded(&repo);
        assert_eq!(commits, "1");
        assert!(context.contains("origin の main の固定は v0.0.3-probe"), "{context}");
    }

    // The passing examples: origin's pin is the same or older, there is no origin, or origin cannot be reached and the local
    // origin/main does not know a newer pin. The upgrade goes on as before and makes its commit.
    #[test]
    fn upgrades_when_the_pin_on_origin_is_not_newer() {
        let same = Repo::new();
        same.with_origin();
        let older = Repo::new();
        let older_origin = older.with_origin();
        older.advance_origin_pin(&older_origin, "v0.0.0-probe");
        let none = Repo::new();
        let unreachable = Repo::new();
        let unreachable_origin = unreachable.with_origin();
        unreachable.advance_origin_pin(&unreachable_origin, "v0.0.3-probe");
        unreachable.git(&["remote", "set-url", "origin", "/nonexistent/origin.git"]);
        for (label, repo) in [
            ("same pin", &same),
            ("older pin", &older),
            ("no origin", &none),
            ("origin is unreachable, so the new pin is unknown", &unreachable),
        ] {
            let ((context, _), commits) = upgraded(repo);
            assert_eq!(commits, "2", "{label}: did not upgrade and commit");
            assert!(
                context.starts_with("ハーネスを v0.0.2-probe にバージョンアップして commit した"),
                "{label}: {context}"
            );
        }
    }

    #[test]
    fn stays_quiet_before_asking_for_the_latest() {
        // No record, no pin, or the harness repository (stay silent before asking mise).
        let repo = Repo::new();
        fs::remove_file(repo.root.join(pin::CONF_D)).unwrap();
        assert_eq!(auto_update(&repo.root, far()), quiet());
        let repo = Repo::new();
        fs::remove_file(repo.root.join(pin::PATH)).unwrap();
        assert_eq!(auto_update(&repo.root, far()), quiet());
        let repo = Repo::new();
        repo.write(
            crate::config::repo_root::HARNESS_MARKER,
            "[package]\nname = \"agents-harness\"\nversion = \"0\"\n",
        );
        assert_eq!(auto_update(&repo.root, far()), quiet());
    }

    #[test]
    fn pure_stages_decide_from_their_inputs() {
        // The stages that take their input as values are checked without a clone (the order in `update` and the output
        // of the whole are checked by the tests above).
        let upgrade = Upgrade::new(Path::new("."), "v1", "v2", Lang::Ja);
        let paths = |count: usize| (1..=count).map(|n| format!("p{n}.md")).collect::<Vec<_>>();
        // Passing example: nothing is reported when there are no uncommitted changes.
        assert_eq!(upgrade.refusal_dirty(&[]), None);
        // Passing example: up to 4 paths are all shown, with no count.
        let (note, _) = upgrade.refusal_dirty(&paths(4)).unwrap();
        assert!(
            note.contains(&format!(
                "（{}）",
                paths(4).join(&crate::agents::sync::list_separator())
            )),
            "{note}"
        );
        assert!(!note.contains("ほか"), "{note}");
        // Failing example: from the 5th path on, only 4 are shown and the rest become a count.
        let (note, same) = upgrade.refusal_dirty(&paths(6)).unwrap();
        assert!(note.contains("p4.md ほか 2 件）"), "{note}");
        assert!(!note.contains("p5.md"), "{note}");
        assert_eq!(note, same);
        // Passing example: nothing is reported when the exit code is 0.
        assert_eq!(upgrade.refusal_sync(Synced::Exited(0, "x\n".to_string())), None);
        // Failing example: for any other code, the exit code and the last non-empty line are reported.
        let (note, _) = upgrade
            .refusal_sync(Synced::Exited(-1, "a\n  b  \n\n".to_string()))
            .unwrap();
        assert!(note.contains("終了コード -1 で終わった（  b  ）"), "{note}");
        // Failing example: when it was stopped, the limit in seconds is reported, and a note is added only when SIGKILL was needed.
        let stopped = |forced| Synced::Stopped {
            limit: 7,
            forced,
            output: String::new(),
        };
        let (plain, _) = upgrade.refusal_sync(stopped(false)).unwrap();
        let (forced, _) = upgrade.refusal_sync(stopped(true)).unwrap();
        assert!(
            plain.contains("7 秒（上限）で終わらなかった（停止する前の出力は無い）"),
            "{plain}"
        );
        assert!(!plain.contains(&forced_note()), "{plain}");
        assert!(forced.contains(&forced_note()), "{forced}");
        // How the line of an output is taken.
        assert_eq!(last_said("a\n \n"), Some("a".to_string()));
        assert_eq!(last_said(" \n"), None);
        assert_eq!(last_line(" a\nb \n"), "b");
        assert_eq!(last_line(" \n"), msg!("sync.auto.unknown", "不明"));
    }
}
