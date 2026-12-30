//! What `records adopt` would do, worked out without writing anything: which set, whether it takes the approvals along, and the unfinished tasks to say (→ docs/decisions/records.md#2-つの記録は行の時刻の順に合わせ読めない行も残す).

use std::collections::BTreeMap;

use super::files::{log_text, under};
use super::sources::{Found, find};
use super::view::View;
use crate::message::io::dirs::Dirs;
use crate::records::core::matching::Match;
use crate::records::core::merge::{hidden, merge};
use crate::records::core::standing::Standing;
use crate::tasks::core::event::parse_lines;
use crate::tasks::core::state::{Phase, Task, fold};
use crate::worker_clone::clones_parent;

/// Why `adopt` does not take the set.
#[derive(Debug)]
pub enum Refusal {
    NoSuch,
    /// The records under this clone's own key are not its own: they are set aside first.
    OwnForeign,
    /// Another clone stands where the set's records were kept.
    Stands(String),
}

#[derive(Debug)]
pub struct Plan {
    pub found: Found,
    /// Unfinished tasks that the merged log no longer shows, with the Issue their clone has now.
    pub hidden: Vec<(Task, String)>,
    /// Unfinished tasks of the set whose clone is not next to this one.
    pub missing: Vec<Task>,
}

impl Plan {
    /// Only records that certainly are this clone's take what the owner approved along.
    pub fn certain(&self) -> bool {
        self.found.matched == Match::Certain
    }
}

fn tasks_of(text: &str) -> BTreeMap<String, Task> {
    fold(&parse_lines(text).0)
}

/// The plan of `adopt <name>` for a set that is not under the clone's key.
pub fn plan(dirs: &Dirs, view: &View, name: &str) -> Result<Plan, Refusal> {
    if matches!(view.standing, Standing::Foreign(_)) {
        return Err(Refusal::OwnForeign);
    }
    let found = find(dirs, view, name).ok_or(Refusal::NoSuch)?;
    if found.matched == Match::Stands {
        let root = found.source.recorded_root().unwrap_or("-").to_string();
        return Err(Refusal::Stands(root));
    }
    let kept = log_text(&under(dirs, &view.key).tasks);
    let added = log_text(&found.set.tasks);
    let (before_kept, before_added) = (tasks_of(&kept), tasks_of(&added));
    let after = tasks_of(&merge(&kept, &added, &|_| true));
    let gone = hidden(&[&before_kept, &before_added], &after)
        .into_iter()
        .map(|(task, now)| (task.clone(), now.to_string()))
        .collect();
    let parent = clones_parent(&view.root);
    let missing = before_added
        .values()
        .filter(|task| task.phase != Phase::Done && !parent.join(&task.clone).is_dir())
        .cloned()
        .collect();
    Ok(Plan {
        found,
        hidden: gone,
        missing,
    })
}
