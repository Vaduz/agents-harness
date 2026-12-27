//! Decision table for `lint` alone: a fake linter does not receive the caller's `PYTHONPATH`.

use crate::common::{self, Scratch, bare_path, fake_bin, git_tree, run_isolated};
use crate::{CALLER, received};

#[test]
fn a_linter_does_not_receive_the_callers_pythonpath() {
    let scratch = Scratch::new("child-env-lint");
    let root = git_tree(&scratch, &[("a.sh", "echo\n")]);
    fake_bin(
        &root.join(".tools/bin"),
        "shellcheck",
        &format!(
            "echo \"${{PYTHONPATH-unset}}\" > '{}'",
            root.join("lint.seen").display()
        ),
    );
    let path = format!(
        "{}:{}",
        root.join(".tools/bin").display(),
        bare_path(root.parent().unwrap())
    );
    let env = [
        ("HOME", root.parent().unwrap().display().to_string()),
        ("PATH", path),
        ("PYTHONPATH", CALLER.to_string()),
    ];
    let done = run_isolated(&root, &["lint"], &env);
    assert_eq!(done.status.code(), Some(0), "{}", common::text(&done.stdout));
    assert_eq!(received(&root, "lint.seen"), "unset\n");
}
