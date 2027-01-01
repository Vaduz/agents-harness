//! The PR flow of `harness tasks` (`[tasks] flow = "pr"`; → docs/decisions/tasks.md#worker-の作業の流れは設定で選びpr-の形では-gh-を-organizer-が直接打つ): assign, report, send back, report again, merge on the remote side, accept; the
//! refusals the machine makes on the way, each beside the example that goes through; and the same commands in the push flow, which are what they have always been. `gh` is a fake that answers from files the case writes and logs what it was asked, so
//! the case can show that the harness only reads from GitHub.

use std::fs;
use std::path::{Path, PathBuf};

use crate::agent_world::{Agent, Kind, World, wait_until};
use crate::common::git;
use crate::organizer_clone::{commit, events, log_file, names, organizer_clone, worker_clone};

/// Like the `gh` of a cloud session: what asks GraphQL (`gh auth status`, `gh pr …`, `gh issue …`) is refused, and `gh api` answers over REST, for `--hostname github.com` and the repository of the origin only.
const FAKE_GH: &str = r#"#!/bin/sh
D="$(cd "$(dirname "$0")" && pwd)/gh-state"
echo "$*" >> "$D/log"
[ "$1 $2 $3 $4 $5" = "api --hostname github.com --method GET" ] || { echo "HTTP 403: GitHub GraphQL is not available" >&2; exit 1; }
[ "$(cat "$D/auth" 2>/dev/null || echo 0)" = 0 ] || { echo "gh: Bad credentials (HTTP 401)" >&2; exit 1; }
case "$6 $7" in
  "repos/o/site --silent") ;;
  "repos/o/site/pulls -f") cat "$D/list-${8#head=o:}.json" 2>/dev/null || echo '[]' ;;
  "repos/o/site/pulls/"*) cat "$D/view-${6##*/}.json" ;;
  "repos/o/site/issues/"*) cat "$D/comments.json" 2>/dev/null || echo '[]' ;;
  *) echo "gh: Not Found (HTTP 404)" >&2; exit 1 ;;
esac
"#;

const REMOTE_URL: &str = "https://github.com/o/site.git";

/// The world of the PR flow: the Organizer's clone with `[tasks]` committed (so are its Workers' clones), the origin that reads as GitHub's, a fake `gh`, and the two fake agents.
pub(crate) struct Pr {
    pub(crate) world: World,
    pub(crate) organizer: Agent,
    pub(crate) worker: Agent,
    pub(crate) site2: PathBuf,
    pub(crate) bare: PathBuf,
}

pub(crate) fn pr_world(label: &str, tasks: &str, github: bool) -> Option<Pr> {
    let mut world = World::new(label)?;
    let site = organizer_clone(&world, "site");
    let bare = world.scratch.path.join("remote-site.git");
    fs::create_dir_all(site.join(".config")).unwrap();
    fs::write(site.join(".config/agent-harness.toml"), tasks).unwrap();
    commit(&site, "settings");
    git(&site, &["push", "-q", "origin", "main"]);
    let site2 = worker_clone(&world, &site, 2);
    if github {
        for clone in [&site, &site2] {
            // `insteadOf` sends the address that reads as GitHub's to the local bare repository, so the commands see an origin on GitHub and git still reaches a repository.
            git(clone, &["config", "remote.origin.url", REMOTE_URL]);
            git(
                clone,
                &["config", &format!("url.{}.insteadOf", bare.display()), REMOTE_URL],
            );
        }
    }
    fs::create_dir_all(world.scratch.path.join("bin/gh-state")).unwrap();
    crate::common::write_exec(&world.scratch.path.join("bin/gh"), FAKE_GH);
    let organizer = world.agent(Kind::Claude, "t", "a81b0311-aaaa-bbbb", Some("organizer"), &site);
    let worker = world.agent(Kind::Claude, "t", "b92c1422-aaaa-bbbb", Some("worker"), &site2);
    Some(Pr {
        world,
        organizer,
        worker,
        site2,
        bare,
    })
}

impl Pr {
    pub(crate) fn gh_state(&self) -> PathBuf {
        self.world.scratch.path.join("bin/gh-state")
    }

    /// What the fake `gh` says of the pull requests of `branch` (and of the number, for the pull request asked by its number).
    pub(crate) fn say_pr(&self, branch: &str, number: u64, state: &str, head: &str, title: &str, body: &str) {
        let (state, merged_at) = match state {
            "OPEN" => ("open", None),
            "MERGED" => ("closed", Some("2026-12-25T04:42:41Z")),
            _ => ("closed", None),
        };
        let one = serde_json::json!({
            "number": number, "state": state, "merged_at": merged_at, "title": title, "body": body,
            "head": {"sha": head, "ref": branch, "repo": {"full_name": "o/site"}},
            "base": {"ref": "main", "repo": {"full_name": "o/site"}}
        });
        fs::write(
            self.gh_state().join(format!("list-{branch}.json")),
            serde_json::json!([one]).to_string(),
        )
        .unwrap();
        fs::write(self.gh_state().join(format!("view-{number}.json")), one.to_string()).unwrap();
    }

    pub(crate) fn head(&self) -> String {
        let out = git(&self.site2, &["rev-parse", "HEAD"]);
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    }

    /// The bodies of the messages sent to `agent`, oldest first, in one text.
    fn bodies_to(&self, agent: &Agent) -> String {
        self.world
            .messages()
            .iter()
            .filter(|message| message["to"] == agent.ident())
            .filter_map(|message| message["body"].as_str().map(str::to_string))
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub(crate) fn asked_of_gh(&self) -> String {
        fs::read_to_string(self.gh_state().join("log")).unwrap_or_default()
    }

    /// A commit on a branch of the Worker's clone, pushed.
    pub(crate) fn work_on(&self, branch: &str, file: &str) {
        if git_ok(
            &self.site2,
            &["rev-parse", "--verify", "-q", &format!("refs/heads/{branch}")],
        ) {
            git(&self.site2, &["switch", "-q", branch]);
        } else {
            git(&self.site2, &["switch", "-q", "-c", branch]);
        }
        fs::write(self.site2.join(file), "x\n").unwrap();
        commit(&self.site2, file);
        git(&self.site2, &["push", "-q", "origin", branch]);
    }

    /// What the remote side does when the Organizer merges the pull request on GitHub: the branch lands on the default branch of the bare repository as one commit (`squash`) or with a merge commit, and the branch is deleted.
    fn merge_on_origin(&self, branch: &str, method: &str) {
        let merger = self.world.scratch.path.join("merger");
        if !merger.exists() {
            git(
                &self.world.scratch.path,
                &["clone", "-q", self.bare.to_str().unwrap(), merger.to_str().unwrap()],
            );
        }
        git(&merger, &["fetch", "-q", "origin"]);
        git(&merger, &["switch", "-q", "main"]);
        git(&merger, &["merge", "-q", "--ff-only", "origin/main"]);
        let who = ["-c", "user.name=t", "-c", "user.email=t@t"];
        let mut merge = who.to_vec();
        let source = format!("origin/{branch}");
        if method == "squash" {
            merge.extend(["merge", "-q", "--squash", &source]);
            git(&merger, &merge);
            let mut done = who.to_vec();
            done.extend(["commit", "-q", "-m", "squashed"]);
            git(&merger, &done);
        } else {
            merge.extend(["merge", "-q", "--no-ff", "-m", "merged", &source]);
            git(&merger, &merge);
        }
        git(&merger, &["push", "-q", "origin", "main"]);
        git(&merger, &["push", "-q", "origin", "--delete", branch]);
    }
}

fn git_ok(dir: &Path, args: &[&str]) -> bool {
    crate::common::git_unchecked(dir, args).status.success()
}

pub(crate) fn assign(pr: &Pr) {
    let (code, out) = pr.organizer.run("tasks assign 712 --worker 2");
    assert_eq!(code, 0, "{out}");
    assert!(wait_until(|| pr.worker.received().len() == 1));
}

const TITLE: &str = "fix: sample（#712）";
/// The title of a repository that writes its text on GitHub in English: a report takes it as it takes the Japanese form.
pub(crate) const ENGLISH_TITLE: &str = "fix: sample (#712)";
pub(crate) const BODY: &str = "The body.\n\nFix #712\n";

#[test]
fn an_assignment_in_the_pr_flow_records_the_flow_and_one_that_cannot_make_a_pull_request_is_refused_before_anything_is_sent()
 {
    let Some(pr) = pr_world("pr-assign", "[tasks]\nflow = \"pr\"\nmerge_method = \"merge\"\n", true) else {
        return;
    };
    // Failing: `gh` cannot read the repository (its token is refused). Nothing is sent or written, and the reason says what GitHub answered and names the way to the push flow.
    fs::write(pr.gh_state().join("auth"), "1").unwrap();
    let (code, out) = pr.organizer.run("tasks assign 712 --worker 2");
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("flow = \"push\"") && out.contains("[tasks]"), "{out}");
    assert!(out.contains("HTTP 401"), "{out}");
    assert!(events(&pr.world).is_empty() && pr.worker.received().is_empty());
    // Passing: it reads the repository, while `gh auth status` is refused as in a cloud session. The task keeps the flow and the way to merge it was assigned under, and the message tells the Worker the flow.
    fs::write(pr.gh_state().join("auth"), "0").unwrap();
    assign(&pr);
    let logged = events(&pr.world);
    assert_eq!(
        (logged[0]["flow"].as_str(), logged[0]["merge_method"].as_str()),
        (Some("pr"), Some("merge"))
    );
    let told = pr.bodies_to(&pr.worker);
    assert!(told.contains("Fix #712") && told.contains("gh pr create"), "{told}");
}

#[test]
fn an_origin_that_is_not_github_stops_an_assignment_in_the_pr_flow_and_the_push_flow_is_untouched_by_it() {
    // The origin is a local path (as in a repository that is not on GitHub).
    let Some(local) = pr_world("pr-local", "[tasks]\nflow = \"pr\"\n", false) else {
        return;
    };
    let (code, out) = local.organizer.run("tasks assign 712 --worker 2");
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("GitHub") && out.contains("flow = \"push\""), "{out}");
    assert!(events(&local.world).is_empty());
    // Passing: the same repository in the push flow assigns, and the line it writes has no key of the PR flow (a harness that does not know the keys reads it).
    let Some(push) = pr_world("pr-push", "[tasks]\nflow = \"push\"\n", false) else {
        return;
    };
    assign(&push);
    let line = &events(&push.world)[0];
    assert!(
        line.get("flow").is_none() && line.get("merge_method").is_none(),
        "{line}"
    );
    let (code, out) = push.organizer.run("tasks assign 713 --worker 2");
    assert_eq!(code, 1, "{out}");
}

#[test]
fn a_repository_that_writes_no_flow_works_in_the_pr_flow_and_the_push_flow_is_what_it_writes() {
    // Passing example: the settings say nothing about `[tasks]`, the origin reads as GitHub's and `gh` reads the repository: the assignment is recorded in the PR flow, squashed (the defaults), and the message tells the Worker to open a pull request.
    let Some(unset) = pr_world("pr-unset", "", true) else {
        return;
    };
    assign(&unset);
    let logged = events(&unset.world);
    assert_eq!(
        (logged[0]["flow"].as_str(), logged[0]["merge_method"].as_str()),
        (Some("pr"), Some("squash"))
    );
    assert!(unset.bodies_to(&unset.worker).contains("gh pr create"));
    // Failing example: the same unset settings with an origin that is not on GitHub (a derived repository that does not use GitHub): nothing is sent or written, and the reason names the line that keeps the push flow. The pair of it is
    // `flow = "push"` written, which assigns (the test above).
    let Some(local) = pr_world("pr-unset-local", "", false) else {
        return;
    };
    let (code, out) = local.organizer.run("tasks assign 712 --worker 2");
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("GitHub") && out.contains("flow = \"push\""), "{out}");
    assert!(events(&local.world).is_empty() && local.worker.received().is_empty());
}

#[test]
fn a_report_in_the_pr_flow_is_refused_at_each_thing_that_is_wrong_and_goes_through_when_all_are_right() {
    let Some(pr) = pr_world("pr-report", "[tasks]\nflow = \"pr\"\n", true) else {
        return;
    };
    assign(&pr);
    let report = |text: &str| {
        let (code, out) = pr.worker.run("tasks report --summary 終わった");
        assert_eq!(code, 1, "{text}: {out}");
        assert!(out.contains(text), "{text}: {out}");
    };
    // On the default branch (clean, and everything is on a remote).
    report("main");
    // A branch with a commit that is pushed, and no pull request.
    pr.work_on("issue-712", "a.txt");
    report("gh pr create");
    // A pull request whose title does not name the Issue, then one with no keyword in the body, then one at another head.
    let head = pr.head();
    pr.say_pr("issue-712", 5, "OPEN", &head, "fix: sample", BODY);
    report("(#712)");
    pr.say_pr("issue-712", 5, "OPEN", &head, TITLE, "Mentions #712.");
    report("Fix #712");
    pr.say_pr(
        "issue-712",
        5,
        "OPEN",
        "0000000000000000000000000000000000000000",
        TITLE,
        BODY,
    );
    report("#5");
    // The default branch moved on after the branch was cut: the branch does not hold its tip, and the refusal says to merge it, not to rebase.
    pr.say_pr("issue-712", 5, "OPEN", &head, TITLE, BODY);
    pr.merge_on_origin("issue-712", "squash");
    pr.work_on("issue-712", "b.txt");
    let head = pr.head();
    pr.say_pr("issue-712", 5, "OPEN", &head, TITLE, BODY);
    report("origin/main");
    // Passing: the branch merged the default branch in and pushed (a normal push, no force), and the pull request is at the head.
    git(&pr.site2, &["fetch", "-q", "origin"]);
    git(
        &pr.site2,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "merge",
            "-q",
            "-m",
            "follow",
            "origin/main",
        ],
    );
    git(&pr.site2, &["push", "-q", "origin", "issue-712"]);
    let head = pr.head();
    pr.say_pr("issue-712", 5, "OPEN", &head, TITLE, BODY);
    // An untracked file holds the report back also with the setting that hides it from `git status`; without the file, the
    // same setting holds nothing back.
    git(&pr.site2, &["config", "status.showUntrackedFiles", "no"]);
    fs::write(pr.site2.join("scratch.txt"), "x").unwrap();
    report("not committed");
    fs::remove_file(pr.site2.join("scratch.txt")).unwrap();
    let (code, out) = pr.worker.run("tasks report --summary 終わった");
    assert_eq!(code, 0, "{out}");
    assert!(wait_until(|| pr.organizer.received().len() == 1));
    let reported = &events(&pr.world)[1];
    assert_eq!(
        (reported["pr"].as_u64(), reported["branch"].as_str()),
        (Some(5), Some("issue-712"))
    );
    let told = pr.bodies_to(&pr.organizer);
    assert!(told.contains("PR #5") && told.contains("issue-712"), "{told}");
    // The harness only read from GitHub.
    let asked = pr.asked_of_gh();
    assert!(
        asked
            .lines()
            .all(|line| line.starts_with("api ") && line.contains(" --method GET ")),
        "{asked}"
    );
}

fn full_round(label: &str, method: &str, title: &str) {
    let tasks = format!("[tasks]\nflow = \"pr\"\nmerge_method = \"{method}\"\n");
    let Some(pr) = pr_world(label, &tasks, true) else {
        return;
    };
    assign(&pr);
    // A clean clone is put back on the default branch with the setting that hides untracked files, too.
    git(&pr.site2, &["config", "status.showUntrackedFiles", "no"]);
    pr.work_on("issue-712", "a.txt");
    let head = pr.head();
    pr.say_pr("issue-712", 5, "OPEN", &head, title, BODY);
    let (code, out) = pr.worker.run("tasks report --summary 終わった");
    assert_eq!(code, 0, "{out}");
    assert!(wait_until(|| pr.organizer.received().len() == 1));
    // Sent back: the message names the pull request and its address, and the task is working again.
    let (code, out) = pr.organizer.run("tasks reject 712 --reason '例が足りない'");
    assert_eq!(code, 0, "{out}");
    assert!(wait_until(|| pr.worker.received().len() == 2));
    let said = pr.bodies_to(&pr.worker);
    assert!(
        said.contains("PR #5") && said.contains("https://github.com/o/site/pull/5"),
        "{said}"
    );
    assert_eq!(names(&pr.world), ["assigned", "reported", "rejected"]);
    pr.work_on("issue-712", "b.txt");
    let head = pr.head();
    pr.say_pr("issue-712", 5, "OPEN", &head, title, BODY);
    let (code, out) = pr.worker.run("tasks report --summary 直した");
    assert_eq!(code, 0, "{out}");
    assert!(wait_until(|| pr.organizer.received().len() == 2));
    // Accept before the merge: refused, and the record is as it was.
    let (code, out) = pr.organizer.run("tasks accept 712");
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("merge"), "{out}");
    assert_eq!(names(&pr.world).len(), 4);
    // The merge on the remote side, then the acceptance.
    pr.merge_on_origin("issue-712", method);
    pr.say_pr("issue-712", 5, "MERGED", &head, title, BODY);
    let (code, out) = pr.organizer.run("tasks accept 712");
    assert_eq!(code, 0, "{out}");
    assert_eq!(names(&pr.world).last().map(String::as_str), Some("accepted"));
    // The Worker's clone: on the default branch at its tip, no merged branch, nothing on no remote, a tree `workers remove` does not hold back.
    let at = |args: &[&str]| {
        String::from_utf8(git(&pr.site2, args).stdout)
            .unwrap()
            .trim()
            .to_string()
    };
    assert_eq!(at(&["branch", "--show-current"]), "main");
    assert_eq!(at(&["rev-parse", "HEAD"]), at(&["rev-parse", "origin/main"]));
    assert_eq!(at(&["branch", "--list", "issue-712"]), "");
    assert_eq!(at(&["rev-list", "--count", "HEAD", "--not", "--remotes"]), "0");
    assert_eq!(at(&["status", "--porcelain"]), "");
    // Still only read from GitHub.
    assert!(!pr.asked_of_gh().contains(" merge "), "{}", pr.asked_of_gh());
}

#[test]
fn a_round_in_the_pr_flow_with_a_squash_leaves_the_workers_clone_at_the_default_branch_with_nothing_left() {
    full_round("pr-round-squash", "squash", TITLE);
}

#[test]
fn a_round_in_the_pr_flow_with_a_merge_commit_leaves_the_workers_clone_at_the_default_branch_with_nothing_left() {
    full_round("pr-round-merge", "merge", ENGLISH_TITLE);
}

#[test]
fn a_head_that_moved_after_the_report_is_accepted_only_by_naming_the_merged_head_the_sentence_names() {
    // The case of 2026-12-06: reported at one head, the branch moved without a `reject`, and the later head was merged.
    // Failing: no name, a name that is not the merged head (a record is not written in either), `--head` in the push flow. Passing: the command the refusal prints, typed as it is; a head that did not move, with and without the name.
    let Some(pr) = pr_world("pr-moved-head", "[tasks]\nflow = \"pr\"\n", true) else {
        return;
    };
    assign(&pr);
    pr.work_on("issue-712", "a.txt");
    let reported = pr.head();
    pr.say_pr("issue-712", 5, "OPEN", &reported, TITLE, BODY);
    let (code, out) = pr.worker.run("tasks report --summary 終わった");
    assert_eq!(code, 0, "{out}");
    assert!(wait_until(|| pr.organizer.received().len() == 1));
    pr.work_on("issue-712", "b.txt");
    let merged = pr.head();
    assert_ne!(merged, reported);
    pr.merge_on_origin("issue-712", "squash");
    pr.say_pr("issue-712", 5, "MERGED", &merged, TITLE, BODY);
    let before = names(&pr.world);
    // No name: refused, and the sentence names the command that is accepted.
    let (code, out) = pr.organizer.run("tasks accept 712");
    assert_eq!(code, 1, "{out}");
    let command = format!("harness tasks accept 712 --head {}", &merged[..12]);
    assert!(out.contains(&command), "{out}");
    assert_eq!(names(&pr.world), before);
    // Another head, too short, or not hex: refused, nothing written.
    let other = format!("tasks accept 712 --head {}", &reported[..12]);
    let (code, out) = pr.organizer.run(&other);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains(&reported[..12]) && out.contains(&merged[..12]), "{out}");
    for bad in ["abc123", "zzzzzzzzzzzz"] {
        let (code, out) = pr.organizer.run(&format!("tasks accept 712 --head {bad}"));
        assert_eq!(code, 2, "{out}");
    }
    assert_eq!(names(&pr.world), before);
    // `--check` plans it and writes nothing.
    let (code, out) = pr
        .organizer
        .run(&format!("tasks accept 712 --head {} --check", &merged[..12]));
    assert_eq!(code, 0, "{out}");
    assert_eq!(names(&pr.world), before);
    // The command the sentence names, as it is: accepted, and the clone is returned as for any merged task.
    let (code, out) = pr.organizer.run(command.strip_prefix("harness ").unwrap());
    assert_eq!(code, 0, "{out}");
    assert_eq!(names(&pr.world).last().map(String::as_str), Some("accepted"));
    let on = String::from_utf8(git(&pr.site2, &["branch", "--show-current"]).stdout).unwrap();
    assert_eq!(on.trim(), "main");
    assert!(!pr.asked_of_gh().contains(" merge "), "{}", pr.asked_of_gh());
}

#[test]
fn a_head_that_did_not_move_is_accepted_with_or_without_the_name_and_a_wrong_name_is_refused() {
    let Some(pr) = pr_world("pr-same-head", "[tasks]\nflow = \"pr\"\n", true) else {
        return;
    };
    assign(&pr);
    pr.work_on("issue-712", "a.txt");
    let head = pr.head();
    pr.say_pr("issue-712", 5, "OPEN", &head, TITLE, BODY);
    let (code, out) = pr.worker.run("tasks report --summary 終わった");
    assert_eq!(code, 0, "{out}");
    assert!(wait_until(|| pr.organizer.received().len() == 1));
    pr.merge_on_origin("issue-712", "squash");
    pr.say_pr("issue-712", 5, "MERGED", &head, TITLE, BODY);
    let (code, out) = pr.organizer.run("tasks accept 712 --head ffffffffffff");
    assert_eq!(code, 1, "{out}");
    assert_eq!(names(&pr.world), ["assigned", "reported"]);
    let (code, out) = pr.organizer.run(&format!("tasks accept 712 --head {}", &head[..12]));
    assert_eq!(code, 0, "{out}");
    assert_eq!(names(&pr.world), ["assigned", "reported", "accepted"]);
}

#[test]
fn the_reset_leaves_a_clone_alone_that_has_changes_or_is_on_a_branch_that_is_not_the_merged_one() {
    let Some(pr) = pr_world("pr-reset", "[tasks]\nflow = \"pr\"\n", true) else {
        return;
    };
    assign(&pr);
    pr.work_on("issue-712", "a.txt");
    let head = pr.head();
    pr.say_pr("issue-712", 5, "OPEN", &head, TITLE, BODY);
    let (code, out) = pr.worker.run("tasks report --summary 終わった");
    assert_eq!(code, 0, "{out}");
    assert!(wait_until(|| pr.organizer.received().len() == 1));
    pr.merge_on_origin("issue-712", "squash");
    pr.say_pr("issue-712", 5, "MERGED", &head, TITLE, BODY);
    // A file the Worker has not committed: the acceptance is recorded, the clone is not touched, and the lines the Worker types are shown.
    // The setting that hides untracked files from `git status` does not change that.
    git(&pr.site2, &["config", "status.showUntrackedFiles", "no"]);
    fs::write(pr.site2.join("scratch.txt"), "x").unwrap();
    let (code, out) = pr.organizer.run("tasks accept 712");
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("git switch main") && out.contains("git branch -D issue-712"),
        "{out}"
    );
    let on = String::from_utf8(git(&pr.site2, &["branch", "--show-current"]).stdout).unwrap();
    assert_eq!(on.trim(), "issue-712");
    assert!(names(&pr.world).ends_with(&["accepted".to_string()]));
}

#[test]
fn the_push_flow_reports_rejects_and_accepts_as_it_always_did_and_never_asks_github() {
    let Some(pr) = pr_world("pr-push-flow", "[tasks]\nflow = \"push\"\n", true) else {
        return;
    };
    assign(&pr);
    // Reported on the default branch with nothing to push, no pull request, and no `gh` asked.
    fs::write(pr.site2.join("a.txt"), "x\n").unwrap();
    commit(&pr.site2, "work");
    git(&pr.site2, &["push", "-q", "origin", "main"]);
    let (code, out) = pr.worker.run("tasks report --summary 終わった");
    assert_eq!(code, 0, "{out}");
    assert!(wait_until(|| pr.organizer.received().len() == 1));
    let (code, out) = pr.organizer.run("tasks reject 712 --reason 足りない");
    assert_eq!(code, 0, "{out}");
    assert!(wait_until(|| pr.worker.received().len() == 2));
    assert!(
        !pr.worker.received().join("\n").contains("PR"),
        "{:?}",
        pr.worker.received()
    );
    let (code, out) = pr.worker.run("tasks report --summary 終わった");
    assert_eq!(code, 0, "{out}");
    assert!(wait_until(|| pr.organizer.received().len() == 2));
    // The Worker's clone is on a branch of its own when the task is accepted: the push flow does not reset it.
    git(&pr.site2, &["switch", "-q", "-c", "side"]);
    // `--head` names a head GitHub reports, and the push flow never asks GitHub: refused, nothing written.
    let (code, out) = pr.organizer.run("tasks accept 712 --head ffffffffffff");
    assert_eq!(code, 1, "{out}");
    assert_eq!(names(&pr.world).len(), 4);
    let (code, out) = pr.organizer.run("tasks accept 712");
    assert_eq!(code, 0, "{out}");
    assert_eq!(
        names(&pr.world),
        ["assigned", "reported", "rejected", "reported", "accepted"]
    );
    for line in events(&pr.world) {
        for key in ["flow", "merge_method", "pr", "branch"] {
            assert!(line.get(key).is_none(), "{key}: {line}");
        }
    }
    assert_eq!(pr.asked_of_gh(), "", "the push flow does not ask GitHub");
    let on = String::from_utf8(git(&pr.site2, &["branch", "--show-current"]).stdout).unwrap();
    assert_eq!(on.trim(), "side");
}

#[test]
fn a_task_whose_pull_request_cannot_be_found_is_refused_with_steps_that_can_be_run() {
    let Some(pr) = pr_world("pr-missing", "[tasks]\nflow = \"pr\"\n", true) else {
        return;
    };
    assign(&pr);
    pr.work_on("issue-712", "a.txt");
    let head = pr.head();
    pr.say_pr("issue-712", 5, "OPEN", &head, TITLE, BODY);
    let (code, out) = pr.worker.run("tasks report --summary 終わった");
    assert_eq!(code, 0, "{out}");
    assert!(wait_until(|| pr.organizer.received().len() == 1));
    // A record that names neither the pull request nor the branch, and GitHub naming none for the branch of the clone.
    let file = log_file(&pr.world).unwrap();
    let mut lines = String::new();
    for mut line in events(&pr.world) {
        let object = line.as_object_mut().unwrap();
        object.remove("pr");
        object.remove("branch");
        lines.push_str(&line.to_string());
        lines.push('\n');
    }
    fs::write(file, lines).unwrap();
    fs::remove_file(pr.gh_state().join("list-issue-712.json")).unwrap();
    let refused = |command: &str| {
        let (code, out) = pr.organizer.run(command);
        assert_eq!(code, 1, "{out}");
        assert!(
            out.contains("harness message send --to worker:2") && out.contains("harness tasks withdraw 712"),
            "{out}"
        );
        assert!(out.contains("Nothing was sent or recorded"), "{out}");
    };
    refused("tasks accept 712");
    refused("tasks reject 712 --reason 足りない");
    // The clone is on no branch, so there is no name to ask GitHub about.
    git(&pr.site2, &["switch", "-q", "--detach"]);
    refused("tasks accept 712");
    refused("tasks reject 712 --reason 足りない");
    assert_eq!(names(&pr.world), ["assigned", "reported"]);
}
