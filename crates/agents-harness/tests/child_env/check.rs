//! Decision table for `check` alone: a step does not receive the caller's `PYTHONPATH`, but receives the one its own cmd sets.

use crate::common::{self, Scratch, run_isolated, write};
use crate::{CALLER, received};

#[test]
fn a_step_does_not_receive_the_callers_pythonpath_but_receives_its_own() {
    let scratch = Scratch::new("child-env-step");
    let root = scratch.path.join("clone");
    write(&root, ".agents/harness/.keep", "");
    write(
        &root,
        ".config/agent-harness.toml",
        "[git.pre_commit]\nenabled = true\nsteps = [\n  \
         { id = \"plain\", cmd = \"echo \\\"${PYTHONPATH-unset}\\\" > plain.seen\", lane = \"one\" },\n  \
         { id = \"own\", cmd = \"PYTHONPATH=src; export PYTHONPATH; echo \\\"$PYTHONPATH\\\" > own.seen\", lane = \"two\" },\n]\n",
    );
    common::git_unchecked(&root, &["init", "-q", "."]);
    let env = [("PYTHONPATH", CALLER.to_string())];
    let done = run_isolated(&root, &["check"], &env);
    assert_eq!(done.status.code(), Some(0), "{}", common::text(&done.stdout));
    // Failing example: the caller's value would be written here if it reached the step.
    assert_eq!(received(&root, "plain.seen"), "unset\n");
    // Passing example: a value that the cmd sets on its own side reaches the grandchild.
    assert_eq!(received(&root, "own.seen"), "src\n");
}
