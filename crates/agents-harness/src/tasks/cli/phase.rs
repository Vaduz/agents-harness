//! The phase of `harness tasks accept`: the commands the settings name, run in the clone of the Worker that had the task (→ docs/decisions/phases.md#決まった時点フェーズに回すコマンドを設定に書き確認なしで回す).

use super::session::Setup;
use crate::phases::cli::execute::Flow;
use crate::phases::cli::real::run_phase;
use crate::phases::core::plan::Context;
use crate::phases::core::spec::Phase;
use crate::tasks::core::cloud::is_cloud;
use crate::tasks::core::state::Task;

/// Runs `task_accept` for the task that was just accepted (`verb` is `accept`; or, with `checking`, says what would run). The task log is not held here: a command may run for minutes, and the log is every other `tasks` verb's lock.
/// The exit code is 1 only when a row that says `required` failed: the acceptance is already recorded and stays.
pub fn after_finish(setup: &Setup, task: &Task, verb: &str, checking: bool) -> i32 {
    // A withdrawal has no phase.
    // A cloud Worker has no clone here for the commands to run in.
    if verb != "accept" || is_cloud(&task.clone) {
        return 0;
    }
    let context = Context {
        phase: Phase::TaskAccept,
        clone: crate::worker_clone::clone_dir(&setup.here.organizer_root, task.worker),
        settings_root: setup.here.organizer_root.clone(),
        worker: Some(task.worker),
        issue: Some(task.issue.clone()),
        budget_seconds: None,
    };
    i32::from(run_phase(&context, checking) == Flow::Stop)
}
