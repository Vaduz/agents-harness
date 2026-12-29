//! Decision table of the sentence `session-start` gives to a session that runs in a clone without a role.

use crate::common::{self, Scratch, git_tree, write};
use crate::{SESSION, context, run_hook};
use serde_json::json;
use std::path::{Path, PathBuf};

/// What the sentence starts with (the words of the first clause).
const MARK: &str = "このセッションのペインには役割（AGENT_ROLE）が無く、役割プロンプトも渡されていない";

/// The Organizer's clone `repo` with a remote and one commit, and (when `workers` is true) the Worker clone `repo2` cloned from that remote next to it.
fn clones(scratch: &Scratch, workers: bool) -> (PathBuf, Option<PathBuf>) {
    let root = git_tree(scratch, &[("a.txt", "a\n")]);
    let remote = scratch.path.join("remote.git");
    common::git(
        &scratch.path,
        &["init", "-q", "--bare", "-b", "main", remote.to_str().unwrap()],
    );
    common::git(&root, &["remote", "add", "origin", remote.to_str().unwrap()]);
    common::git(
        &root,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "commit",
            "-q",
            "-m",
            "x",
        ],
    );
    common::git(&root, &["push", "-q", "origin", "HEAD:main"]);
    let worker = workers.then(|| {
        let dir = scratch.path.join("repo2");
        common::git(
            &scratch.path,
            &["clone", "-q", remote.to_str().unwrap(), dir.to_str().unwrap()],
        );
        dir
    });
    (root, worker)
}

/// What the hook says at the start of a session in `root`, with the environment `env`.
fn said(root: &Path, env: &[(&str, String)]) -> String {
    context(&run_hook(
        root,
        "session-start",
        &json!({"cwd": root.display().to_string(), "session_id": SESSION, "source": "startup"}),
        env,
    ))
}

fn pane() -> (&'static str, String) {
    ("TMUX_PANE", "%1".to_string())
}

#[test]
fn a_pane_without_a_role_in_a_worker_clone_or_an_organizer_clone_with_a_worker_is_told() {
    let scratch = Scratch::new("start-role");
    let (organizer, worker) = clones(&scratch, true);
    let worker = worker.unwrap();
    // Failing: no role, in a tmux pane, in the Worker's clone and in the Organizer's clone that has a Worker clone next to it. The suggested role follows the place.
    let got = said(&worker, &[pane()]);
    assert!(got.contains(MARK), "{got}");
    assert!(got.contains("（repo2 は Worker の clone）"), "{got}");
    assert!(
        got.contains("Organizer に harness restart --worker 2 --resume --from-config の実行を依頼する")
            && got.contains("ユーザに伝えて了承を得てから")
            && !got.contains("--role worker")
            && !got.contains("--new"),
        "{got}"
    );
    let got = said(&organizer, &[pane()]);
    assert!(got.contains(MARK), "{got}");
    assert!(
        got.contains("ユーザに伝えて了承を得てから、harness restart --role organizer --resume --from-config")
            && !got.contains("引き継がれない")
            && !got.contains("--new"),
        "{got}"
    );
    assert!(got.contains("Worker の clone を隣に持つ Organizer の clone"), "{got}");
}

#[test]
fn a_session_with_a_role_outside_a_pane_in_a_lone_clone_or_with_the_notice_off_is_not_told() {
    let scratch = Scratch::new("start-role-quiet");
    let (organizer, worker) = clones(&scratch, true);
    let worker = worker.unwrap();
    // Passing: the role is there (the launcher's form), not in a tmux pane, and the key off. A role that is only blanks counts as none, so it is told.
    assert!(!said(&worker, &[pane(), ("AGENT_ROLE", "worker".into())]).contains(MARK));
    assert!(!said(&organizer, &[pane(), ("AGENT_ROLE", "organizer".into())]).contains(MARK));
    assert!(!said(&worker, &[]).contains(MARK), "outside a tmux pane");
    assert!(said(&worker, &[pane(), ("AGENT_ROLE", "  ".into())]).contains(MARK));
    write(
        &worker,
        ".config/agent-harness.toml",
        "[advisory]\nrole_notice = false\n",
    );
    assert!(!said(&worker, &[pane()]).contains(MARK), "role_notice = false");
    write(
        &worker,
        ".config/agent-harness.toml",
        "[advisory]\nrole_notice = true\n",
    );
    assert!(said(&worker, &[pane()]).contains(MARK), "role_notice = true");
}

#[test]
fn an_organizer_clone_with_no_worker_clone_is_not_told() {
    let scratch = Scratch::new("start-role-lone");
    let (organizer, _) = clones(&scratch, false);
    // Passing: one clone alone (nobody to give a role to).
    assert!(!said(&organizer, &[pane()]).contains(MARK));
}
