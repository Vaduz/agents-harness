//! `harness cloud-check` from end to end on one machine: the Organizer's `request` and `wait` against a fake `gh` and a fake `claude`, and the runner in a clone of its own with `CLAUDE_CODE_REMOTE=true`, whose result
//! file is what the fake `gh` then gives as the comment of the pull request (→ docs/decisions/tasks.md#pr-のチェックはクラウドのセッションで実行し印と-digest-の付いた結果を読む).

use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;
use std::process::Output;

use crate::agent_world::{Agent, Kind, wait_until};
use crate::cases::pr_flow::{BODY, ENGLISH_TITLE, Pr, assign, pr_world};
use crate::common::{git, run_isolated, text, write_whole};

const SETTINGS: &str = "[tasks]\npr_checks = \"cloud\"\npush_check = [\"sh\", \"-c\", \"echo '— not run: x'\"]\n\n[node]\ninstall = \"test -f a.txt\"\n";

/// The fake `claude` of the agents answers `auth status` too: put in place of it by rename, so that an agent that is running keeps the file it started from.
fn logged_in(pr: &Pr, status: &str) {
    let claude = pr.world.scratch.path.join("bin/claude");
    let script = fs::read_to_string(&claude).unwrap();
    let (shebang, rest) = script.split_once('\n').unwrap();
    let rest = rest.split_once("# auth\n").map_or(rest, |(_, after)| after);
    write_whole(
        &claude,
        format!("{shebang}\n[ \"$1 $2\" = \"auth status\" ] && {{ echo '{status}'; exit 0; }}\n# auth\n{rest}"),
    );
    fs::set_permissions(&claude, fs::Permissions::from_mode(0o755)).unwrap();
}

const CLAUDE_AI: &str = r#"{"loggedIn": true, "authMethod": "claude.ai"}"#;

/// A reported task of Issue 712 in the PR flow, with its pull request 5, and the ref GitHub has for it. None without tmux.
fn reported(label: &str, settings: &str) -> Option<(Pr, String)> {
    let pr = pr_world(label, settings, true)?;
    logged_in(&pr, CLAUDE_AI);
    assign(&pr);
    pr.work_on("issue-712", "a.txt");
    let head = pr.head();
    pr.say_pr("issue-712", 5, "OPEN", &head, ENGLISH_TITLE, BODY);
    let (code, out) = pr.worker.run("tasks report --summary done");
    assert_eq!(code, 0, "{out}");
    assert!(wait_until(|| !pr.organizer.received().is_empty()));
    git(&pr.bare, &["update-ref", "refs/pull/5/head", &head]);
    Some((pr, head))
}

pub(crate) fn run(agent: &Agent, args: &str, code: i32) -> String {
    let (got, out) = agent.run(args);
    assert_eq!(got, code, "{args}: {out}");
    out
}

/// The request the Organizer's side keeps for Issue 712.
pub(crate) fn kept(pr: &Pr) -> serde_json::Value {
    let root = pr.world.state.join("agents-harness/cloud-check");
    let repo = fs::read_dir(root).unwrap().flatten().next().unwrap().path();
    serde_json::from_str(&fs::read_to_string(repo.join("issue-712.json")).unwrap()).unwrap()
}

/// The runner, typed in a clone that stands for the one of the cloud session, with the commands the request kept. Returns the output and the result file it wrote.
pub(crate) fn in_the_cloud(pr: &Pr, remote: bool) -> (Output, Option<String>) {
    let kept = kept(pr);
    let cloud = pr.world.scratch.path.join("cloud");
    if !cloud.exists() {
        git(
            &pr.world.scratch.path,
            &["clone", "-q", pr.bare.to_str().unwrap(), cloud.to_str().unwrap()],
        );
    }
    let (nonce, commit) = (kept["nonce"].as_str().unwrap(), kept["commit"].as_str().unwrap());
    let mut args = vec!["cloud-check", "run", "--pr", "5", "--commit", commit, "--nonce", nonce];
    for step in kept["steps"].as_array().unwrap() {
        args.extend(["--step", step.as_str().unwrap()]);
    }
    let env = [
        ("HOME", pr.world.scratch.path.join("home").display().to_string()),
        ("PATH", "/usr/bin:/bin".to_string()),
        ("CLAUDE_CODE_REMOTE", remote.to_string()),
    ];
    let done = run_isolated(&cloud, &args, &env);
    let file = PathBuf::from(format!("/tmp/harness-cloud-check-{nonce}.md"));
    let body = fs::read_to_string(&file).ok();
    let _ = fs::remove_file(file);
    (done, body)
}

/// What the fake `gh` gives as the comments of the pull request.
pub(crate) fn comment(pr: &Pr, association: &str, body: &str) {
    let comments = serde_json::json!([{"author_association": association, "body": body}]);
    fs::write(pr.gh_state().join("comments.json"), comments.to_string()).unwrap();
}

#[test]
fn a_run_of_the_reported_commit_is_read_as_passed_or_failed_and_nothing_else_is() {
    let Some((pr, head)) = reported("cloud-check-round", SETTINGS) else {
        return;
    };
    // With nothing asked for, `wait` says there is no result (3): 1 would send the work back.
    run(&pr.organizer, "cloud-check wait 712 --timeout 0", 3);
    // Failing: no session is kept, so the command to start one is printed. Passing: once the address is kept, the request prints what to send.
    let out = run(&pr.organizer, "cloud-check request 712", 1);
    assert!(out.contains("claude --cloud"), "{out}");
    run(
        &pr.organizer,
        "cloud-check session https://claude.ai/code/session_01Abc?from=cli",
        0,
    );
    let out = run(&pr.organizer, "cloud-check request 712", 0);
    assert!(out.contains("--cloud session_01Abc") && out.contains(&head), "{out}");
    assert_eq!(
        kept(&pr)["steps"],
        serde_json::json!(["test -f a.txt", "sh -c 'echo '\"'\"'— not run: x'\"'\"''"])
    );
    // No result yet: not a success.
    run(&pr.organizer, "cloud-check wait 712 --timeout 0", 3);
    // Outside a cloud session the runner refuses, and writes no result.
    let (done, body) = in_the_cloud(&pr, false);
    assert_eq!((done.status.code(), body), (Some(1), None), "{}", text(&done.stderr));
    // The runner, then the same text as the comment (with the footer a model appends): passed, with the line about what did not run.
    let (done, body) = in_the_cloud(&pr, true);
    assert_eq!(
        done.status.code(),
        Some(0),
        "{}{}",
        text(&done.stdout),
        text(&done.stderr)
    );
    let body = body.unwrap();
    comment(&pr, "OWNER", &format!("{body}\n---\nGenerated by a session\n"));
    let out = run(&pr.organizer, "cloud-check wait 712 --timeout 0", 0);
    assert!(out.contains("— not run: x"), "{out}");
    // The same text from somebody with no part in the repository is not read.
    comment(&pr, "NONE", &body);
    run(&pr.organizer, "cloud-check wait 712 --timeout 0", 3);
    // A new request has a new nonce: the comment of the earlier run is not its result.
    comment(&pr, "OWNER", &body);
    run(&pr.organizer, "cloud-check request 712 --also false", 0);
    run(&pr.organizer, "cloud-check wait 712 --timeout 0", 3);
    // A command that fails.
    let (done, body) = in_the_cloud(&pr, true);
    assert_eq!(done.status.code(), Some(1), "{}", text(&done.stdout));
    comment(&pr, "OWNER", &body.unwrap());
    let out = run(&pr.organizer, "cloud-check wait 712 --timeout 0", 1);
    assert!(out.contains("false"), "{out}");
}

#[test]
fn a_head_that_is_not_the_reported_one_is_not_sent_and_the_setting_and_login_choose_the_machine() {
    let Some((pr, head)) = reported("cloud-check-gate", SETTINGS) else {
        return;
    };
    run(&pr.organizer, "cloud-check session session_01Abc", 0);
    // Failing: the pull request's head is another commit than the reported one, then it is closed.
    pr.say_pr(
        "issue-712",
        5,
        "OPEN",
        "0000000000000000000000000000000000000000",
        ENGLISH_TITLE,
        BODY,
    );
    run(&pr.organizer, "cloud-check request 712", 1);
    pr.say_pr("issue-712", 5, "CLOSED", &head, ENGLISH_TITLE, BODY);
    run(&pr.organizer, "cloud-check request 712", 1);
    // Failing: the branch of the pull request is in a fork, then in a repository that is gone.
    for repo in [
        serde_json::json!({"full_name": "someone/site"}),
        serde_json::Value::Null,
    ] {
        pr.say_pr("issue-712", 5, "OPEN", &head, ENGLISH_TITLE, BODY);
        let view = pr.gh_state().join("view-5.json");
        let mut one: serde_json::Value = serde_json::from_str(&fs::read_to_string(&view).unwrap()).unwrap();
        one["head"]["repo"] = repo;
        write_whole(&view, one.to_string());
        run(&pr.organizer, "cloud-check request 712", 1);
    }
    pr.say_pr("issue-712", 5, "OPEN", &head, ENGLISH_TITLE, BODY);
    // The Worker's clone does not ask a cloud session for anything.
    run(&pr.worker, "cloud-check request 712", 1);
    // Not logged in to claude.ai: the checks run on this machine (3), and logged in again the request goes through.
    logged_in(&pr, r#"{"loggedIn": true, "authMethod": "api_key"}"#);
    // The cloud was chosen and cannot be used: that is to be noted.
    let out = run(&pr.organizer, "cloud-check request 712", 3);
    assert!(out.contains("inspection comment") || out.contains("検収"), "{out}");
    logged_in(&pr, CLAUDE_AI);
    run(&pr.organizer, "cloud-check request 712", 0);
}

#[test]
fn a_repository_that_did_not_choose_the_cloud_runs_the_checks_on_this_machine() {
    // Passing example of the default: nothing is asked of GitHub or of claude.
    let Some((mut pr, _)) = reported("cloud-check-local", "[tasks]\npush_check = [\"true\"]\n") else {
        return;
    };
    let out = run(&pr.organizer, "cloud-check request 712", 3);
    // The cloud was not chosen: nothing is to be noted in an acceptance.
    assert!(out.contains("pr_checks"), "{out}");
    assert!(!out.contains("inspection comment") && !out.contains("検収"), "{out}");
    // A Codex session does not send to a cloud session, whatever the setting says.
    let site = pr.site2.with_file_name("site");
    let codex = pr
        .world
        .agent(Kind::Codex, "t", "c0de0000-aaaa-bbbb", Some("organizer"), &site);
    write_whole(&site.join(".config/agent-harness.toml"), SETTINGS);
    git(&site, &["add", "-A"]);
    git(
        &site,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-q",
            "-m",
            "cloud",
        ],
    );
    run(&codex, "cloud-check request 712", 3);
}
