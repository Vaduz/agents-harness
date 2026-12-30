//! Decision table for the `session-start-tools` hook.

use crate::common::{Scratch, bare_path, fake_bin, git_tree, text, write};
use crate::{calls, hooks_path, hooks_tree, message, run_hook, start_tools};
use serde_json::json;

#[test]
fn start_tools_leaves_hooks_path_when_other_hooks_exist() {
    // On a clone that has other hooks in `.git/hooks`, it does not point and stays silent (doctor's C12 gives the
    // reason and the steps).
    let scratch = Scratch::new("start-hooks-other");
    let root = hooks_tree(&scratch);
    write(&root, ".git/hooks/commit-msg", "#!/bin/sh\n");
    assert_eq!(text(&start_tools(&root, &[]).stdout), "");
    assert_eq!(
        hooks_path(&root),
        "",
        "core.hooksPath was pointed in a clone that has other hooks"
    );
}

/// A clone with a fake mise that records its calls. `install` makes the dictionary when `works` is true and fails
/// otherwise; `where` answers only once the file is there.
fn dictionary_mise(root: &std::path::Path, works: bool) -> Vec<(&'static str, String)> {
    let bin = root.join(".tools");
    let place = root.parent().unwrap().join("dictionary");
    std::fs::create_dir_all(&place).unwrap();
    let install = if works {
        format!(": > '{}/system_small.dic'", place.display())
    } else {
        "echo 'mise ERROR no network' >&2; exit 1".to_string()
    };
    fake_bin(
        &bin,
        "mise",
        &format!(
            "echo \"$*\" >> '{log}'\ncase \"$1\" in\nwhere) [ -f '{place}/system_small.dic' ] || exit 1; echo '{place}';;\ninstall) {install};;\nesac",
            log = bin.join("calls.log").display(),
            place = place.display()
        ),
    );
    vec![
        ("PATH", format!("{}:{}", bin.display(), bare_path(root))),
        (
            "XDG_STATE_HOME",
            root.parent().unwrap().join("state").display().to_string(),
        ),
    ]
}

fn dictionary_installs(root: &std::path::Path) -> usize {
    calls(root)
        .iter()
        .filter(|call| call.starts_with("install http:sudachidict-small[url="))
        .count()
}

#[test]
fn start_tools_installs_the_search_dictionary_only_where_sudachi_is_chosen() {
    let scratch = Scratch::new("start-dictionary");
    let root = git_tree(&scratch, &[("a.txt", "x\n")]);
    let env = dictionary_mise(&root, true);
    let start = || {
        let payload = json!({"cwd": root.display().to_string()});
        run_hook(&root, "session-start-tools", &payload, &env)
    };
    // The default does not install.
    assert_eq!(text(&start().stdout), "");
    assert_eq!(dictionary_installs(&root), 0);

    write(
        &root,
        ".config/agent-harness.toml",
        "[docs]\nsearch_tokenizer = \"sudachi\"\n",
    );
    assert_eq!(message(&start()), "文書の検索の Sudachi の辞書を入れた（20261015）");
    assert_eq!(dictionary_installs(&root), 1);
    // Once it is there, nothing is done.
    assert_eq!(text(&start().stdout), "");
    assert_eq!(dictionary_installs(&root), 1);
}

#[test]
fn start_tools_does_not_retry_a_failed_dictionary_install_for_a_day() {
    let scratch = Scratch::new("start-dictionary-fail");
    let root = git_tree(&scratch, &[("a.txt", "x\n")]);
    let env = dictionary_mise(&root, false);
    write(
        &root,
        ".config/agent-harness.toml",
        "[docs]\nsearch_tokenizer = \"sudachi\"\n",
    );
    let start = || {
        let payload = json!({"cwd": root.display().to_string()});
        run_hook(&root, "session-start-tools", &payload, &env)
    };
    let first = message(&start());
    assert!(first.contains("mise ERROR no network"), "{first}");
    assert!(first.contains("harness install"), "{first}");
    assert_eq!(text(&start().stdout), "");
    assert_eq!(dictionary_installs(&root), 1);
    // A day later it tries again.
    let mark = root
        .parent()
        .unwrap()
        .join("state/agents-harness/sudachi/20261015.failed");
    let yesterday = std::time::SystemTime::now() - std::time::Duration::from_hours(25);
    std::fs::File::options()
        .write(true)
        .open(&mark)
        .unwrap()
        .set_modified(yesterday)
        .unwrap();
    assert!(message(&start()).contains("mise ERROR no network"));
    assert_eq!(dictionary_installs(&root), 2);
}

#[test]
fn start_tools_installs_missing_linter_tools() {
    let scratch = Scratch::new("start-tools");
    let root = git_tree(&scratch, &[("a.sh", "echo\n")]);
    let bin = root.join(".tools");
    fake_bin(
        &bin,
        "mise",
        &format!(
            "echo \"$*\" >> '{}'\nif [ \"$1\" = which ]; then exit 1; fi\nexit 0",
            root.join(".tools/calls.log").display()
        ),
    );
    let path = vec![("PATH", format!("{}:{}", bin.display(), bare_path(&root)))];
    let done = run_hook(
        &root,
        "session-start-tools",
        &json!({"cwd": root.display().to_string()}),
        &path,
    );
    assert!(
        message(&done).starts_with("linter のツールをインストールした: shellcheck"),
        "{}",
        text(&done.stdout)
    );
    assert_eq!(calls(&root).last().map(String::as_str), Some("install shellcheck"));
    // If it is turned off in the settings, it does nothing.
    write(&root, ".config/agent-harness.toml", "[linters]\ninstall = false\n");
    assert_eq!(
        text(
            &run_hook(
                &root,
                "session-start-tools",
                &json!({"cwd": root.display().to_string()}),
                &path
            )
            .stdout
        ),
        ""
    );
}
