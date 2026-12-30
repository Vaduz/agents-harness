//! Putting two logs of one repository together: every line of both, in the order of its time, whatever version wrote it (→ docs/decisions/records.md#2-つの記録は行の時刻の順に合わせ読めない行も残す).

use std::collections::{BTreeMap, HashSet};

use serde_json::Value;

use crate::tasks::core::state::{Phase, Task};

/// The lines of the two texts with their time: a line that has none keeps the time of the line before it in its file.
fn timed(text: &str) -> Vec<(String, &str)> {
    let mut at = String::new();
    text.lines()
        .filter(|line| !line.is_empty())
        .map(|line| {
            if let Some(found) = serde_json::from_str::<Value>(line)
                .ok()
                .and_then(|value| value.get("at")?.as_str().map(str::to_string))
            {
                at = found;
            }
            (at.clone(), line)
        })
        .collect()
}

/// The lines of `kept` and `added` in the order of their times (`kept` first at one time). A line of `added` that `kept` holds word for word is left out, so putting the same log in twice changes nothing.
/// `takes` chooses the lines of `added`.
pub fn merge(kept: &str, added: &str, takes: &dyn Fn(&str) -> bool) -> String {
    let held: HashSet<&str> = kept.lines().collect();
    let mut lines = timed(kept);
    lines.extend(
        timed(added)
            .into_iter()
            .filter(|(_, line)| !held.contains(line) && takes(line)),
    );
    // The sort is stable, so lines of one time stay in the order they were put in.
    lines.sort_by(|a, b| a.0.cmp(&b.0));
    lines.iter().flat_map(|(_, line)| [line, "\n"]).collect()
}

/// Whether a line of a schedule log may move with records that are only possibly this repository's: not what the owner approved, and not what says a request waits (so the watch says it again).
pub fn without_approvals(line: &str) -> bool {
    serde_json::from_str::<Value>(line)
        .ok()
        .and_then(|value| value.get("event")?.as_str().map(str::to_string))
        .is_none_or(|event| event != "approved" && event != "unapproved_seen")
}

/// The tasks that were not done in one of the logs and that the merged log no longer shows, because the clone has a later task there: (the task, the Issue the clone has now).
pub fn hidden<'a>(
    before: &[&'a BTreeMap<String, Task>],
    after: &'a BTreeMap<String, Task>,
) -> Vec<(&'a Task, &'a str)> {
    let mut found: Vec<(&Task, &str)> = before
        .iter()
        .flat_map(|tasks| tasks.values())
        .filter(|task| task.phase != Phase::Done)
        .filter_map(|task| {
            let now = after.get(&task.clone)?;
            (now.issue != task.issue).then_some((task, now.issue.as_str()))
        })
        .collect();
    found.sort_by(|a, b| (&a.0.clone, &a.0.issue).cmp(&(&b.0.clone, &b.0.issue)));
    found
}

/// The log `current` without the lines that `added` brought to what `before` held: an adoption taken back. Lines written since are in neither, so they stay.
pub fn without(current: &str, added: &str, before: &str) -> String {
    let held: std::collections::HashSet<&str> = before.lines().collect();
    let brought: std::collections::HashSet<&str> = added.lines().filter(|line| !held.contains(line)).collect();
    let mut left = String::new();
    for line in current.lines().filter(|line| !brought.contains(line)) {
        left.push_str(line);
        left.push('\n');
    }
    left
}

#[cfg(test)]
mod tests;
