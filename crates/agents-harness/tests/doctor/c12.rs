//! C12: the hook that runs the checks before a commit.

use super::support::*;
use crate::common::*;
use std::path::PathBuf;

/// A hook delivered to a tracked location (launches the entry relative to its own position).
const DELIVERED_HOOK: &str = "#!/bin/sh\nexec \"$(dirname \"$0\")/../bin/bootstrap\" check hook\n";

#[test]
fn c12_hook_and_steps() {
    // Failing example: wrote its own check but did not install a hook.
    let rows = templated_rows("doctor-c12-fail", &[], |body| uncomment(&body, "steps = []", STEPS));
    assert_eq!(cell(&rows, "C12", "installed"), FAIL, "{}", evidence(&rows, "C12"));
    // There is no other hook or provider, so the chaining form is not suggested (the reason pointing is not possible is
    // that there is no tracked hook).
    assert!(!cell(&rows, "C12", "remediation").contains("ほかのフックを残すには"));
    // Passing example: install a hook (the plan is built by this executable's check).
    let scratch = Scratch::new("doctor-c12-pass");
    let body = uncomment(&template(&scratch), "steps = []", STEPS);
    let root = git_tree(&scratch, &[(CONFIG, &body)]);
    write_executable(&root, ".git/hooks/pre-commit", HOOK_BODY);
    let rows = doctor(&root);
    assert_eq!(cells(&rows, "C12"), [PASS, PASS, PASS], "{}", evidence(&rows, "C12"));
    // A clone with neither steps nor a hook has nothing set up yet, so missing (all 3 cells).
    let rows = templated_rows("doctor-c12-none", &[], |body| body);
    assert_eq!(
        cells(&rows, "C12"),
        [MISSING, MISSING, MISSING],
        "{}",
        evidence(&rows, "C12")
    );
    assert_eq!(state(&rows, "C12"), "missing");
}

#[test]
fn c12_lists_the_conditions_of_its_cells() {
    // Passing example: a clone with steps and a hook that runs the checks lists every condition as passing, and the document lists
    // the same ones. Failing examples, each dropping one condition: no hook fails only that it exists (the other two of the cell are
    // not checked, the plan is still built); a hook that is not executable fails only that; a hook that does not call the checks
    // fails only that. With empty steps and no hook every condition is missing, for the reason that the item is not used yet; a
    // `core.hooksPath` with no pre-commit leaves the plan not checked, for the reason that the cell before it failed; a hook that
    // launches no checks passes the plan with the reason that only the wiring is read.
    c12_hook_that_runs_checks_lists_every_condition();
    c12_a_dropped_hook_condition_fails_only_itself();
    c12_unused_or_unreadable_hooks_say_why();
}

/// A clone with steps, from a scratch directory that lives as long as the returned value.
fn c12_with_steps(label: &str) -> (PathBuf, Scratch) {
    let scratch = Scratch::new(label);
    let body = uncomment(&template(&scratch), "steps = []", STEPS);
    let root = git_tree(&scratch, &[(CONFIG, &body)]);
    (root, scratch)
}

/// Passing example of C12's conditions: steps and a hook that runs the checks.
fn c12_hook_that_runs_checks_lists_every_condition() {
    let (root, _keep) = c12_with_steps("doctor-c12-conds");
    write_executable(&root, ".git/hooks/pre-commit", HOOK_BODY);
    let rows = doctor(&root);
    assert_eq!(cells(&rows, "C12"), [PASS, PASS, PASS], "{}", evidence(&rows, "C12"));
    let ids: Vec<(String, String, String)> = conditions_of(&rows, "C12");
    let want = [
        ("configured", "configured.fixed"),
        ("installed", "hook.exists"),
        ("installed", "hook.executable"),
        ("installed", "hook.runs_checks"),
        ("invocation", "plan.built"),
    ];
    assert_eq!(
        ids,
        want.map(|(c, id)| (c.to_string(), id.to_string(), PASS.to_string()))
    );
    assert_listed_conditions("C12", &rows, None);
}

/// Failing examples of C12's conditions, each dropping one condition of the hook: no hook, a hook that is not
/// executable, and a hook that does not call the checks.
fn c12_a_dropped_hook_condition_fails_only_itself() {
    let (root, _keep) = c12_with_steps("doctor-c12-conds-nohook");
    let rows = doctor(&root);
    assert_eq!(cells(&rows, "C12"), [PASS, FAIL, PASS]);
    assert_eq!(condition(&rows, "C12", "hook.exists").unwrap().0, FAIL);
    for id in ["hook.executable", "hook.runs_checks"] {
        let (result, reason) = condition(&rows, "C12", id).unwrap();
        assert_eq!(result, "null", "{id}");
        assert!(reason.contains("pre-commit が無い"), "{id}: {reason}");
    }
    assert_eq!(condition(&rows, "C12", "plan.built").unwrap().0, PASS);

    let (root, _keep) = c12_with_steps("doctor-c12-conds-plain");
    write(&root, ".git/hooks/pre-commit", HOOK_BODY);
    let rows = doctor(&root);
    assert_eq!(condition(&rows, "C12", "hook.exists").unwrap().0, PASS);
    assert_eq!(condition(&rows, "C12", "hook.executable").unwrap().0, FAIL);
    assert_eq!(condition(&rows, "C12", "hook.runs_checks").unwrap().0, PASS);
    assert_eq!(cells(&rows, "C12"), [PASS, FAIL, PASS]);

    let (root, _keep) = c12_with_steps("doctor-c12-conds-silent");
    write_executable(&root, ".git/hooks/pre-commit", "#!/bin/sh\nexit 0\n");
    let rows = doctor(&root);
    assert_eq!(condition(&rows, "C12", "hook.executable").unwrap().0, PASS);
    assert_eq!(condition(&rows, "C12", "hook.runs_checks").unwrap().0, FAIL);
    assert_eq!(cells(&rows, "C12"), [PASS, FAIL, PASS]);
}

/// Empty steps and no hook, a `core.hooksPath` with no pre-commit, and a hook that launches no checks: each says why a
/// condition is missing, not checked, or passes only for the wiring.
fn c12_unused_or_unreadable_hooks_say_why() {
    let rows = templated_rows("doctor-c12-conds-none", &[], |body| body);
    assert_eq!(cells(&rows, "C12"), [MISSING, MISSING, MISSING]);
    assert_eq!(conditions_of(&rows, "C12").len(), 5);
    for (_, id, result) in conditions_of(&rows, "C12") {
        assert_eq!(result, MISSING, "{id}");
    }
    assert!(
        condition(&rows, "C12", "plan.built")
            .unwrap()
            .1
            .contains("commit 前のチェックをまだ使っていない")
    );

    let scratch = Scratch::new("doctor-c12-conds-path");
    let root = git_tree(&scratch, &[(CONFIG, &template(&scratch))]);
    git(&root, &["config", "core.hooksPath", "no-such-hooks"]);
    let rows = doctor(&root);
    assert_eq!(condition(&rows, "C12", "hook.exists").unwrap().0, FAIL);
    let (result, reason) = condition(&rows, "C12", "plan.built").unwrap();
    assert_eq!(result, "null");
    assert!(reason.contains("「実体」が fail"), "{reason}");
    assert_eq!(cells(&rows, "C12"), [PASS, FAIL, UNCHECKED]);

    let scratch = Scratch::new("doctor-c12-conds-wiring");
    let root = git_tree(&scratch, &[(CONFIG, &template(&scratch))]);
    write_executable(&root, ".git/hooks/pre-commit", HOOK_BODY);
    let rows = doctor(&root);
    let (result, reason) = condition(&rows, "C12", "plan.built").unwrap();
    assert_eq!(result, PASS);
    assert!(reason.contains("固定のステップだけ"), "{reason}");
}

#[test]
fn c12_delivered_hook_and_missing_hooks_path() {
    // A delivered hook (a quoted entry's check hook) launches the clone's own checks in a derived clone. A hook that git
    // launches exists, so all 3 cells are pass (the item is implemented; that steps is empty is said by C13, which is
    // missing).
    let scratch = Scratch::new("doctor-c12-delivered");
    let root = git_tree(&scratch, &[(CONFIG, &template(&scratch))]);
    write_executable(&root, ".agents/harness/githooks/pre-commit", DELIVERED_HOOK);
    git(&root, &["config", "core.hooksPath", ".agents/harness/githooks"]);
    let rows = doctor(&root);
    assert_eq!(cells(&rows, "C12"), [PASS, PASS, PASS], "{}", evidence(&rows, "C12"));
    assert_eq!(state(&rows, "C12"), "implemented");
    assert_eq!(state(&rows, "C13"), "missing");
    assert_eq!(evidence(&rows, "C12")["hookMode"], "pre-commit");
    // Failing example: even if steps is empty, the runner runs the stage that reads the wiring, so it does not guide
    // with "nothing runs", and it has no guidance of its own: C13 says that steps is empty (a guidance here would overlap).
    let remediation = cell(&rows, "C12", "remediation");
    assert!(remediation.is_empty(), "{remediation}");
    assert!(!cell(&rows, "C13", "remediation").is_empty());
    // In a harness-form clone, the form in which a hook launches check pre-commit also runs the stage that reads the
    // wiring. It has no guidance.
    let harness = Scratch::new("doctor-c12-harness-pre-commit");
    let root = harness_tree(&harness, &[]);
    write_executable(
        &root,
        ".git/hooks/pre-commit",
        "#!/bin/sh\nexec src/agents_harness/bin/bootstrap check pre-commit\n",
    );
    let rows = doctor(&root);
    assert_eq!(cells(&rows, "C12"), [PASS, PASS, PASS], "{}", evidence(&rows, "C12"));
    let remediation = cell(&rows, "C12", "remediation");
    assert!(remediation.is_empty(), "{remediation}");
    assert_eq!(state(&rows, "C12"), "implemented");
    // Failing example: an explicit core.hooksPath points to a location with no hook.
    let missing = Scratch::new("doctor-c12-hooks-path");
    let root = git_tree(&missing, &[(CONFIG, &template(&missing))]);
    git(&root, &["config", "core.hooksPath", "no-such-hooks"]);
    let rows = doctor(&root);
    assert_eq!(cell(&rows, "C12", "installed"), FAIL);
    assert!(cell(&rows, "C12", "remediation").contains("no-such-hooks"));
}

#[test]
fn c12_tracked_hook_without_hooks_path() {
    // Failing example: a delivered hook exists but core.hooksPath is not pointing at it (a new clone before the process
    // that points it automatically has run). git does not launch the hook, so even if steps is empty, the checks the
    // hook runs (the wiring-reading stage the runner has) do not run.
    let scratch = Scratch::new("doctor-c12-unwired");
    let root = git_tree(&scratch, &[(CONFIG, &template(&scratch))]);
    write_executable(&root, ".agents/harness/githooks/pre-commit", DELIVERED_HOOK);
    let rows = doctor(&root);
    assert_eq!(
        cells(&rows, "C12"),
        [PASS, FAIL, UNCHECKED],
        "{}",
        evidence(&rows, "C12")
    );
    assert_eq!(state(&rows, "C12"), "defect");
    // The guidance is given with the path of that clone's bootstrap, not the bare name harness.
    let remediation = cell(&rows, "C12", "remediation");
    assert!(
        remediation.contains("。.agents/harness/bin/bootstrap git-hooks を実行する（"),
        "{remediation}"
    );
    // Passing example: point core.hooksPath in the same clone (steps is empty, so it is the delivered-hook branch. All 3
    // cells pass).
    git(&root, &["config", "core.hooksPath", ".agents/harness/githooks"]);
    let rows = doctor(&root);
    assert_eq!(cells(&rows, "C12"), [PASS, PASS, PASS], "{}", evidence(&rows, "C12"));
    // A clone that has a reason it cannot be pointed (another hook in .git/hooks/) also fails, because the checks are
    // not running. The guidance is the reason it was not written and the chaining form.
    let other = Scratch::new("doctor-c12-unwired-other");
    let root = git_tree(&other, &[(CONFIG, &template(&other))]);
    write_executable(&root, ".agents/harness/githooks/pre-commit", DELIVERED_HOOK);
    write_executable(&root, ".git/hooks/commit-msg", "#!/bin/sh\nexit 0\n");
    let rows = doctor(&root);
    assert_eq!(
        cells(&rows, "C12"),
        [PASS, FAIL, UNCHECKED],
        "{}",
        evidence(&rows, "C12")
    );
    assert_eq!(state(&rows, "C12"), "defect");
    let remediation = cell(&rows, "C12", "remediation");
    assert!(
        remediation.contains("commit-msg") && remediation.contains("ほかのフックを残すには"),
        "{remediation}"
    );
    // The same for a harness-form clone. The self-check the hook launches (check --harness) does not depend on steps.
    let harness = Scratch::new("doctor-c12-unwired-harness");
    let root = harness_tree(&harness, &[]);
    write_executable(&root, "src/agents_harness/githooks/pre-commit", DELIVERED_HOOK);
    let rows = doctor(&root);
    assert_eq!(
        cells(&rows, "C12"),
        [PASS, FAIL, UNCHECKED],
        "{}",
        evidence(&rows, "C12")
    );
    assert_eq!(state(&rows, "C12"), "defect");
    // In the harness repository, the bare name harness launches the version installed on the user's machine, so the
    // guidance uses this clone's bootstrap.
    let remediation = cell(&rows, "C12", "remediation");
    assert!(
        remediation.contains("。src/agents_harness/bin/bootstrap git-hooks を実行する（")
            && remediation.contains("src/agents_harness/githooks"),
        "{remediation}"
    );
    git(&root, &["config", "core.hooksPath", "src/agents_harness/githooks"]);
    let rows = doctor(&root);
    assert_eq!(cell(&rows, "C12", "installed"), PASS, "{}", evidence(&rows, "C12"));
}
