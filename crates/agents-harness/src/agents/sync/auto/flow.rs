//! Which flow upgrades at session start: only the push flow. The PR flow, and a flow that cannot be read, only give a notice, in every clone (→
//! docs/decisions/sync.md#pr-の形ではセッションの開始時に自動ではバージョンアップせずorganizer-が-pr-で取り込む).

use std::time::Instant;

use super::origin::newer_pin_on;
use super::update::{SyncRunner, upgrade_unless_origin_is_newer};
use super::{Notice, Upgrade, both};
use crate::msg;
use crate::tasks::core::flow::{Flow, Setting};
use crate::tasks::io::github::default_branch;

/// The upgrade of the push flow, or the notice of the other cases. `setting` is the committed `[tasks]` (`committed_setting`).
pub(super) fn upgrade_by_flow(
    upgrade: &Upgrade,
    setting: Result<Setting, String>,
    enabled: bool,
    run_sync: SyncRunner,
    deadline: Instant,
) -> Notice {
    match setting {
        Ok(Setting { flow: Flow::Push, .. }) => upgrade_unless_origin_is_newer(upgrade, enabled, run_sync, deadline),
        Ok(Setting { flow: Flow::Pr, .. }) => upgrade.pr_flow_notice(enabled),
        Err(why) => both(msg!(
            "sync.auto.flow_unreadable",
            "{head}。設定 [tasks] を読めない（{why}）ので、作業の流れが分からず、自動ではバージョンアップしない。ここで sync --to を打たず、Organizer（置かないリポジトリでは持ち主）に伝える",
            head = upgrade.head,
            why = why
        )),
    }
}

impl Upgrade<'_> {
    /// The notice of the PR flow. Nothing is written, staged or committed. If origin's default branch already holds a newer pin, it says to take that
    /// in; otherwise who brings the Release in (`enabled` is `[harness] auto_update`). No sentence tells a Worker to run `sync --to`, and none says to rebase.
    fn pr_flow_notice(&self, enabled: bool) -> Notice {
        let newer = default_branch(self.root)
            .ok()
            .and_then(|branch| newer_pin_on(self.root, branch, self.fixed));
        if let Some((branch, theirs)) = newer {
            return both(msg!(
                "sync.auto.pr_origin_newer",
                "{head}。origin の {branch} の固定は {theirs} で、この clone の固定より新しい。PR の形ではここでバージョンアップしない。{branch} に居れば git pull --ff-only で取り込む。\
                 Issue の branch で作業中なら、何もせず、次の担当の始めに {branch} を取り込んで受け取る",
                head = self.head,
                branch = branch,
                theirs = theirs
            ));
        }
        if enabled {
            both(msg!(
                "sync.auto.pr_flow",
                "{head}。PR の形（設定 [tasks] flow）では、セッションの開始時に自動ではバージョンアップしない。Organizer（置かないリポジトリでは持ち主）が、branch で取り込んで PR で既定のブランチに入れる。\
                 Worker は何もしない（ここで sync --to を打たない）",
                head = self.head
            ))
        } else {
            both(msg!(
                "sync.auto.pr_flow_disabled",
                "{head}。PR の形（設定 [tasks] flow）では、セッションの開始時に自動ではバージョンアップしない。[harness] auto_update = false なので、Organizer（置かないリポジトリでは持ち主）も、\
                 ユーザの指示が無ければ取り込まない。Worker は何もしない（ここで sync --to を打たない）",
                head = self.head
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::agents::sync::auto::Synced;
    use crate::agents::sync::auto::fixture::{Repo, far};
    use crate::config;
    use crate::i18n::Lang;
    use crate::tasks::io::github::committed_setting;

    const HEAD: &str = "ハーネスの新しい Release v0.0.2-probe がある（固定は v0.0.1-probe）。";

    fn never(_root: &Path, _latest: &str) -> Synced {
        panic!("started sync in a situation where it must not upgrade")
    }

    /// A clone whose committed settings end with `tasks` (the text of the section, or nothing for a repository that writes none).
    fn clone_with(tasks: &str) -> Repo {
        let repo = Repo::new();
        repo.write(
            config::load::CONFIG_REL,
            &format!("[language]\nrepository = \"ja\"\n{tasks}"),
        );
        repo.git(&["add", "--", config::load::CONFIG_REL]);
        repo.git(&["commit", "-q", "--allow-empty", "-m", "流れ"]);
        repo
    }

    fn run(repo: &Repo, enabled: bool, sync: SyncRunner) -> String {
        let upgrade = Upgrade::new(&repo.root, "v0.0.1-probe", "v0.0.2-probe", Lang::Ja);
        let (context, message) = upgrade_by_flow(&upgrade, committed_setting(&repo.root), enabled, sync, far());
        assert_eq!(context, message);
        context
    }

    /// Nothing was written, staged or committed.
    fn untouched(repo: &Repo, head: &str) {
        assert_eq!(repo.git(&["rev-parse", "HEAD"]), head);
        assert_eq!(repo.git(&["status", "--porcelain"]), "");
    }

    // Passing example: the push flow upgrades and commits. Failing examples: the PR flow (written, or by default), on the default branch or an
    // Issue's branch, does not start the sync.
    #[test]
    fn only_the_push_flow_upgrades_at_session_start() {
        let push = clone_with("[tasks]\nflow = \"push\"\n");
        let head = push.git(&["rev-parse", "HEAD"]);
        let (context, _) = upgrade_by_flow(
            &Upgrade::new(&push.root, "v0.0.1-probe", "v0.0.2-probe", Lang::Ja),
            committed_setting(&push.root),
            true,
            &Repo::bump,
            far(),
        );
        assert_ne!(push.git(&["rev-parse", "HEAD"]), head, "{context}");

        for tasks in ["", "[tasks]\nflow = \"pr\"\n"] {
            for branch in ["main", "issue-1"] {
                let repo = clone_with(tasks);
                repo.git(&["checkout", "-q", "-B", branch]);
                let head = repo.git(&["rev-parse", "HEAD"]);
                let said = run(&repo, true, &never);
                assert_eq!(
                    said,
                    format!(
                        "{HEAD}PR の形（設定 [tasks] flow）では、セッションの開始時に自動ではバージョンアップしない。Organizer（置かないリポジトリでは持ち主）が、branch で取り込んで PR で既定のブランチに入れる。\
                         Worker は何もしない（ここで sync --to を打たない）"
                    )
                );
                untouched(&repo, &head);
                let off = run(&repo, false, &never);
                assert!(
                    off.contains("auto_update = false") && off.contains("ユーザの指示が無ければ取り込まない"),
                    "{off}"
                );
                untouched(&repo, &head);
            }
        }
    }

    // A flow that cannot be read does not upgrade (a passing example of the readable push flow is above).
    #[test]
    fn a_flow_that_cannot_be_read_does_not_upgrade() {
        let repo = clone_with("[tasks]\nflow = \"pushh\"\n");
        let head = repo.git(&["rev-parse", "HEAD"]);
        let said = run(&repo, true, &never);
        assert!(said.starts_with(&format!("{HEAD}設定 [tasks] を読めない（")), "{said}");
        untouched(&repo, &head);
    }

    // On an Issue's branch in a clone with no origin/HEAD, the pin read is the one of origin/main, not the one of the branch's upstream. Failing
    // example: the same clone while origin/main holds the same pin says who brings the Release in.
    #[test]
    fn a_newer_pin_on_the_default_branch_is_told_without_rebase() {
        let repo = clone_with("");
        let origin = repo.with_origin();
        repo.git(&["remote", "set-head", "origin", "--delete"]);
        repo.git(&["checkout", "-q", "-b", "issue-1"]);
        repo.git(&["push", "-q", "-u", "origin", "issue-1"]);
        let head = repo.git(&["rev-parse", "HEAD"]);
        let same = run(&repo, true, &never);
        assert!(
            same.contains("Organizer（置かないリポジトリでは持ち主）が、branch で"),
            "{same}"
        );
        repo.advance_origin_pin(&origin, "v0.0.2-probe");
        for enabled in [true, false] {
            assert_eq!(
                run(&repo, enabled, &never),
                format!(
                    "{HEAD}origin の main の固定は v0.0.2-probe で、この clone の固定より新しい。PR の形ではここでバージョンアップしない。main に居れば git pull --ff-only で取り込む。\
                     Issue の branch で作業中なら、何もせず、次の担当の始めに main を取り込んで受け取る"
                )
            );
        }
        untouched(&repo, &head);
    }
}
