//! A task of a Worker in a cloud session, from end to end with stand-ins for `claude` and `gh`: `workers add --cloud`, `assign`, the report written in a clone that stands for the session's, `take`, `reject`, a second report and `accept`
//! (→ docs/decisions/tasks.md#クラウドの-worker-の担当は同じ記録に持ち報告は-issue-の-comment-から取り込む).

use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;

use crate::agent_world::Agent;
use crate::cases::cloud_check;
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
    let records = pr.world.state.join("agents-harness/cloud-workers");
    let records = records.display();
    write_whole(
        &claude,
        format!(
            r#"{shebang}
[ "$1 $2" = "auth status" ] && {{ echo '{{"loggedIn": true, "authMethod": "claude.ai"}}'; exit 0; }}
[ "$1" = --cloud ] && {{ echo 'View: https://claude.ai/code/{SESSION}?from=cli'; exit 0; }}
if [ "$1" = -p ] && [ "$3" = --cloud ]; then
  [ -e {d}/gone ] && {{ echo '{{"ok":false}}'; exit 1; }}
  [ -e {d}/clear-only ] && [ "$2" != /clear ] && {{ echo '{{"ok":false}}'; exit 1; }}
  n=$(ls {d} | grep -c '^sent-')
  cat {records}/*/cloud-1.json > {d}/record-$n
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

pub(crate) struct Cloud {
    pub(crate) pr: Pr,
    state: PathBuf,
}

impl Cloud {
    fn new(label: &str) -> Option<Cloud> {
        Cloud::with(label, SETTINGS)
    }

    pub(crate) fn with(label: &str, settings: &str) -> Option<Cloud> {
        let pr = pr_world(label, settings, true)?;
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

    pub(crate) fn organizer(&self, args: &str, code: i32) -> String {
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
    let out = cloud.organizer("tasks assign 712 --worker cloud-1", 0);
    assert!(out.contains("Sent and recorded the assignment"), "{out}");
    assert_eq!(cloud.phase(), "working");
    let sent = cloud.sent();
    assert_eq!(sent.len(), 1, "no /clear for a session that has had no Issue: {sent:?}");
    assert!(
        sent[0].contains(BODY.trim().lines().last().unwrap()) && sent[0].contains("tasks report 712 --mark"),
        "{sent:?}"
    );
    // What a session of this machine is told at its start is in the text, and so are the sentences the role cannot say. With no values written, these are the defaults.
    for part in [
        "Languages to write in",
        "Check before a push ([tasks] push_check): .agents/harness/bin/bootstrap check.",
        "Pushing the branch issue-712",
        "read \".agents/harness/bin/bootstrap <command>\"",
        "git fetch origin main and wait for exit code 0",
    ] {
        assert!(sent[0].contains(part), "{part}: {sent:?}");
    }
    assert_eq!(events(&cloud.pr.world)[0]["worker"], 1001);
    // The Issue cannot go to a Worker of this machine, and the Worker takes no second Issue.
    cloud.organizer("tasks assign 712 --worker 2", 1);
    cloud.organizer("tasks assign 713 --worker cloud-1", 1);
    cloud.organizer("workers remove --worker cloud-1", 1);
    assert!(cloud.organizer("workers list", 0).contains("712"));
    // Nothing yet: 3, not a success.
    cloud.organizer("tasks take 712", 3);
    // The branch is made from the fetched default branch before the role is read: the clone of a session can be behind.
    let order: Vec<usize> = ["git fetch origin main", "worker.md"]
        .map(|part| sent[0].find(part).unwrap())
        .to_vec();
    assert!(order[0] < order[1], "{sent:?}");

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
    let out = cloud.organizer("tasks reject 712 --reason again", 0);
    assert!(out.contains("Sent and recorded the rejection"), "{out}");
    assert_eq!((cloud.phase(), cloud.sent().len()), ("working".to_string(), 2));
    cloud.organizer("tasks take 712", 3);
    // A question is shown and is not a report; it is answered while the task is working.
    // What names the session is taken out of what is posted.
    let (code, out, question) = cloud.report(
        &[
            "--question",
            "--summary",
            &format!("which? https://claude.ai/code/{SESSION}_abcdefgh"),
        ],
        true,
    );
    assert_eq!(code, 0, "{out}");
    let question = question.unwrap();
    assert!(question.contains("which?") && !question.contains(SESSION), "{question}");
    cloud.comments(&[("OWNER", &posted), ("OWNER", &question)]);
    let out = cloud.organizer("tasks take 712", 4);
    assert!(
        out.contains("which?") && out.contains("claude -p") && out.contains(SESSION),
        "{out}"
    );
    // A call that does not wait shows the question again (a waiting one does not: `take_question`), and a question is not a report to send back.
    cloud.organizer("tasks take 712 --wait 0", 4);
    let out = cloud.organizer("tasks reject 712 --reason this", 1);
    assert!(out.contains("tasks take 712"), "{out}");
    assert_eq!(cloud.sent().len(), 2);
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
    assert!(sent[sent.len() - 1].contains("Check before a push"), "{sent:?}");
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

const CHECKED: &str = "[launch]\nmax_cloud_workers = 1\n\n[tasks]\npr_checks = \"cloud\"\npush_check = [\"true\"]\n";

/// A cloud task that `pr_checks = "cloud"` covers: taken in, checked in a cloud session and accepted. A branch that lacks the tip of the default branch is not taken in before that.
#[test]
fn the_report_of_a_cloud_worker_is_checked_in_a_cloud_session_before_the_acceptance() {
    let Some(cloud) = Cloud::with("cloud-worker-checked", CHECKED) else {
        return;
    };
    cloud.organizer("workers add --cloud", 0);
    cloud.organizer("tasks assign 712 --worker cloud-1", 0);
    let head = cloud.work("a.txt");
    let (code, out, body) = cloud.report(&["--summary", "done"], true);
    assert_eq!(code, 0, "{out}");
    let body = body.unwrap();
    cloud.comments(&[("OWNER", &body)]);
    // The default branch moves after the report was written.
    let site = cloud.pr.site2.with_file_name("site");
    let tip = git(&site, &["rev-parse", "HEAD"]);
    fs::write(site.join("moved"), "x\n").unwrap();
    commit(&site, "moved");
    git(&site, &["push", "-q", "origin", "main"]);
    let out = cloud.organizer("tasks take 712", 1);
    assert!(out.contains("origin/main"), "{out}");
    // A refused report is what lets a working task be sent back; the old report is then no answer.
    cloud.organizer("tasks reject 712 --reason behind", 0);
    cloud.organizer("tasks take 712", 3);
    let (code, out, body) = cloud.report(&["--summary", "done"], true);
    assert_eq!(code, 1, "the session sees the refusal itself: {out} {body:?}");
    // Passing: the default branch is where the branch was made from.
    let tip = String::from_utf8(tip.stdout).unwrap();
    git(&site, &["push", "-q", "-f", "origin", &format!("{}:main", tip.trim())]);
    let (code, out, body) = cloud.report(&["--summary", "done"], true);
    assert_eq!(code, 0, "{out}");
    cloud.comments(&[("OWNER", &body.unwrap())]);
    // Not checked is not refused: `gh` cannot answer.
    fs::write(cloud.pr.gh_state().join("auth"), "1").unwrap();
    cloud.organizer("tasks take 712", 3);
    fs::write(cloud.pr.gh_state().join("auth"), "0").unwrap();
    cloud.organizer("tasks take 712", 0);

    git(&cloud.pr.bare, &["update-ref", "refs/pull/5/head", &head]);
    cloud.organizer("cloud-check session session_01Abc", 0);
    cloud.organizer("cloud-check request 712", 0);
    let (done, result) = cloud_check::in_the_cloud(&cloud.pr, true);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    cloud_check::comment(&cloud.pr, "OWNER", &result.unwrap());
    cloud.organizer("cloud-check wait 712 --timeout 0", 0);
    cloud.pr.say_pr("issue-712", 5, "MERGED", &head, ENGLISH_TITLE, BODY);
    cloud.organizer("tasks accept 712", 0);
    assert_eq!(cloud.phase(), "done");
}

/// `--check` writes and sends nothing; `--record-only` takes only a mark; a session that got `/clear` and then refused the text records nothing.
#[test]
fn check_and_record_only_of_a_cloud_worker_write_only_what_they_say() {
    let Some(cloud) = Cloud::new("cloud-worker-check") else {
        return;
    };
    cloud.organizer("workers add --cloud", 0);
    let out = cloud.organizer("tasks assign 712 --worker cloud-1 --check", 0);
    assert!(out.contains("tasks report 712 --mark"), "{out}");
    assert!(cloud.sent().is_empty() && events(&cloud.pr.world).is_empty());
    cloud.organizer("tasks assign 712 --worker cloud-2", 1);
    cloud.organizer("tasks assign word --worker cloud-1", 1);
    cloud.organizer("tasks assign 712 --worker cloud-1 --record-only m-1-00000001", 1);
    cloud.organizer("tasks assign 712 --worker 2 --record-only cloud-0123456789abcdef", 1);
    let mark = "cloud-0123456789abcdef";
    cloud.organizer(
        &format!("tasks assign 712 --worker cloud-1 --record-only {mark} --check"),
        0,
    );
    assert!(events(&cloud.pr.world).is_empty());
    let out = cloud.organizer(&format!("tasks assign 712 --worker cloud-1 --record-only {mark}"), 0);
    assert!(
        out.contains("Recorded the assignment (nothing was sent)") && !out.contains("Sent and recorded"),
        "{out}"
    );
    assert!(cloud.sent().is_empty() && events(&cloud.pr.world).len() == 1);
    cloud.organizer("tasks take 712 --check", 3);
    cloud.organizer("tasks take 713", 1);

    cloud.organizer("tasks withdraw 712", 0);
    cloud.organizer("tasks assign 713 --worker cloud-1", 0);
    fs::write(cloud.state.join("clear-only"), "").unwrap();
    cloud.organizer("tasks withdraw 713", 0);
    let lines = events(&cloud.pr.world).len();
    let out = cloud.organizer("tasks assign 714 --worker cloud-1", 1);
    assert!(out.contains("/clear"), "{out}");
    assert_eq!(events(&cloud.pr.world).len(), lines);
}

#[test]
fn a_cloud_report_is_taken_in_and_sent_back_with_a_check_first() {
    let Some(cloud) = Cloud::new("cloud-worker-sent-back") else {
        return;
    };
    cloud.organizer("workers add --cloud", 0);
    cloud.organizer("tasks assign 712 --worker cloud-1", 0);
    cloud.work("a.txt");
    let (code, out, _) = cloud.report(&["--summary", "done", "--check"], true);
    assert_eq!(code, 0, "{out}");
    let (code, out, body) = cloud.report(&["--blocked", "--summary", "no network"], true);
    assert_eq!(code, 0, "{out}");
    cloud.comments(&[("OWNER", &body.unwrap())]);
    let out = cloud.organizer("tasks take 712 --check", 4);
    assert!(out.contains("no network"), "{out}");
    let (code, out, body) = cloud.report(&["--summary", "done"], true);
    assert_eq!(code, 0, "{out}");
    let body = body.unwrap();
    // A block that was changed is refused, and that too lets the task be sent back.
    cloud.comments(&[("OWNER", &body.replace("\"done\"", "\"done!\""))]);
    cloud.organizer("tasks reject 712 --reason edited --check", 0);
    assert_eq!(cloud.sent().len(), 1);
    cloud.comments(&[("OWNER", &body)]);
    cloud.organizer("tasks take 712 --check", 0);
    assert_eq!(cloud.phase(), "working");
    // A report that `take` accepts is not sent back before it is taken in.
    let out = cloud.organizer("tasks reject 712 --reason x", 1);
    assert!(out.contains("can be accepted") && cloud.sent().len() == 1, "{out}");
    cloud.organizer("tasks take 712", 0);
    let out = cloud.organizer("tasks reject 712 --reason again --check", 0);
    assert!(out.contains("PR #"), "{out}");
    cloud.organizer("tasks reject 712 --reason again --record-only m-1-00000001", 1);
    cloud.organizer(
        "tasks reject 712 --reason again --record-only cloud-0123456789abcdef --check",
        0,
    );
    let out = cloud.organizer(
        "tasks reject 712 --reason again --record-only cloud-0123456789abcdef",
        0,
    );
    assert!(
        out.contains("Recorded the rejection (nothing was sent)") && !out.contains("Sent and recorded"),
        "{out}"
    );
    assert_eq!((cloud.phase(), cloud.sent().len()), ("working".to_string(), 1));
}

const WATCHED: &str = "[launch]\nmax_cloud_workers = 1\n\n[watch]\ntools = false\nservices = false\nssh_agent = false\nquota = false\ntrend = false\n";

/// What `watch` says of a cloud Worker: the rows of the screen that name it, and `cloudWorkers` of the JSON.
fn watched(cloud: &Cloud) -> (String, serde_json::Value, String) {
    let screen = cloud.organizer("watch --once", 0);
    let json = cloud.organizer("watch --once --json", 0);
    let parsed: serde_json::Value = serde_json::from_str(&json[json.find('{').unwrap()..]).unwrap();
    let rows: Vec<&str> = screen.lines().filter(|line| line.contains("cloud-")).collect();
    (
        rows.join("\n"),
        parsed["cloudWorkers"].clone(),
        format!("{screen}{json}"),
    )
}

/// The one directory of cloud Worker records of the world.
fn cloud_records(cloud: &Cloud) -> PathBuf {
    let root = cloud.pr.world.state.join("agents-harness/cloud-workers");
    fs::read_dir(root).unwrap().next().unwrap().unwrap().path()
}

/// `watch` shows the cloud Workers of the machine with their tasks and without the id or the address of a session. A record that cannot be read hides nothing, and records left at a path where another clone
/// stands now are not shown.
#[test]
fn watch_shows_a_cloud_worker_with_its_task_and_nothing_of_its_session() {
    let Some(cloud) = Cloud::with("cloud-worker-watched", WATCHED) else {
        return;
    };
    let (rows, json, _) = watched(&cloud);
    assert!(rows.is_empty() && json.is_null(), "{rows} {json}");

    cloud.organizer("workers add --cloud", 0);
    let (rows, json, all) = watched(&cloud);
    assert!(rows.contains("cloud-1") && rows.contains("site"), "{all}");
    assert_eq!(
        (json[0]["name"].as_str(), json[0]["repo"].as_str()),
        (Some("cloud-1"), Some("site"))
    );
    assert!(json[0]["task"].is_null(), "{json}");
    assert!(!all.contains(SESSION) && !all.contains("claude.ai/code"), "{all}");

    // Records that remember another clone's id are not shown, and an assignment, which has judged them to be this clone's, shows them again.
    fs::write(
        cloud_records(&cloud).join("clone-id"),
        "0123456789abcdef0123456789abcdef",
    )
    .unwrap();
    assert!(watched(&cloud).1.is_null());
    cloud.organizer("tasks assign 712 --worker cloud-1", 0);
    let (rows, json, all) = watched(&cloud);
    assert!(rows.contains("712 working"), "{all}");
    assert_eq!(json[0]["task"]["issue"], "712");
    assert_eq!(json[0]["task"]["phase"], "working");
    assert!(
        json[0]["task"]["pr"].is_null() && json[0]["task"]["phaseSeconds"].is_u64(),
        "{json}"
    );
    assert!(!all.contains(SESSION) && !all.contains("claude.ai/code"), "{all}");

    // A record that cannot be read does not end the watch, and neither it nor the others go.
    let dir = cloud_records(&cloud);
    fs::write(dir.join("cloud-1.json"), format!("not JSON {SESSION}")).unwrap();
    fs::write(dir.join("cloud-2.json"), "{}").unwrap();
    let (rows, json, all) = watched(&cloud);
    assert!(rows.contains("712 working") && rows.contains("cloud-2"), "{all}");
    assert_eq!(json.as_array().map(Vec::len), Some(2), "{json}");
    assert!(!all.contains(SESSION), "{all}");

    // Records that no file of the records remembers the clone of are found through the tasks log.
    fs::remove_file(dir.join("root")).unwrap();
    assert_eq!(watched(&cloud).1.as_array().map(Vec::len), Some(2));

    // Another clone holds the key now: the claim names an id that the clone at the path does not have.
    let claim = dir
        .parent()
        .unwrap()
        .with_file_name("repos")
        .join(format!("{}.json", dir.file_name().unwrap().to_str().unwrap()));
    let mut owned: serde_json::Value = serde_json::from_str(&fs::read_to_string(&claim).unwrap()).unwrap();
    owned["owner"]["id"] = "0123456789abcdef0123456789abcdef".into();
    fs::write(&claim, owned.to_string()).unwrap();
    let (rows, json, all) = watched(&cloud);
    assert!(rows.is_empty() && json.is_null(), "{all}");
}

#[test]
fn watch_shows_a_cloud_worker_without_its_task_where_tasks_are_off() {
    let settings = format!("{WATCHED}tasks = false\n");
    let Some(cloud) = Cloud::with("cloud-worker-watched-off", &settings) else {
        return;
    };
    cloud.organizer("workers add --cloud", 0);
    cloud.organizer("tasks assign 712 --worker cloud-1", 0);
    let (rows, json, all) = watched(&cloud);
    assert!(rows.contains("cloud-1") && !rows.contains("712"), "{all}");
    assert_eq!(json[0]["name"], "cloud-1");
    assert!(json[0].get("task").is_none(), "{json}");
}

// `workers list` needs a pane, so its side of `records` is here (→ docs/decisions/records.md#クラウドの-worker-の記録も移し名前が重なるときは引き継がない).
#[test]
fn workers_list_follows_the_cloud_records_through_set_aside_and_adopt() {
    let Some(cloud) = Cloud::new("cloud-worker-records") else {
        return;
    };
    cloud.organizer("workers add --cloud", 0);
    cloud.organizer("tasks assign 712 --worker cloud-1", 0);
    assert!(cloud.organizer("workers list", 0).contains("cloud-1"));
    let aside = cloud.organizer("records set-aside", 0);
    assert!(!aside.contains(SESSION), "{aside}");
    // Failing: set aside, the Worker and its task are gone from the key.
    assert!(!cloud.organizer("workers list", 0).contains("cloud-1"));
    assert!(!cloud.organizer("tasks list", 0).contains("712"));
    let name = aside
        .split("set-aside/")
        .nth(1)
        .unwrap()
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.'))
        .next()
        .unwrap();
    let adopted = cloud.organizer(&format!("records adopt {name}"), 0);
    assert!(!adopted.contains(SESSION), "{adopted}");
    // Passing: adopted, they are back, and the session takes messages.
    let listed = cloud.organizer("workers list", 0);
    assert!(listed.contains("cloud-1") && listed.contains("712"), "{listed}");
    cloud.organizer("workers remove --worker cloud-1 --check", 1);
}

/// A repository with other values shows those, in the text `--check` prints and in the text sent: the languages, and a check of its own. `github` and `worker_reply` that are not written follow the repository. A check that cannot
/// be read is said, and not left out.
#[test]
fn the_assignment_names_the_values_of_the_repository() {
    const OTHER: &str = "[launch]\nmax_cloud_workers = 1\n\n[language]\nrepository = \"ja\"\nmessage = \"en\"\nworker_reply = \"ja\"\ngithub = \"en\"\n\n[tasks]\npush_check = [\"make\", \"check all\"]\n";
    const UNWRITTEN: &str = "[launch]\nmax_cloud_workers = 1\n\n[language]\nrepository = \"ja\"\nmessage = \"en\"\n\n[tasks]\npush_check = []\n";
    let Some(cloud) = Cloud::with("cloud-worker-values", OTHER) else {
        return;
    };
    cloud.organizer("workers add --cloud", 0);
    let planned = cloud.organizer("tasks assign 712 --worker cloud-1 --check", 0);
    cloud.organizer("tasks assign 712 --worker cloud-1", 0);
    for text in [planned, cloud.sent().remove(0)] {
        for part in [
            "summary and body of tasks report too) in English (en)",
            "replies to the user in Japanese (ja)",
            "comments of pull requests in English (en)",
            "documents in Japanese (ja)",
            "make 'check all'",
        ] {
            assert!(text.contains(part), "{part}: {text}");
        }
        assert!(!text.contains("bootstrap check."), "{text}");
    }
    let Some(cloud) = Cloud::with("cloud-worker-unwritten", UNWRITTEN) else {
        return;
    };
    cloud.organizer("workers add --cloud", 0);
    cloud.organizer("tasks assign 712 --worker cloud-1", 0);
    let text = cloud.sent().remove(0);
    for part in [
        "summary and body of tasks report too) in English (en)",
        "replies to the user in Japanese (ja)",
        "comments of pull requests in Japanese (ja)",
        "--question",
        "cannot be read",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
    assert!(!text.contains("Check before a push (["), "{text}");
}

/// A name is used again once its record is removed. The new session under it has worked on nothing, so its first assignment goes without `/clear`; its second Issue starts with an empty conversation.
#[test]
fn a_new_session_under_a_used_name_gets_no_clear_before_its_first_issue() {
    let Some(cloud) = Cloud::new("cloud-worker-name-again") else {
        return;
    };
    cloud.organizer("workers add --cloud", 0);
    cloud.organizer("tasks assign 712 --worker cloud-1", 0);
    cloud.organizer("tasks withdraw 712", 0);
    cloud.organizer("workers remove --worker cloud-1", 0);
    cloud.organizer("workers add --cloud", 0);
    let planned = cloud.organizer("tasks assign 713 --worker cloud-1 --check", 0);
    assert!(!planned.contains("/clear"), "{planned}");
    // A send that `claude` refuses leaves the session as it was: the retry sends no `/clear` either.
    fs::write(cloud.state.join("gone"), "").unwrap();
    cloud.organizer("tasks assign 713 --worker cloud-1", 1);
    fs::remove_file(cloud.state.join("gone")).unwrap();
    cloud.organizer("tasks assign 713 --worker cloud-1", 0);
    let sent = cloud.sent();
    assert_eq!(sent.len(), 2, "{sent:?}");
    assert!(sent[1] != "/clear" && sent[1].contains("713"), "{sent:?}");
    // While a text is being sent the record no longer says that the session has had nothing: a command stopped there, or one that cannot tell whether it arrived, leaves `/clear` for the next.
    for n in 0..2 {
        let during = fs::read_to_string(cloud.state.join(format!("record-{n}"))).unwrap();
        assert!(during.contains(SESSION) && !during.contains("earlier"), "{during}");
    }

    cloud.organizer("tasks withdraw 713", 0);
    let planned = cloud.organizer("tasks assign 714 --worker cloud-1 --check", 0);
    assert!(planned.contains("/clear"), "{planned}");
    cloud.organizer("tasks assign 714 --worker cloud-1", 0);
    let sent = cloud.sent();
    assert_eq!((sent.len(), sent[2].as_str()), (4, "/clear"), "{sent:?}");
}

/// A name no task was recorded under: a refused send leaves the record saying so, and a record that says nothing (v3.3.1) gets `/clear`.
#[test]
fn a_first_session_gets_clear_only_where_its_record_cannot_tell() {
    for (label, strip_record, texts) in [("cloud-worker-first", false, 1), ("cloud-worker-first-old", true, 2)] {
        let Some(cloud) = Cloud::new(label) else {
            return;
        };
        cloud.organizer("workers add --cloud", 0);
        if strip_record {
            strip_earlier(&cloud);
        }
        fs::write(cloud.state.join("gone"), "").unwrap();
        cloud.organizer("tasks assign 712 --worker cloud-1", 1);
        fs::remove_file(cloud.state.join("gone")).unwrap();
        cloud.organizer("tasks assign 712 --worker cloud-1", 0);
        let sent = cloud.sent();
        assert_eq!(
            (sent.len(), sent[0] == "/clear"),
            (texts, strip_record),
            "{label}: {sent:?}"
        );
    }
}

/// Makes the record of `cloud-1` what v3.3.1 wrote.
fn strip_earlier(cloud: &Cloud) {
    let file = cloud_records(cloud).join("cloud-1.json");
    let mut record: serde_json::Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    assert!(record.as_object_mut().unwrap().remove("earlier").is_some(), "{record}");
    fs::write(&file, record.to_string()).unwrap();
}

/// A record written by v3.3.1 does not say which assignments are an earlier session's, and neither does a log line without a mark: `/clear` is sent.
#[test]
fn clear_is_sent_where_the_record_or_the_log_cannot_tell() {
    for (label, strip_record) in [("cloud-worker-old-record", true), ("cloud-worker-old-log", false)] {
        let Some(cloud) = Cloud::new(label) else {
            return;
        };
        cloud.organizer("workers add --cloud", 0);
        cloud.organizer("tasks assign 712 --worker cloud-1", 0);
        cloud.organizer("tasks withdraw 712", 0);
        cloud.organizer("workers remove --worker cloud-1", 0);
        cloud.organizer("workers add --cloud", 0);
        if strip_record {
            strip_earlier(&cloud);
        } else {
            let log = crate::organizer_clone::log_file(&cloud.pr.world).unwrap();
            let lines: Vec<String> = events(&cloud.pr.world)
                .into_iter()
                .map(|mut line| {
                    line.as_object_mut().unwrap().remove("message");
                    line.to_string()
                })
                .collect();
            fs::write(log, lines.join("\n") + "\n").unwrap();
        }
        cloud.organizer("tasks assign 713 --worker cloud-1", 0);
        let sent = cloud.sent();
        assert_eq!((sent.len(), sent[1].as_str()), (3, "/clear"), "{label}: {sent:?}");
    }
}
