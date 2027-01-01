//! A task of a Worker in a cloud session, from end to end with stand-ins for `claude` and `gh`: `workers add --cloud`, `assign`, the report written in a clone that stands for the session's, `take`, `reject`, a second report and `accept`
//! (→ docs/decisions/tasks.md#クラウドの-worker-の担当は同じ記録に持ち報告は-issue-の-comment-から取り込む).

use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;

use crate::agent_world::Agent;
use crate::cases::pr_flow::{BODY, ENGLISH_TITLE, Pr, pr_world};
use crate::common::{git, run_isolated, text, write_whole};
use crate::organizer_clone::{commit, events};

const SESSION: &str = "session_FAKE01";
const SETTINGS: &str = "[launch]\nmax_cloud_workers = 1\n";

/// The fake `claude` of the agents also signs in, starts a cloud session and takes messages for it: each is kept as `sent-<n>`, and refused while `gone` exists.
fn fake_cloud(pr: &Pr) -> PathBuf {
    let dir = pr.world.scratch.path.join("cloud-state");
    fs::create_dir_all(&dir).unwrap();
    let claude = pr.world.scratch.path.join("bin/claude");
    let script = fs::read_to_string(&claude).unwrap();
    let (shebang, rest) = script.split_once('\n').unwrap();
    let d = dir.display();
    write_whole(
        &claude,
        format!(
            r#"{shebang}
[ "$1 $2" = "auth status" ] && {{ echo '{{"loggedIn": true, "authMethod": "claude.ai"}}'; exit 0; }}
[ "$1" = --cloud ] && {{ echo 'View: https://claude.ai/code/{SESSION}?from=cli'; exit 0; }}
if [ "$1" = -p ] && [ "$3" = --cloud ]; then
  [ -e {d}/gone ] && {{ echo '{{"ok":false}}'; exit 1; }}
  n=$(ls {d} | grep -c '^sent-')
  printf '%s' "$2" > {d}/sent-$n
  echo '{{"ok":true}}'
  exit 0
fi
{rest}"#
        ),
    );
    fs::set_permissions(&claude, fs::Permissions::from_mode(0o755)).unwrap();
    dir
}

struct Cloud {
    pr: Pr,
    state: PathBuf,
}

impl Cloud {
    fn new(label: &str) -> Option<Cloud> {
        let pr = pr_world(label, SETTINGS, true)?;
        let state = fake_cloud(&pr);
        let site = pr.site2.with_file_name("site");
        let role = site.join(".agents/harness/prompts/worker.md");
        fs::create_dir_all(role.parent().unwrap()).unwrap();
        fs::write(role, "worker\n").unwrap();
        commit(&site, "role");
        git(&site, &["push", "-q", "origin", "main"]);
        Some(Cloud { pr, state })
    }

    fn run(&self, agent: &Agent, args: &str, code: i32) -> String {
        let (got, out) = agent.run(args);
        assert_eq!(got, code, "{args}: {out}");
        out
    }

    fn organizer(&self, args: &str, code: i32) -> String {
        self.run(&self.pr.organizer, args, code)
    }

    /// The texts sent to the session, oldest first.
    fn sent(&self) -> Vec<String> {
        (0..)
            .map_while(|n| fs::read_to_string(self.state.join(format!("sent-{n}"))).ok())
            .collect()
    }

    /// The mark of the last text sent.
    fn mark(&self) -> String {
        let last = self.sent().pop().unwrap();
        let at = last.find("--mark cloud-").unwrap() + "--mark ".len();
        last[at..].chars().take("cloud-".len() + 16).collect()
    }

    /// The clone that stands for the one of the session.
    fn session_clone(&self) -> PathBuf {
        let dir = self.pr.world.scratch.path.join("session");
        if !dir.exists() {
            git(
                &self.pr.world.scratch.path,
                &["clone", "-q", self.pr.bare.to_str().unwrap(), dir.to_str().unwrap()],
            );
            let url = "https://github.com/o/site.git";
            git(&dir, &["config", "remote.origin.url", url]);
            git(
                &dir,
                &["config", &format!("url.{}.insteadOf", self.pr.bare.display()), url],
            );
        }
        dir
    }

    /// A commit on the branch of the session's clone, pushed, with the pull request 5 for it. Returns the head.
    fn work(&self, file: &str) -> String {
        let dir = self.session_clone();
        if !git_has_branch(&dir) {
            git(&dir, &["switch", "-q", "-c", "issue-712"]);
        }
        fs::write(dir.join(file), "x\n").unwrap();
        commit(&dir, file);
        git(&dir, &["push", "-q", "origin", "issue-712"]);
        let head = String::from_utf8(git(&dir, &["rev-parse", "HEAD"]).stdout)
            .unwrap()
            .trim()
            .to_string();
        self.pr.say_pr("issue-712", 5, "OPEN", &head, ENGLISH_TITLE, BODY);
        head
    }

    /// `tasks report` in the session. Returns the exit code, the output and the comment it wrote.
    fn report(&self, extra: &[&str], remote: bool) -> (i32, String, Option<String>) {
        let mark = self.mark();
        let mut args = vec!["tasks", "report", "712", "--mark", &mark];
        args.extend(extra);
        let env = [
            ("HOME", self.pr.world.scratch.path.join("home").display().to_string()),
            (
                "PATH",
                format!("{}:/usr/bin:/bin", self.pr.world.scratch.path.join("bin").display()),
            ),
            ("CLAUDE_CODE_REMOTE", remote.to_string()),
        ];
        let done = run_isolated(&self.session_clone(), &args, &env);
        let file = PathBuf::from(format!("/tmp/harness-cloud-report-{mark}.md"));
        let body = fs::read_to_string(&file).ok();
        let _ = fs::remove_file(file);
        let out = format!("{}{}", text(&done.stdout), text(&done.stderr));
        (done.status.code().unwrap(), out, body)
    }

    /// What the fake `gh` gives as the comments of the Issue.
    fn comments(&self, comments: &[(&str, &str)]) {
        let list: Vec<_> = comments
            .iter()
            .map(|(association, body)| serde_json::json!({"author_association": association, "body": body}))
            .collect();
        fs::write(
            self.pr.gh_state().join("comments.json"),
            serde_json::Value::Array(list).to_string(),
        )
        .unwrap();
    }

    fn phase(&self) -> String {
        let out = self.organizer("tasks list --json", 0);
        let rows: Vec<serde_json::Value> = serde_json::from_str(out.lines().last().unwrap()).unwrap();
        let row = rows.iter().find(|row| row["worker"] == "cloud-1").unwrap();
        row["phase"].as_str().unwrap_or("-").to_string()
    }
}

fn git_has_branch(dir: &std::path::Path) -> bool {
    crate::common::git_unchecked(dir, &["rev-parse", "--verify", "-q", "refs/heads/issue-712"])
        .status
        .success()
}

#[test]
fn a_cloud_worker_goes_from_the_assignment_to_the_acceptance() {
    let Some(cloud) = Cloud::new("cloud-worker-round") else {
        return;
    };
    cloud.organizer("workers add --cloud", 0);
    assert_eq!(cloud.phase(), "-");
    cloud.organizer("tasks assign 712 --worker cloud-1", 0);
    assert_eq!(cloud.phase(), "working");
    let sent = cloud.sent();
    assert_eq!(sent.len(), 1, "no /clear for a session that has had no Issue: {sent:?}");
    assert!(
        sent[0].contains(BODY.trim().lines().last().unwrap()) && sent[0].contains("tasks report 712 --mark"),
        "{sent:?}"
    );
    assert_eq!(events(&cloud.pr.world)[0]["worker"], 1001);
    // The Issue cannot go to a Worker of this machine, and the Worker takes no second Issue.
    cloud.organizer("tasks assign 712 --worker 2", 1);
    cloud.organizer("tasks assign 713 --worker cloud-1", 1);
    cloud.organizer("workers remove --worker cloud-1", 1);
    assert!(cloud.organizer("workers list", 0).contains("712"));
    // Nothing yet: 3, not a success.
    cloud.organizer("tasks take 712", 3);

    // A report outside a cloud session, and one of a branch that is not pushed, write nothing.
    let head = cloud.work("a.txt");
    let (code, out, body) = cloud.report(&["--summary", "done"], false);
    assert_eq!((code, body), (1, None), "{out}");
    let (code, out, body) = cloud.report(&["--summary", "done"], true);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("gh api repos/{owner}/{repo}/issues/712/comments"), "{out}");
    let first = body.unwrap();
    assert!(!first.contains(SESSION), "{first}");

    // Somebody with no part in the repository; then the owner, with the line the environment adds.
    cloud.comments(&[("NONE", &first)]);
    cloud.organizer("tasks take 712", 3);
    cloud.comments(&[("OWNER", &first.replace("\"done\"", "\"done!\""))]);
    cloud.organizer("tasks take 712", 1);
    let posted = format!("{first}\nGenerated by Claude Code\n");
    cloud.comments(&[("OWNER", &posted)]);
    // A report of another commit than the head of the pull request is not taken.
    cloud
        .pr
        .say_pr("issue-712", 5, "OPEN", &"b".repeat(40), ENGLISH_TITLE, BODY);
    cloud.organizer("tasks take 712", 1);
    assert_eq!(cloud.phase(), "working");
    cloud.pr.say_pr("issue-712", 5, "OPEN", &head, ENGLISH_TITLE, BODY);
    cloud.organizer("tasks take 712", 0);
    assert_eq!(cloud.phase(), "reported");
    assert!(cloud.organizer("cloud-check request 712", 3).contains("local"));

    // Sent back: the old report is not the answer to this message.
    cloud.organizer("tasks reject 712 --reason again", 0);
    assert_eq!((cloud.phase(), cloud.sent().len()), ("working".to_string(), 2));
    cloud.organizer("tasks take 712", 3);
    // A question is shown and is not a report; it is answered while the task is working.
    let (code, out, question) = cloud.report(&["--question", "--summary", "which?"], true);
    assert_eq!(code, 0, "{out}");
    let question = question.unwrap();
    cloud.comments(&[("OWNER", &posted), ("OWNER", &question)]);
    let out = cloud.organizer("tasks take 712", 4);
    assert!(out.contains("which?"), "{out}");
    cloud.organizer("tasks reject 712 --reason this", 0);
    cloud.organizer("tasks take 712", 3);

    let head = cloud.work("b.txt");
    let (code, out, second) = cloud.report(&["--summary", "fixed"], true);
    assert_eq!(code, 0, "{out}");
    cloud.comments(&[("OWNER", &second.unwrap())]);
    cloud.organizer("tasks take 712", 0);
    cloud.organizer("tasks accept 712", 1);
    cloud.pr.say_pr("issue-712", 5, "MERGED", &head, ENGLISH_TITLE, BODY);
    cloud.organizer("tasks accept 712", 0);
    assert_eq!(cloud.phase(), "done");

    // The next Issue starts with an empty conversation; a session that is gone records nothing.
    fs::write(cloud.state.join("gone"), "").unwrap();
    let lines = events(&cloud.pr.world).len();
    cloud.organizer("tasks assign 713 --worker cloud-1", 1);
    assert_eq!(events(&cloud.pr.world).len(), lines);
    fs::remove_file(cloud.state.join("gone")).unwrap();
    cloud.organizer("tasks assign 713 --worker cloud-1", 0);
    let sent = cloud.sent();
    assert_eq!(sent[sent.len() - 2], "/clear", "{sent:?}");
    // `reject` of a session that is gone records nothing either; a withdrawn task lets the Worker be removed.
    fs::write(cloud.state.join("gone"), "").unwrap();
    let lines = events(&cloud.pr.world).len();
    cloud.organizer("tasks reject 713 --reason x", 1);
    assert_eq!(events(&cloud.pr.world).len(), lines);
    let recorded = serde_json::Value::Array(events(&cloud.pr.world)).to_string();
    assert!(!recorded.contains(SESSION), "{recorded}");
    cloud.organizer("tasks withdraw 713", 0);
    cloud.organizer("workers remove --worker cloud-1", 0);
}

#[test]
fn an_issue_of_a_worker_of_this_machine_does_not_go_to_a_cloud_worker() {
    let Some(cloud) = Cloud::new("cloud-worker-held") else {
        return;
    };
    cloud.organizer("workers add --cloud", 0);
    cloud.organizer("tasks assign 712 --worker 2", 0);
    cloud.organizer("tasks assign 712 --worker cloud-1", 1);
    assert!(cloud.sent().is_empty());
    // Passing: another Issue.
    cloud.organizer("tasks assign 713 --worker cloud-1", 0);
    assert_eq!(cloud.sent().len(), 1);
}
