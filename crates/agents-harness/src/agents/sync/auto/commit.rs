//! The stages of `Upgrade` that make the commit: staging, committing within the deadline, recording why a commit could not
//! be made, and the notice of the success.

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use super::locks::remove_own_locks;
use super::record::{Record, record_path, write_record};
use super::revert::{Reverted, Snapshot, revert};
use super::stop::run_limit;
use super::{GIT_TIMEOUT, Notice, Upgrade, both, few, forced_note, last_line, manual_steps, staged_steps};
use crate::agents::sync::seeds::APPLY_STEP;
use crate::agents::sync::{list_separator, next, plan};
use crate::process::git::git_path;
use crate::{clock, githooks, msg, process};

/// The reason given in the notice when the commit failed.
fn commit_error(why: impl std::fmt::Display) -> String {
    msg!("sync.auto.commit_error", "commit できなかった（{why}）", why = why)
}

impl Upgrade<'_> {
    /// Stages 5 to 7 in order: stage the changed files, commit them, and give the notice of the success. A stage that
    /// returns a notice ends the upgrade with that notice.
    pub(super) fn finish(
        &self,
        touched: &[String],
        snapshot: &Snapshot,
        deadline: Instant,
        seeds_behind: bool,
    ) -> Notice {
        self.stage(touched, snapshot)
            .or_else(|| self.commit(touched, snapshot, deadline))
            .unwrap_or_else(|| self.committed(seeds_behind))
    }

    /// Stage 4: the notice for when the files could not be committed. Put the files back to the state before the upgrade
    /// (`revert`; → docs/decisions/sync.md#自動のバージョンアップが-commit-できなかったときは変更をステージごと戻し同じバージョンは次のセッションで試さない),
    /// put the reason and the full output in the record in the git-dir (marked as put back when it was), and add its location to the notice. When the
    /// files could not be put back, they stay as they are (staged), and the notice and the record say so.
    fn commit_failed(&self, touched: &[String], snapshot: &Snapshot, reason: &str, output: &str) -> Notice {
        let reverted = revert(self.root, touched, snapshot);
        let record = Record {
            at: clock::local(clock::now(), ' '),
            step: self.step(),
            reason: reason.to_string(),
            paths: touched.to_vec(),
            reverted: matches!(reverted, Reverted::Done { .. }),
        };
        let kept = write_record(self.root, &record, output, self.lang)
            .map_or_default(|shown| msg!("sync.auto.record_place", "（理由の全文は {shown}）", shown = shown));
        match reverted {
            Reverted::Done { kept: dirty } => {
                let note = if dirty.is_empty() {
                    String::new()
                } else {
                    msg!(
                        "sync.auto.revert_kept",
                        "。バージョンアップの前から変更があった {paths} は、ワーキングツリーには触れていない（ステージだけを戻した）",
                        paths = dirty.join(&list_separator())
                    )
                };
                both(msg!(
                    "sync.auto.commit_reverted",
                    "ハーネスを {latest} に自動でバージョンアップしようとした（{fixed} から）が、{reason}ため、バージョンアップした変更はステージごと戻した。clone はバージョンアップの前の状態で、git pull を妨げない{kept}。同じバージョンは次のセッションの開始では試さず、知らせるだけにする（新しい Release が出たら、また試す）。{steps}{note}",
                    latest = self.latest,
                    fixed = self.fixed,
                    reason = reason,
                    kept = kept,
                    steps = manual_steps(self.latest),
                    note = note
                ))
            }
            Reverted::Failed { left, why } => {
                let base = msg!(
                    "sync.auto.commit_failed",
                    "ハーネスを {latest} にバージョンアップした（{fixed} から）が、{reason}。バージョンアップしたファイルはステージしたまま{kept}。{steps}。次に git diff --cached で確認してから commit する（git add と commit は単独のコマンドで実行する）。{entry} restart --resume で再起動する",
                    latest = self.latest,
                    fixed = self.fixed,
                    reason = reason,
                    kept = kept,
                    steps = staged_steps(),
                    entry = githooks::ENTRY
                );
                let note = msg!(
                    "sync.auto.revert_failed",
                    "。バージョンアップの前の状態に戻そうとしたが戻せなかった（{why}。変更が残っているパス: {paths}）",
                    why = why,
                    paths = few(&left)
                );
                both(format!("{base}{note}"))
            }
        }
    }

    /// Stage 5: stage the changed files with `git add` (none if it succeeded).
    fn stage(&self, touched: &[String], snapshot: &Snapshot) -> Option<Notice> {
        let mut add = vec!["add", "--"];
        add.extend(touched.iter().map(String::as_str));
        match process::git::git_in(self.root, &add, GIT_TIMEOUT) {
            Some(done) if done.success() => None,
            Some(done) => {
                let output = format!("{}{}", done.stdout, done.stderr);
                Some(self.commit_failed(
                    touched,
                    snapshot,
                    &msg!(
                        "sync.auto.add_failed",
                        "git add できなかった（{why}）",
                        why = last_line(&output)
                    ),
                    &output,
                ))
            }
            None => Some(self.commit_failed(
                touched,
                snapshot,
                &msg!("sync.auto.add_failed_unknown", "git add できなかった（不明）"),
                "",
            )),
        }
    }

    /// Stage 6: commit only the changed files. The commit is launched in a new process group together with the checks
    /// before the commit (the clone's git hook), and cut off within the deadline (none if it succeeded).
    fn commit(&self, touched: &[String], snapshot: &Snapshot, deadline: Instant) -> Option<Notice> {
        let message = crate::msg_in!(
            self.commit_lang,
            "sync.auto_commit",
            "chore: ハーネスを {latest} にバージョンアップする（{fixed} から。セッションの開始時の自動のバージョンアップ）",
            latest = self.latest,
            fixed = self.fixed
        );
        let mut command = process::git::command();
        command
            .arg("-C")
            .arg(self.root)
            .args(["commit", "-q", "-m", message.as_str(), "--"])
            .args(touched);
        let index_lock = git_path(self.root, &["--git-path", "index.lock"]);
        let git_dir = git_path(self.root, &["--git-dir"]);
        let limit = run_limit(deadline, Instant::now(), self.grace);
        let mut held: Option<fs::File> = None;
        let mut stopped = 0;
        let done = process::group::run_group(
            &mut command,
            Duration::from_secs(limit),
            Duration::from_secs(self.grace),
            &mut |pid| {
                // The index.lock that exists just before the abort is the one this commit holds. Keep it open until it
                // is decided whether to delete it.
                stopped = pid;
                held = index_lock.as_deref().and_then(|lock| fs::File::open(lock).ok());
            },
        );
        match done {
            process::group::Grouped::Done { code: Some(0), .. } => None,
            process::group::Grouped::Done { output, .. } => {
                Some(self.commit_failed(touched, snapshot, &commit_error(last_line(&output)), &output))
            }
            process::group::Grouped::Spawn(err) => Some(self.commit_failed(
                touched,
                snapshot,
                &commit_error(crate::reasons::os_error(&err, Path::new("git"))),
                "",
            )),
            process::group::Grouped::TimedOut { forced, output } => {
                let mut how = msg!(
                    "sync.auto.commit_slow",
                    "commit 前のチェックが長いと起きる。チェックのプロセスは停止した"
                );
                if forced {
                    let removed = git_dir.as_deref().map_or_default(|git_dir| {
                        remove_own_locks(git_dir, index_lock.as_deref(), held.as_ref(), stopped)
                    });
                    how.push_str(&forced_note());
                    if !removed.is_empty() {
                        how.push_str(&msg!(
                            "sync.auto.locks_removed",
                            "。残った {locks} を削除した",
                            locks = removed.join(&list_separator())
                        ));
                    }
                }
                Some(self.commit_failed(
                    touched,
                    snapshot,
                    &msg!(
                        "sync.auto.commit_timed_out",
                        "commit が {limit} 秒（上限）で終わらなかった（{how}）",
                        limit = limit,
                        how = how
                    ),
                    &output,
                ))
            }
        }
    }

    /// Stage 7: after the commit, delete the record of the previous failure and give the notice of the success.
    fn committed(&self, seeds_behind: bool) -> Notice {
        if let Some((_, path)) = record_path(self.root) {
            let _ = fs::remove_file(path);
        }
        let sha = process::git::git_in(self.root, &["rev-parse", "--short", "HEAD"], GIT_TIMEOUT)
            .map_or_default(|done| done.stdout.trim().to_string());
        let stale = self.stale_launch();
        let mut note = if seeds_behind {
            msg!(
                "sync.auto.seeds_behind",
                "。このリポジトリの seed は {latest} より古い。{command} を実行して commit する（自動のバージョンアップは seed を書かない）",
                latest = self.latest,
                command = APPLY_STEP
            )
        } else {
            String::new()
        };
        if !stale.is_empty() {
            note.push_str(&next::stale_launch_note(&stale));
        }
        let (context, message) = (
            msg!(
                "sync.auto.committed_context",
                "ハーネスを {latest} にバージョンアップして commit した（{fixed} から。commit {sha}。push はしていない）。{entry} restart --resume で\
                 再起動する。Organizer は全 Worker の再起動を確認する",
                latest = self.latest,
                fixed = self.fixed,
                sha = sha,
                entry = githooks::ENTRY
            ),
            msg!(
                "sync.auto.committed",
                "ハーネスを {latest} にバージョンアップして commit した（{sha}。push はしていない）。{entry} restart --resume で再起動する",
                latest = self.latest,
                sha = sha,
                entry = githooks::ENTRY
            ),
        );
        (format!("{context}{note}"), format!("{message}{note}"))
    }

    /// The files this upgrade deleted (read from the commit just made) that the launch file `.config/tmuxp.yaml` still
    /// names, with the new place when it is known (→
    /// docs/decisions/sync.md#sync-が消したファイルを-tmuxpyaml-の起動の行が名指すときは次にすることに直す旨を出す). The upgrading sync runs in
    /// another process, so the plan is not at hand and the commit is where the deletions are seen.
    fn stale_launch(&self) -> Vec<String> {
        let Some(done) = process::git::git_in(
            self.root,
            &[
                "diff-tree",
                "--no-commit-id",
                "--name-only",
                "-r",
                "-z",
                "--diff-filter=D",
                "HEAD",
            ],
            GIT_TIMEOUT,
        )
        .filter(process::Done::success) else {
            return Vec::new();
        };
        let deleted: Vec<String> = done
            .stdout
            .split('\0')
            .filter(|path| !path.is_empty())
            .map(str::to_string)
            .collect();
        let delivered = plan::record::read_record(self.root).ok().flatten().unwrap_or_default();
        next::stale_launch_in(self.root, &deleted, &delivered)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::sync::auto::Synced;
    use crate::agents::sync::auto::fixture::{Repo, SHOWN, as_limited, far, limited, limited_with_grace};
    use crate::agents::sync::auto::record::pending;
    use crate::agents::sync::auto::update::{SyncRunner, update, upgrade_unless_origin_is_newer};
    use crate::agents::sync::seeds::Seeds;
    use crate::i18n::Lang;
    use crate::pin;
    use crate::test_support::gone;

    #[test]
    fn commit_message_follows_the_github_language_when_it_is_written() {
        // `[language] github` decides the commit message alone: the record header stays in the repository's language. The pair without the key is the test below (the message follows the repository's language).
        let repo = Repo::new();
        let config_path = repo.root.join(crate::config::load::CONFIG_REL);
        std::fs::create_dir_all(config_path.parent().unwrap()).unwrap();
        std::fs::write(&config_path, "[language]\ngithub = \"en\"\n").unwrap();
        let upgrade = Upgrade::new(&repo.root, "v0.0.1-probe", "v0.0.2-probe", Lang::Ja);
        assert_eq!((upgrade.commit_lang, upgrade.lang), (Lang::En, Lang::Ja));
        update(&upgrade, true, &Repo::bump, far());
        assert_eq!(
            repo.git(&["log", "-1", "--format=%s"]),
            "chore: update the harness to v0.0.2-probe (from v0.0.1-probe; automatic update at session start)"
        );
    }

    #[test]
    fn commit_message_follows_the_repository_language() {
        // The commit message is rendered in the repository's language (the argument), and the notice stays in the
        // display language (in unit tests, the Japanese before it is decided). The Japanese pair
        // is updates_and_commits_only_harness_files.
        let repo = Repo::new();
        let (context, _) = update(
            &Upgrade::new(&repo.root, "v0.0.1-probe", "v0.0.2-probe", Lang::En),
            true,
            &Repo::bump,
            far(),
        );
        assert_eq!(
            repo.git(&["log", "-1", "--format=%s"]),
            "chore: update the harness to v0.0.2-probe (from v0.0.1-probe; automatic update at session start)"
        );
        assert!(
            context.starts_with("ハーネスを v0.0.2-probe にバージョンアップして commit した"),
            "{context}"
        );
    }

    /// Upgrades a clone whose record lists `.agents/prompts/worker.md` (tracked), with the sync stand-in deleting it and
    /// recording `.agents/harness/prompts/worker.md` instead. `.config/tmuxp.yaml` is as given (None: no file). Returns the
    /// notices.
    fn upgrade_deleting_worker_prompt(tmuxp: Option<&str>) -> Notice {
        let repo = Repo::new();
        repo.write(
            pin::PATH,
            "delivered = [\n  \".agents/hooks.json\",\n  \".agents/prompts/worker.md\",\n]\n",
        );
        repo.write(".agents/prompts/worker.md", "x\n");
        if let Some(body) = tmuxp {
            repo.write(".config/tmuxp.yaml", body);
        }
        repo.git(&["add", "--", "."]);
        repo.git(&["commit", "-q", "-m", "旧の置き場"]);
        let run = |root: &Path, latest: &str| {
            fs::remove_file(root.join(".agents/prompts/worker.md")).unwrap();
            fs::write(
                root.join(pin::PATH),
                "delivered = [\n  \".agents/hooks.json\",\n  \".agents/harness/prompts/worker.md\",\n]\n",
            )
            .unwrap();
            Repo::bump(root, latest)
        };
        update(
            &Upgrade::new(&repo.root, "v0.0.1-probe", "v0.0.2-probe", Lang::Ja),
            true,
            &run,
            far(),
        )
    }

    /// Decision table of the item that tells to fix `.config/tmuxp.yaml` in the notice of the automatic upgrade (→
    /// docs/decisions/sync.md#sync-が消したファイルを-tmuxpyaml-の起動の行が名指すときは次にすることに直す旨を出す). The failing example (the
    /// launch line names the deleted file) and the passing examples (the new place, no file) are in pairs.
    #[test]
    fn notice_tells_to_fix_the_launch_file_that_names_a_deleted_file() {
        let launch = "- shell_command: claude --append-system-prompt \"$(cat .agents/prompts/worker.md)\"\n";
        let (context, message) = upgrade_deleting_worker_prompt(Some(launch));
        for text in [&context, &message] {
            assert!(
                text.contains(
                    "。.config/tmuxp.yaml の起動の行が、バージョンアップで削除されたファイルを指定している: .agents/prompts/worker.md（新しい配布先は .agents/harness/prompts/worker.md）。"
                ),
                "the notice does not mention the launch line that points to the old location: {text}"
            );
        }
        let moved = launch.replace(".agents/prompts/", ".agents/harness/prompts/");
        for (label, tmuxp) in [
            ("points to the new location", Some(moved.as_str())),
            ("no tmuxp.yaml", None),
        ] {
            let (context, message) = upgrade_deleting_worker_prompt(tmuxp);
            for text in [&context, &message] {
                assert!(
                    text.contains("バージョンアップして commit した") && !text.contains("起動の行"),
                    "{label}: the notice was given in the clone: {text}"
                );
            }
        }
    }

    #[test]
    fn failed_commit_puts_the_upgrade_back() {
        // Failing example: the check before the commit fails. The upgraded files are put back with their staging (the clone is as
        // before the upgrade, so `git pull` is not stopped), the reason and the full output go to the record that is marked as put back, and
        // the notice says that. The passing example that pairs with this is quick_pre_commit_is_committed (the check passes and it commits);
        // the sets of states before and after are in revert::tests.
        let repo = Repo::new();
        repo.pre_commit("echo 1 行目の出力 >&2\necho 検査が落ちた >&2\nexit 1");
        let head = repo.git(&["rev-parse", "HEAD"]);
        let (context, message) = update(
            &Upgrade::new(&repo.root, "v0.0.1-probe", "v0.0.3-probe", Lang::Ja),
            true,
            &Repo::bump,
            far(),
        );
        assert_eq!(repo.git(&["rev-parse", "HEAD"]), head);
        assert_eq!(repo.git(&["status", "--porcelain", "--untracked-files=all"]), "");
        assert!(
            fs::read_to_string(repo.root.join(pin::CONF_D))
                .unwrap()
                .contains("v0.0.1-probe")
        );
        // The notice keeps the last line and the location of the record, and the record keeps the full output.
        assert_eq!(
            context,
            format!(
                "ハーネスを v0.0.3-probe に自動でバージョンアップしようとした（v0.0.1-probe から）が、commit できなかった（検査が落ちた）ため、バージョンアップした変更はステージごと戻した。clone はバージョンアップの前の状態で、git pull を妨げない（理由の全文は {SHOWN}）。同じバージョンは次のセッションの開始では試さず、知らせるだけにする（新しい Release が出たら、また試す）。手動でバージョンアップするときは、harness sync --to v0.0.3-probe を実行し、「次にすること」が template apply を挙げていたら実行してから commit する。commit 前のチェックが失敗するときは、表示された内容を直す"
            )
        );
        assert_eq!(message, context);
        let record = repo.record().expect("record");
        assert!(
            record.contains(
                "\nバージョンアップ: v0.0.1-probe → v0.0.3-probe\n理由: commit できなかった（検査が落ちた）\n戻した: はい\n"
            ) && record.contains(&format!("\nパス:\n  {}\n出力:\n", pin::CONF_D))
                && record.ends_with("1 行目の出力\n検査が落ちた\n"),
            "{record}"
        );
        // A record of an upgrade that was put back is not a "previous session that could not commit": `pending` leaves it, and does not delete it
        // although the paths are clean.
        assert_eq!(pending(&repo.root), None);
        assert!(repo.record().is_some(), "deleted the record of a reverted upgrade");
    }

    #[test]
    fn slow_pre_commit_is_stopped_without_leftovers() {
        // Failing example: the check before the commit is longer than the limit. Stop the check's
        // process, leave neither index.lock nor the temporary index, put the upgraded files back (the revert runs after the
        // stop, so it also needs the index.lock to be gone), and report that the limit was hit and put it in the record.
        let repo = Repo::new();
        let sleeper = repo.marked_sleep("slow-check");
        repo.pre_commit(&format!("\"{}\" 600", sleeper.display()));
        let head = repo.git(&["rev-parse", "HEAD"]);
        let started = Instant::now();
        let (context, message) = update(
            &Upgrade::new(&repo.root, "v0.0.1-probe", "v0.0.2-probe", Lang::Ja),
            true,
            &Repo::bump,
            limited(2),
        );
        assert!(
            started.elapsed() < Duration::from_secs(2 + crate::agents::sync::auto::stop::STOP_GRACE),
            "stopping after the limit is slow"
        );
        assert_eq!(
            repo.git(&["rev-parse", "HEAD"]),
            head,
            "committed although the limit was hit"
        );
        assert_eq!(repo.git(&["status", "--porcelain", "--untracked-files=all"]), "");
        assert!(gone(&sleeper), "a process of the pre-commit check remains");
        let git_dir = repo.root.join(repo.git(&["rev-parse", "--git-dir"]));
        let locks: Vec<String> = fs::read_dir(&git_dir)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .filter(|name| name.ends_with(".lock"))
            .collect();
        assert!(locks.is_empty(), "a lock remains: {locks:?}");
        let context = as_limited(&context, 2);
        let message = as_limited(&message, 2);
        assert_eq!(
            context,
            format!(
                "ハーネスを v0.0.2-probe に自動でバージョンアップしようとした（v0.0.1-probe から）が、commit が 2 秒（上限）で終わらなかった（commit 前のチェックが長いと起きる。チェックのプロセスは停止した）ため、バージョンアップした変更はステージごと戻した。clone はバージョンアップの前の状態で、git pull を妨げない（理由の全文は {SHOWN}）。同じバージョンは次のセッションの開始では試さず、知らせるだけにする（新しい Release が出たら、また試す）。手動でバージョンアップするときは、harness sync --to v0.0.2-probe を実行し、「次にすること」が template apply を挙げていたら実行してから commit する。commit 前のチェックが失敗するときは、表示された内容を直す"
            )
        );
        assert_eq!(message, context);
        let record = as_limited(&repo.record().expect("record"), 2);
        assert!(
            record.contains("\n理由: commit が 2 秒（上限）で終わらなかった（"),
            "{record}"
        );
        // The start of the next session with the same version: it tells without raising (the sync stand-in must not run),
        // and the check before the commit is not run again. A newer Release is another step, so it raises again (and fails again here).
        let never = |_: &Path, _: &str| -> Synced { panic!("upgraded to the same version again") };
        let note = upgrade_unless_origin_is_newer(
            &Upgrade::new(&repo.root, "v0.0.1-probe", "v0.0.2-probe", Lang::Ja),
            true,
            &never,
            far(),
        );
        let note = (as_limited(&note.0, 2), as_limited(&note.1, 2));
        assert!(
            note.0.starts_with(
                "ハーネスの新しい Release v0.0.2-probe がある（固定は v0.0.1-probe）。前の自動のバージョンアップ（v0.0.1-probe → v0.0.2-probe。"
            ) && note.0.contains("）が commit が 2 秒（上限）で終わらなかった（")
                && note.0.contains(&format!("理由の全文は {SHOWN}）。手動でバージョンアップするときは、harness sync --to v0.0.2-probe を実行し")),
            "{}",
            note.0
        );
        assert_eq!(note.1, note.0);
        assert_eq!(repo.git(&["status", "--porcelain", "--untracked-files=all"]), "");
        let newer = upgrade_unless_origin_is_newer(
            &Upgrade::new(&repo.root, "v0.0.1-probe", "v0.0.3-probe", Lang::Ja),
            true,
            &Repo::bump,
            limited(2),
        );
        let newer = as_limited(&newer.0, 2);
        assert!(newer.contains("commit が 2 秒（上限）で終わらなかった（"), "{}", newer);
        assert!(
            repo.record()
                .unwrap()
                .contains("バージョンアップ: v0.0.1-probe → v0.0.3-probe\n"),
            "did not record the failure of the new version"
        );
    }

    /// The success notice names `template apply` when the output of the upgrading sync did (the seeds are behind), and only
    /// then. The seeds themselves are not written.
    #[test]
    fn the_success_notice_names_template_apply_only_when_the_new_sync_did() {
        fn behind(root: &Path, latest: &str) -> Synced {
            Repo::bump(root, latest);
            let step = Seeds::Behind { unapplied: Vec::new() }.step().unwrap();
            Synced::Exited(0, step.join("\n"))
        }
        fn unapplied_only(root: &Path, latest: &str) -> Synced {
            Repo::bump(root, latest);
            let step = Seeds::Unapplied(vec!["AGENTS.md".to_string()]).step().unwrap();
            Synced::Exited(0, step.join("\n"))
        }
        // Passing example: the sync said the seeds are behind. Failing examples: it named only files it cannot apply, or
        // said nothing.
        let rows: [(SyncRunner, bool); 3] = [(&behind, true), (&unapplied_only, false), (&Repo::bump, false)];
        for (sync, named) in rows {
            let repo = Repo::new();
            let (context, message) = update(
                &Upgrade::new(&repo.root, "v0.0.1-probe", "v0.0.2-probe", Lang::Ja),
                true,
                sync,
                far(),
            );
            for notice in [&context, &message] {
                assert!(notice.contains("commit した"), "{notice}");
                assert_eq!(notice.contains(APPLY_STEP), named, "{notice}");
            }
        }
    }

    #[test]
    fn quick_pre_commit_is_committed() {
        // Passing example: if the check before the commit is shorter than the limit, commit and leave no record (the
        // previous record is also deleted).
        let repo = Repo::new();
        repo.pre_commit("sleep 1");
        let head = repo.git(&["rev-parse", "HEAD"]);
        let (context, _) = update(
            &Upgrade::new(&repo.root, "v0.0.1-probe", "v0.0.2-probe", Lang::Ja),
            true,
            &Repo::bump,
            limited(5),
        );
        assert_ne!(
            repo.git(&["rev-parse", "HEAD"]),
            head,
            "did not commit with a check shorter than the limit: {context}"
        );
        assert!(
            context.starts_with("ハーネスを v0.0.2-probe にバージョンアップして commit した"),
            "{context}"
        );
        assert_eq!(repo.record(), None);
    }

    #[test]
    fn foreign_lock_is_left_alone() {
        // Failing example: an index.lock that existed before the upgrade (another process's) is not deleted. Report why
        // git stopped and put it in the record.
        let repo = Repo::new();
        let git_dir = repo.root.join(repo.git(&["rev-parse", "--git-dir"]));
        let lock = git_dir.join("index.lock");
        fs::write(&lock, "ほかのプロセスの lock\n").unwrap();
        let (context, _) = update(
            &Upgrade::new(&repo.root, "v0.0.1-probe", "v0.0.2-probe", Lang::Ja),
            true,
            &Repo::bump,
            limited(5),
        );
        assert_eq!(
            fs::read_to_string(&lock).ok().as_deref(),
            Some("ほかのプロセスの lock\n"),
            "deleted the lock of another process"
        );
        assert!(context.contains("が、git add できなかった（"), "{context}");
        // The revert needs the same index.lock, so it cannot put the file back: the notice says what is left, and the record is not marked as put
        // back (the next session tells it as a commit that could not be made, as before).
        assert!(
            context.contains("。バージョンアップの前の状態に戻そうとしたが戻せなかった（")
                && context.contains(&format!("変更が残っているパス: {}）", pin::CONF_D)),
            "{context}"
        );
        let record = repo.record().unwrap();
        assert!(record.contains("index.lock") && !record.contains("戻した:"), "{record}");
        assert!(pending(&repo.root).is_some_and(|note| note.starts_with("前のセッションの自動のバージョンアップ（")));
    }

    #[test]
    fn commit_stopped_with_sigkill_loses_only_its_own_locks() {
        // Failing example: the git that holds the locks cannot act on SIGTERM and survives the grace period, so the
        // group is stopped with SIGKILL and the locks stay behind. Only the locks of this commit (index.lock, and the
        // temporary index of the stopped pid) are deleted and named in the notice; a lock of another name that was
        // already there is left alone. The pre-commit stops its parent git with SIGSTOP (a stopped process does not
        // act on the SIGTERM pending for it; the test process's own signal dispositions are not touched, because the
        // tests that run in parallel launch children that must end on SIGTERM).
        let repo = Repo::new();
        let sleeper = repo.marked_sleep("stopped-git");
        repo.pre_commit(&format!("kill -STOP $PPID\n\"{}\" 600", sleeper.display()));
        let git_dir = repo.root.join(repo.git(&["rev-parse", "--git-dir"]));
        let other = git_dir.join("next-index-424242.lock");
        fs::write(&other, "ほかのプロセスの lock\n").unwrap();
        let head = repo.git(&["rev-parse", "HEAD"]);
        // The grace between SIGTERM and SIGKILL is 1 second, not the production 10 seconds (the stopped git never answers
        // SIGTERM, so the whole grace is waited for); the deadline is made from the same grace.
        let grace = 1;
        let (context, message) = update(
            &Upgrade {
                grace,
                ..Upgrade::new(&repo.root, "v0.0.1-probe", "v0.0.2-probe", Lang::Ja)
            },
            true,
            &Repo::bump,
            limited_with_grace(grace, 2),
        );
        assert_eq!(
            repo.git(&["rev-parse", "HEAD"]),
            head,
            "committed although stopped by SIGKILL"
        );
        assert_eq!(repo.git(&["status", "--porcelain", "--untracked-files=all"]), "");
        assert!(gone(&sleeper), "a process of the pre-commit check remains");
        assert!(
            !git_dir.join("index.lock").exists(),
            "the index.lock of this commit remains"
        );
        assert_eq!(
            fs::read_to_string(&other).ok().as_deref(),
            Some("ほかのプロセスの lock\n"),
            "deleted the temporary index of another pid"
        );
        let leftovers: Vec<String> = fs::read_dir(&git_dir)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .filter(|name| name.ends_with(".lock") && name != "next-index-424242.lock")
            .collect();
        assert!(leftovers.is_empty(), "a lock of this commit remains: {leftovers:?}");
        // The notice names what was deleted: index.lock, then the temporary index of the stopped pid (not the other one).
        let context = as_limited(&context, 2);
        let message = as_limited(&message, 2);
        let (head_part, removed_part) = context
            .split_once("。残った ")
            .unwrap_or_else(|| panic!("the deleted locks are not reported: {context}"));
        assert!(
            head_part.ends_with(&forced_note()) && head_part.contains("commit が 2 秒（上限）で終わらなかった（"),
            "{context}"
        );
        let (names, _) = removed_part
            .split_once(" を削除した")
            .unwrap_or_else(|| panic!("wording for the deleted locks: {context}"));
        let named: Vec<&str> = names.split(&crate::agents::sync::list_separator()).collect();
        assert_eq!(named.len(), 2, "{context}");
        assert_eq!(named[0], "index.lock", "{context}");
        assert!(
            named[1].starts_with("next-index-") && named[1].ends_with(".lock") && !named[1].contains("424242"),
            "{context}"
        );
        assert_eq!(message, context);
        assert!(
            as_limited(&repo.record().expect("record"), 2).contains("\n理由: commit が 2 秒（上限）で終わらなかった（")
        );
    }

    #[test]
    fn the_commit_error_names_the_reason() {
        // Passing example: the reason given is in the text. Failing example: a different reason is not (the text is not fixed).
        let text = commit_error("hook failed");
        assert!(text.contains("hook failed"), "{text}");
        assert!(!text.contains("other"), "{text}");
    }
}
