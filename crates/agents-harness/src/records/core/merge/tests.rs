use super::*;
use crate::stats::core::runs::runs_of;
use crate::tasks::core::event::{Event, Kind, parse_lines, sample};
use crate::tasks::core::state::fold;

fn line(issue: &str, at: &str, kind: Kind) -> String {
    let mut event = sample(kind);
    (event.issue, event.at) = (issue.into(), at.into());
    format!("{}\n", event.to_json())
}

fn assigned() -> Kind {
    Kind::Assigned {
        session: None,
        message: None,
        note: None,
        flow: None,
        merge_method: None,
    }
}

fn events(text: &str) -> Vec<Event> {
    parse_lines(text).0
}

#[test]
fn the_lines_of_both_logs_come_in_the_order_of_their_times_and_none_is_lost() {
    let kept = "{\"at\":\"2\",\"event\":\"x\"}\nnot json\n{\"at\":\"5\",\"event\":\"y\"}\n";
    let added = "{\"at\":\"1\"}\n{\"at\":\"3\",\"unknown_to_this_version\":1}\n{\"at\":\"5\",\"event\":\"y\"}\n";
    let merged = merge(kept, added, &|_| true);
    // The line that is no JSON stays behind the line it followed; the line both hold is there once.
    assert_eq!(
        merged,
        "{\"at\":\"1\"}\n{\"at\":\"2\",\"event\":\"x\"}\nnot json\n{\"at\":\"3\",\"unknown_to_this_version\":1}\n{\"at\":\"5\",\"event\":\"y\"}\n"
    );
    assert_eq!(merge(&merged, added, &|_| true), merged);
    assert_eq!(merge("", added, &|_| true), added);
}

#[test]
fn approvals_and_the_notice_that_one_waits_stay_behind_for_records_that_are_only_possibly_ours() {
    let added = "{\"at\":\"1\",\"event\":\"approved\"}\n{\"at\":\"2\",\"event\":\"unapproved_seen\"}\n{\"at\":\"3\",\"event\":\"sent\"}\n";
    assert_eq!(
        merge("", added, &without_approvals),
        "{\"at\":\"3\",\"event\":\"sent\"}\n"
    );
    assert_eq!(merge("", added, &|_| true), added);
}

#[test]
fn both_readers_see_the_merged_log_and_an_unfinished_task_it_hides_is_named() {
    // At the former place the clone held Issue 7 (not done); after the move it got Issue 9, which is done.
    let former = line("7", "2026-12-01T00:00:00.000Z", assigned());
    let later = [
        line("9", "2026-12-02T00:00:00.000Z", assigned()),
        line("9", "2026-12-03T00:00:00.000Z", Kind::Withdrawn { reason: None }),
    ]
    .concat();
    let merged = merge(&later, &former, &|_| true);
    let (before_former, before_later, after) = (fold(&events(&former)), fold(&events(&later)), fold(&events(&merged)));
    assert_eq!(after["repo4"].issue, "9");
    let found = hidden(&[&before_former, &before_later], &after);
    assert_eq!(
        found
            .iter()
            .map(|(task, now)| (task.issue.as_str(), *now))
            .collect::<Vec<_>>(),
        [("7", "9")]
    );
    let runs: Vec<String> = runs_of(&events(&merged)).into_iter().map(|run| run.issue).collect();
    assert_eq!(runs, ["7", "9"]);
    // Failing: nothing is hidden when the later log has no task, or when the unfinished one was done at the former place.
    let alone = fold(&events(&merge("", &former, &|_| true)));
    assert!(hidden(&[&before_former], &alone).is_empty());
    let done = [
        former,
        line("7", "2026-12-01T01:00:00.000Z", Kind::Withdrawn { reason: None }),
    ]
    .concat();
    let after = fold(&events(&merge(&later, &done, &|_| true)));
    assert!(hidden(&[&fold(&events(&done)), &before_later], &after).is_empty());
}

#[test]
fn taking_an_adoption_back_leaves_what_was_there_and_what_was_written_since() {
    let before = "{\"at\":\"1\",\"own\":1}\n{\"at\":\"2\",\"both\":1}\n";
    let added = "{\"at\":\"2\",\"both\":1}\n{\"at\":\"3\",\"theirs\":1}\n";
    let current = format!("{}{{\"at\":\"4\",\"since\":1}}\n", merge(before, added, &|_| true));
    // Their line goes. The line both held, and the one written after the adoption, stay.
    assert_eq!(
        without(&current, added, before),
        format!("{before}{{\"at\":\"4\",\"since\":1}}\n")
    );
    // Failing: with nothing added, nothing is taken.
    assert_eq!(without(&current, "", before), current);
}
