//! The task of the clone at a path, for the parts that act on one clone: the SessionStart hook, the first input of a new conversation, what a restart or a clear may do, and tmp-clean. Each reads only; nothing here creates anything.

use std::path::Path;

use crate::clone_place::here_of;
use crate::tasks::core::state::{Phase, Task, fold};
use crate::tasks::io::store::TaskLog;
use crate::worker_clone::Place;

/// The place of the clone at `root` and its task. The task is None when the clone is not a Worker's, has no task, or the log cannot be read.
fn read(root: &Path) -> (Place, Option<Task>) {
    let here = here_of(root);
    let task = match (&here.place, crate::message::io::dirs::current()) {
        (Place::Worker { .. }, Ok(dirs)) if crate::records::io::access::usable(&dirs, &here.organizer_root) => {
            fold(&TaskLog::of(&dirs, &here.repo).read().0).remove(&here.name)
        }
        _ => None,
    };
    (here.place, task)
}

/// The sentence for the SessionStart hook of a session that starts in a Worker clone holding a task that is not done. None elsewhere, with no log, and with nothing held.
pub fn session_note(root: &Path) -> Option<String> {
    crate::tasks::core::note::session_note(&read(root).1?)
}

/// The phase of the task of the Worker clone at `root`. None elsewhere (not a Worker clone), with no log, and when the clone has no task
/// (→ docs/decisions/restart.md#担当が終わった-worker-のペインは-clear-で会話を替え建て直しは遅れたバージョンのときに限る).
pub fn phase_of(root: &Path) -> Option<Phase> {
    read(root).1.map(|task| task.phase)
}

/// The first input of a new conversation started in the clone at `root`, when it is a Worker clone whose task is being worked. None elsewhere, with no log, and when nothing is being worked
/// (→ docs/decisions/restart.md#作業中の担当を持つ-clone-の新しい会話には担当を言う最初の入力を渡す).
pub fn first_prompt(root: &Path) -> Option<String> {
    crate::tasks::core::note::first_prompt(&read(root).1?)
}

/// The place of the clone at `root` and the phase of its task, for deciding what a restart may clear.
pub fn task_phase(root: &Path) -> (Place, Option<Phase>) {
    let (place, task) = read(root);
    (place, task.map(|task| task.phase))
}
