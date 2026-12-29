//! Decision table for private-names (→ docs/decisions/checks.md#公開しない名前の一覧はリポジトリの外に置いて照らす).
//!
//! It builds a stand-in for the harness repository and launches private-names of the built binary with a list of made-up
//! names, named by the variable. No case reads the list of the machine (HOME is inside the scratch directory). The forms
//! a name is found in are checked by the crate's unit tests (crates/agents-harness/src/devtools/private_names.rs).

mod common;

use std::fs;
use std::path::Path;
use std::process::Output;

use common::subcommand::{expect_exit, expect_exit_with_stderr, harness_repo, non_harness_clone};
use common::{Scratch, run_isolated, write};

const LIST_ENV: &str = "AGENTS_HARNESS_PRIVATE_NAMES";

fn run(root: &Path, env: &[(&str, String)]) -> Output {
    run_isolated(root, &["private-names"], env)
}

/// A list file in the scratch directory, named by the variable.
fn listed(scratch: &Scratch, body: &str) -> Vec<(&'static str, String)> {
    let path = scratch.path.join("list");
    fs::write(&path, body).unwrap();
    vec![(LIST_ENV, path.display().to_string())]
}

#[test]
fn a_tracked_name_stops_and_is_not_printed() {
    let scratch = Scratch::new("private-names-hit");
    let root = harness_repo(
        &scratch,
        &[
            ("docs/a.md", "# a\n\nMoss Lantern の実測。\n"),
            ("src/moss_lantern.rs", "// ok\n"),
            ("src/b.rs", "// ok\n"),
        ],
    );
    let env = listed(&scratch, "# made up\nmoss-lantern\n");
    // Failing example: a name in the contents and one in a path.
    let (out, err) = expect_exit_with_stderr(&run(&root, &env), 1);
    assert!(out.contains("docs/a.md:3（一覧の 2 行目）"), "{out}");
    assert!(out.contains("src/***.rs: ファイル名（一覧の 2 行目）"), "{out}");
    assert!(!out.contains("src/b.rs"), "{out}");
    let all = format!("{out}{err}").to_lowercase();
    assert!(!all.contains("moss") && !all.contains("lantern"), "{all}");
    // Passing example: the same clone with a name that is not there.
    let out = expect_exit(&run(&root, &listed(&scratch, "cedar-kettle\n")), 0);
    assert!(out.starts_with("— "), "{out}");
    assert!(out.contains("名前 1・マッチ 0"), "{out}");
}

#[test]
fn the_work_tree_is_read_and_an_untracked_file_is_not() {
    let scratch = Scratch::new("private-names-tree");
    let root = harness_repo(&scratch, &[("docs/a.md", "# a\n")]);
    let env = listed(&scratch, "moss-lantern\n");
    // Passing example: not tracked. Failing example: a tracked file changed after it was added.
    write(&root, "docs/new.md", "moss-lantern\n");
    expect_exit(&run(&root, &env), 0);
    write(&root, "docs/a.md", "moss-lantern\n");
    expect_exit(&run(&root, &env), 1);
}

#[test]
fn without_a_list_it_passes_and_says_that_nothing_was_compared() {
    let scratch = Scratch::new("private-names-none");
    let root = harness_repo(&scratch, &[("docs/a.md", "moss-lantern\n")]);
    // No list at the default place (HOME is the clone), and a list with no name.
    for env in [vec![], listed(&scratch, "# nothing yet\n\n")] {
        let out = expect_exit(&run(&root, &env), 0);
        assert!(out.starts_with("— ") && out.contains("比較していない"), "{out}");
    }
    // The default place is read when it is there.
    write(&root, ".config/agents-harness/private-names", "moss-lantern\n");
    expect_exit(&run(&root, &[]), 1);
}

#[test]
fn a_list_that_cannot_be_compared_stops() {
    let scratch = Scratch::new("private-names-bad");
    let root = harness_repo(&scratch, &[("docs/a.md", "# a\n")]);
    // The variable names a file that is not there, or a directory; a line without a word.
    for path in [scratch.path.join("absent"), scratch.path.clone()] {
        let env = [(LIST_ENV, path.display().to_string())];
        let (_, err) = expect_exit_with_stderr(&run(&root, &env), 1);
        assert!(err.contains("一覧を読めない"), "{err}");
    }
    let (_, err) = expect_exit_with_stderr(&run(&root, &listed(&scratch, "moss\n--\n")), 1);
    assert!(err.contains("2 行目"), "{err}");
    // Not a harness repository.
    expect_exit(&run(&non_harness_clone(&scratch), &[]), 2);
}
