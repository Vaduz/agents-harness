//! Which stages to run in this execution: the stages of the mode, narrowed for a change to documents alone, given the
//! environment of git, and grouped into lanes.

use std::collections::HashMap;
use std::path::Path;

use super::harness;
use super::steps::{self, Step};
use crate::config::{self, value::Value};
use crate::process;

/// Extensions regarded as documentation-only changes.
const DOC_SUFFIXES: &[&str] = &[".md", ".txt"];

/// The stages to run in this execution.
pub(super) struct Chosen {
    pub(super) steps: Vec<Step>,
    /// Whether narrowing to the `docs_only` steps (for a change to documents alone) left none of the steps that existed.
    emptied_by_narrowing: bool,
}

/// Why there is no stage to run.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Idle {
    /// Steps is empty.
    NoSteps,
    /// The steps without `docs_only` were dropped for a change to documents alone and none were left.
    NarrowedAway,
}

impl Chosen {
    /// The reason that nothing runs; `None` if some stage does.
    pub(super) fn idle(&self) -> Option<Idle> {
        self.steps.is_empty().then_some(if self.emptied_by_narrowing {
            Idle::NarrowedAway
        } else {
            Idle::NoSteps
        })
    }
}

/// The changes going into the commit (staged). Separated by `-z`, with unreadable bytes replaced (→
/// docs/decisions/checks.md#検査の出力とファイル名は-utf-8-で読み読めないバイトは-ufffd-に置き換える).
/// Empty if they cannot be obtained.
fn changed_paths(root: &Path) -> Vec<String> {
    match process::git::git(&["diff", "--cached", "--name-only", "-z"], root, 10) {
        Some(done) if done.success() => done
            .stdout
            .split('\0')
            .filter(|name| !name.trim().is_empty())
            .map(str::to_string)
            .collect(),
        _ => Vec::new(),
    }
}

/// Whether the change is documentation-only. false if the changes cannot be obtained (it does not narrow = the safe
/// side).
fn docs_only_change(paths: &[String]) -> bool {
    !paths.is_empty()
        && paths
            .iter()
            .all(|path| DOC_SUFFIXES.iter().any(|suffix| path.ends_with(suffix)))
}

/// The stages to run in this execution. A stage of the derived repository itself is given the environment git passed to
/// the hook, and a stage of the harness itself the environment with it dropped.
pub(super) fn choose(root: &Path, mode: &str, values: &[(String, Value)]) -> Chosen {
    let mut steps = if mode == "harness" {
        harness::steps(root)
    } else {
        steps::from_settings(values)
    };
    let mut emptied_by_narrowing = false;
    if (mode == "pre-commit" || mode == "harness") && docs_only_change(&changed_paths(root)) {
        let before = steps.len();
        steps.retain(|step| step.docs_only);
        emptied_by_narrowing = before > 0 && steps.is_empty();
    }
    give_git_env(&mut steps, mode);
    Chosen {
        steps,
        emptied_by_narrowing,
    }
}

/// Decides which stages are started with the environment git passed to the hook. Every stage of a derived repository is. In
/// harness mode the environment is dropped, except for a stage that asked for it (`git_env` already set): the coverage stage
/// reads `git diff --cached`, which must name the index of the commit being made (`git commit -- <path>` builds a temporary
/// one), or a commit whose paths were not staged first would be judged on no changed line at all.
fn give_git_env(steps: &mut [Step], mode: &str) {
    for step in steps {
        step.git_env = step.git_env || mode != "harness";
    }
}

/// Groups the stages by lane. The lanes are in the order in which they first appear, and the stages in a lane keep the
/// order in which they were written.
pub(super) fn group_lanes(chosen: Vec<Step>) -> Vec<(String, Vec<Step>)> {
    let mut lanes: Vec<(String, Vec<Step>)> = Vec::new();
    let mut positions: HashMap<String, usize> = HashMap::new();
    for step in chosen {
        if let Some(&at) = positions.get(&step.lane) {
            lanes[at].1.push(step);
        } else {
            positions.insert(step.lane.clone(), lanes.len());
            lanes.push((step.lane.clone(), vec![step]));
        }
    }
    lanes
}

/// The number of lanes run at the same time, as the settings say.
pub(super) fn lane_parallel(values: &[(String, Value)], lane_count: usize) -> usize {
    match config::typed::get(values, "PRE_COMMIT_PARALLEL") {
        // If 0, unset, or a non-integer value, the number of lanes. A negative number becomes 1.
        Some(Value::Int(number)) if *number != 0 => (*number).max(1) as usize,
        _ => lane_count,
    }
}

/// The number of lanes that really run at the same time: `parallel`, at least 1 and at most the number of lanes (so that no
/// more is said or started than there are lanes).
pub(super) fn at_once(parallel: usize, lane_count: usize) -> usize {
    parallel.max(1).min(lane_count.max(1))
}

#[cfg(test)]
mod tests {
    use super::super::launch::filter_env;
    use super::*;
    use crate::test_support::{strings, values};

    fn stage(id: &str, git_env: bool) -> Step {
        Step {
            id: id.to_string(),
            cmd: String::new(),
            lane: "a".to_string(),
            docs_only: false,
            git_env,
        }
    }

    fn step(id: &str, lane: &str) -> Step {
        Step {
            id: id.to_string(),
            cmd: format!("run {id}"),
            lane: lane.to_string(),
            docs_only: false,
            git_env: false,
        }
    }

    // A stage of the harness itself runs with `GIT_*` dropped unless it asked for them; a stage of a derived repository always gets them.
    #[test]
    fn harness_mode_keeps_the_git_environment_only_for_a_stage_that_asked_for_it() {
        let mut harness = vec![stage("plain", false), stage("reads-the-index", true)];
        give_git_env(&mut harness, "harness");
        assert_eq!(
            harness.iter().map(|step| step.git_env).collect::<Vec<_>>(),
            [false, true]
        );
        let mut derived = vec![stage("plain", false), stage("reads-the-index", true)];
        give_git_env(&mut derived, "pre-commit");
        assert_eq!(
            derived.iter().map(|step| step.git_env).collect::<Vec<_>>(),
            [true, true]
        );
        let vars = || {
            [("GIT_INDEX_FILE", "/tmp/index"), ("PATH", "/bin")]
                .into_iter()
                .map(|(key, value)| (key.to_string(), value.to_string()))
        };
        let keys = |step: &Step| {
            filter_env(vars(), step)
                .into_iter()
                .map(|(key, _)| key)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            keys(&harness[0]),
            ["PATH"],
            "a plain harness stage does not see the git variables"
        );
        assert_eq!(
            keys(&harness[1]),
            ["GIT_INDEX_FILE", "PATH"],
            "the stage that asked for them sees them"
        );
    }

    #[test]
    fn group_lanes_keeps_the_first_seen_order_of_lanes_and_the_written_order_of_stages() {
        let lanes = group_lanes(vec![
            step("test", "heavy"),
            step("lint", "fast"),
            step("build", "heavy"),
            step("types", "fast"),
        ]);
        let shape: Vec<(String, Vec<String>)> = lanes
            .iter()
            .map(|(name, steps)| (name.clone(), steps.iter().map(|step| step.id.clone()).collect()))
            .collect();
        assert_eq!(
            shape,
            vec![
                ("heavy".to_string(), strings(&["test", "build"])),
                ("fast".to_string(), strings(&["lint", "types"])),
            ]
        );
        assert!(group_lanes(Vec::new()).is_empty());
    }

    #[test]
    fn lane_parallel_uses_the_number_of_lanes_unless_a_nonzero_integer_is_set() {
        let set = |value: Value| values(&[("PRE_COMMIT_PARALLEL", value)]);
        assert_eq!(lane_parallel(&set(Value::Int(2)), 5), 2);
        assert_eq!(lane_parallel(&set(Value::Int(0)), 5), 5);
        assert_eq!(lane_parallel(&set(Value::Int(-3)), 5), 1);
        assert_eq!(lane_parallel(&set(Value::str("2")), 5), 5);
        assert_eq!(lane_parallel(&[], 5), 5);
    }

    #[test]
    fn at_once_is_at_least_one_and_at_most_the_number_of_lanes() {
        assert_eq!(at_once(2, 5), 2);
        assert_eq!(at_once(8, 1), 1);
        assert_eq!(at_once(0, 3), 1);
        assert_eq!(at_once(4, 0), 1);
        assert_eq!(at_once(0, 0), 1);
    }

    #[test]
    fn idle_says_why_nothing_runs_only_when_nothing_does() {
        let chosen = |steps: Vec<Step>, emptied_by_narrowing| Chosen {
            steps,
            emptied_by_narrowing,
        };
        assert_eq!(chosen(Vec::new(), false).idle(), Some(Idle::NoSteps));
        assert_eq!(chosen(Vec::new(), true).idle(), Some(Idle::NarrowedAway));
        assert_eq!(chosen(vec![step("a", "one")], false).idle(), None);
    }

    #[test]
    fn only_documents_make_a_change_documentation_only() {
        let paths = |names: &[&str]| strings(names);
        assert!(docs_only_change(&paths(&["README.md", "notes/a.txt"])));
        assert!(!docs_only_change(&paths(&["README.md", "src/a.rs"])));
        assert!(!docs_only_change(&[]));
    }
}
