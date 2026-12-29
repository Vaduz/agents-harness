use std::path::Path;

use crate::clone_with;
use crate::common::{Scratch, run_isolated, text};

fn list(root: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let mut full = vec!["phases", "list"];
    full.extend_from_slice(args);
    let state = root.with_file_name("state").display().to_string();
    let done = run_isolated(root, &full, &[("XDG_STATE_HOME", state)]);
    (done.status.code(), text(&done.stdout), text(&done.stderr))
}

#[test]
fn list_shows_what_head_holds_and_check_ends_with_1_on_a_mistake() {
    let scratch = Scratch::new("phases-list");
    let good = "[[phase.task_accept]]\nlabel = \"clean\"\ncommand = \"cargo\"\nargs = [\"clean\"]\nrequired = true\n";
    let root = clone_with(&scratch, Some(good));
    let (code, out, _) = list(&root, &[]);
    assert_eq!(code, Some(0));
    assert!(
        out.contains("clean: cargo clean（タイムアウト 600 秒。失敗したら元の操作を止める）")
            && out.contains("worker_add: "),
        "{out}"
    );
    let (code, out, _) = list(&root, &["--check"]);
    assert_eq!((code, out.contains("誤りは無い")), (Some(0), true));
    let (code, out, _) = list(&root, &["--json"]);
    assert_eq!(code, Some(0));
    let value: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(value["phases"][2]["phase"], "task_accept");
    assert_eq!(value["phases"][2]["rows"][0]["required"], true);
    assert_eq!(value["phases"][3]["guard"], "only_this_one");
    // Failing example: a `required` row at the start of a session, an unknown key, and a phase that does not exist; `--check` ends with 1 and says why, and `list` runs nothing either way.
    let scratch = Scratch::new("phases-list-bad");
    let bad = "[[phase.session_start]]\ncommand = \"a\"\nrequired = true\n\n[[phase.worker_add]]\ncommand = \"a\"\nrun_on = [\"x\"]\n\n[[phase.task_assign]]\ncommand = \"a\"\n";
    let root = clone_with(&scratch, Some(bad));
    let (code, _, err) = list(&root, &["--check"]);
    assert_eq!(code, Some(1));
    for said in [
        "session_start の 1 番目を除いた",
        "知らないキー run_on",
        "知らないフェーズ task_assign",
    ] {
        assert!(err.contains(said), "{said}: {err}");
    }
    let (code, out, _) = list(&root, &[]);
    assert_eq!((code, out.contains("設定の誤り:")), (Some(1), true));
}

#[test]
fn a_directory_that_is_no_clone_of_a_repository_has_no_phases() {
    let scratch = Scratch::new("phases-outside");
    let (code, _, err) = list(&scratch.path, &[]);
    assert_eq!(code, Some(1));
    assert!(err.contains("フェーズを持つリポジトリが無い"), "{err}");
}
