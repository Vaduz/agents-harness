use super::*;
use crate::cloud_check::core::result::{Step, Tree, render};
use crate::marked::TRUSTED;

const NONCE: &str = "0123456789abcdef";

fn commit() -> String {
    "a".repeat(40)
}

fn expected() -> Expected {
    Expected {
        nonce: NONCE.to_string(),
        commit: commit(),
        steps: vec!["prepare".to_string(), "check".to_string()],
    }
}

fn good() -> RunResult {
    let tree = Tree {
        head: commit(),
        clean: true,
    };
    let step = |command: &str| Step {
        command: command.to_string(),
        exit: 0,
        seconds: 1,
        not_run: Vec::new(),
        tail: Vec::new(),
    };
    RunResult {
        nonce: NONCE.to_string(),
        commit: commit(),
        before: tree.clone(),
        after: tree,
        root: "not-root".to_string(),
        steps: vec![step("prepare"), step("check")],
    }
}

fn posted(result: &RunResult) -> Comment {
    Comment {
        association: "OWNER".to_string(),
        body: render(result),
    }
}

fn with(change: impl FnOnce(&mut RunResult)) -> Verdict {
    let mut result = good();
    change(&mut result);
    judge(&expected(), &[posted(&result)])
}

fn invalid(verdict: &Verdict) -> bool {
    matches!(verdict, Verdict::Invalid(_))
}

#[test]
fn only_a_whole_run_of_the_asked_commit_with_every_command_at_zero_is_a_success() {
    // Passing example.
    assert_eq!(with(|_| {}), Verdict::Passed(good()));
    // Failing examples: a command that failed (a verdict of its own: the checks ran and failed).
    assert!(matches!(with(|r| r.steps[1].exit = 1), Verdict::Failed(_)));
    // The failing command before a clean-up that left the tree changed is still a failure.
    assert!(matches!(
        with(|r| {
            r.steps[1].exit = 2;
            r.after.clean = false;
        }),
        Verdict::Failed(_)
    ));
    // Another commit: asked for, checked out before the run, or left after it.
    assert!(invalid(&with(|r| r.commit = "b".repeat(40))));
    assert!(invalid(&with(|r| r.before.head = "b".repeat(40))));
    assert!(invalid(&with(|r| r.after.head = "b".repeat(40))));
    // Changes in the working tree, before or after.
    assert!(invalid(&with(|r| r.before.clean = false)));
    assert!(invalid(&with(|r| r.after.clean = false)));
    // A run that did not run every command asked for, or others: one missing, one more, another order, none.
    assert!(invalid(&with(|r| {
        r.steps.pop();
    })));
    assert!(invalid(&with(|r| r.steps.push(r.steps[0].clone()))));
    assert!(invalid(&with(|r| r.steps.reverse())));
    assert!(invalid(&with(|r| r.steps.clear())));
}

#[test]
fn a_missing_untrusted_edited_or_doubled_result_is_not_a_success() {
    // A result that is not there (no comment, a comment of another run, one that was never ended).
    assert_eq!(judge(&expected(), &[]), Verdict::Pending);
    let mut other = good();
    other.nonce = "fedcba9876543210".to_string();
    assert_eq!(judge(&expected(), &[posted(&other)]), Verdict::Pending);
    let cut = Comment {
        association: "OWNER".to_string(),
        body: render(&good())
            .split("<!-- harness-cloud-check end")
            .next()
            .unwrap()
            .to_string(),
    };
    assert!(invalid(&judge(&expected(), &[cut])));
    // Anyone can comment on a public pull request: only the author with a part in the repository is read.
    for association in ["NONE", "CONTRIBUTOR", "FIRST_TIME_CONTRIBUTOR", ""] {
        let comment = Comment {
            association: association.to_string(),
            ..posted(&good())
        };
        assert_eq!(judge(&expected(), &[comment]), Verdict::Pending, "{association}");
    }
    for association in TRUSTED {
        let comment = Comment {
            association: association.to_string(),
            ..posted(&good())
        };
        assert!(
            matches!(judge(&expected(), &[comment]), Verdict::Passed(_)),
            "{association}"
        );
    }
    // The same result twice is one; two that differ are none.
    assert!(matches!(
        judge(&expected(), &[posted(&good()), posted(&good())]),
        Verdict::Passed(_)
    ));
    let mut second = good();
    second.steps[0].seconds = 9;
    assert!(invalid(&judge(&expected(), &[posted(&good()), posted(&second)])));
}

#[test]
fn the_trusted_associations_are_those_of_the_rule_the_agents_follow() {
    let rules = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../src/agents_harness/docs/agent-rules.md"
    ));
    let line = rules
        .lines()
        .find(|line| line.starts_with("- 関係者は、GitHub の `author_association` が"))
        .expect("the line of the rule");
    // The words in backticks after the name of the field.
    let named: Vec<&str> = line.split('`').skip(3).step_by(2).collect();
    assert_eq!(named, TRUSTED);
}
