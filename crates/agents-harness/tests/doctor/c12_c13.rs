//! C12 and C13: the two items judged in one clone.

use super::support::*;
use crate::common::*;

// C12 and C13 do not depend on what is staged. `check pre-commit` narrows its plan to the `docs_only` steps when only
// documents are staged, so a doctor that read that plan would call a step without `docs_only` "not in the plan". Failing
// example: the plan of `check pre-commit` with only a document staged has no `own` (the narrowing that doctor must not
// copy). Passing example: with the same settings, C12 and C13 are implemented with only a document staged and with nothing
// staged, and the plan in the evidence has `own` in both.
#[test]
fn c12_c13_do_not_depend_on_the_index() {
    let scratch = Scratch::new("doctor-c13-index");
    let body = uncomment(&template(&scratch), "steps = []", STEPS);
    let root = git_tree(&scratch, &[(CONFIG, &body), ("README.md", "one\n")]);
    git(
        &root,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "commit",
            "-q",
            "-m",
            "base",
        ],
    );
    write_executable(&root, ".git/hooks/pre-commit", HOOK_BODY);
    let ids = |rows: &Rows| strings(&evidence(rows, "C13")["inPlan"]);
    // Nothing is staged.
    let rows = doctor(&root);
    assert_eq!(cells(&rows, "C12"), [PASS, PASS, PASS], "{}", evidence(&rows, "C12"));
    assert_eq!(cells(&rows, "C13"), [PASS, PASS, PASS], "{}", evidence(&rows, "C13"));
    assert_eq!(ids(&rows), ["own"]);
    // Only a document is staged: the plan of `check pre-commit` loses `own` (the failing example)...
    write(&root, "README.md", "one\ntwo\n");
    git(&root, &["add", "README.md"]);
    let narrowed = run_isolated(&root, &["check", "pre-commit", "--plan", "--json"], &[]);
    let narrowed = String::from_utf8_lossy(&narrowed.stdout).into_owned();
    assert!(!narrowed.contains("\"own\""), "{narrowed}");
    // ...but C12 and C13 stay the same.
    let rows = doctor(&root);
    assert_eq!(cells(&rows, "C12"), [PASS, PASS, PASS], "{}", evidence(&rows, "C12"));
    assert_eq!(cells(&rows, "C13"), [PASS, PASS, PASS], "{}", evidence(&rows, "C13"));
    assert_eq!(state(&rows, "C13"), "implemented");
    assert_eq!(ids(&rows), ["own"]);
}
