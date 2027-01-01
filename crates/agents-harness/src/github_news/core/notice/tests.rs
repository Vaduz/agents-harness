use super::*;
use crate::github_news::core::written::digest;
use crate::tasks::core::cloud::{Kind, Report, render};

fn item(id: u64, association: &'static str, body: &str) -> Item {
    Item {
        source: Source::Comments,
        id,
        number: 7,
        pull: false,
        association,
        login: "owner".into(),
        body: body.into(),
        created: "2027-01-01T10:00:00Z".into(),
        updated: "2027-01-01T10:00:00Z".into(),
        only_commented: false,
    }
}

fn record(body: &str) -> Record {
    Record {
        digest: digest(body).unwrap(),
        at_ms: crate::iso::parse("2027-01-01T10:00:00Z").unwrap(),
        mark: "a".into(),
    }
}

fn said(state: &mut State, new: &[Item], now_ms: i64) -> Option<String> {
    compose(state, ("o/n", "https://github.com/o/n"), new, false, now_ms, Lang::En)
}

#[test]
fn a_record_hides_only_what_the_account_of_gh_wrote() {
    let mut records = vec![record("x")];
    let mut other = item(1, "NONE", "x");
    other.login = "somebody".into();
    // Failing: another account with the same words. Passing: the account gh writes with.
    assert!(told(&other, "owner", &mut records));
    assert_eq!(records.len(), 1);
    assert!(!told(&item(2, "OWNER", "x"), "Owner", &mut records));
    assert!(records.is_empty());
}

#[test]
fn only_one_of_the_repository_can_hide_a_comment_with_the_mark_of_a_check_result() {
    let marked = format!("text\n{BEGIN}n -->\n");
    let quoted = format!("> {BEGIN}n -->\n");
    let mut none = Vec::new();
    assert!(!told(&item(1, "OWNER", &marked), "owner", &mut none));
    assert!(told(&item(1, "NONE", &marked), "owner", &mut none));
    assert!(told(&item(1, "OWNER", &quoted), "owner", &mut none));
}

// The notice is how the Organizer learns that a cloud Worker wrote: no `take` has to be waiting.
#[test]
fn what_a_cloud_worker_writes_about_its_task_is_told() {
    for kind in [Kind::Report, Kind::Question, Kind::Blocked] {
        let written = render(&Report {
            mark: "cloud-0123456789abcdef".into(),
            issue: "712".into(),
            kind,
            commit: "0".repeat(40),
            branch: "issue-712".into(),
            summary: "done".into(),
            text: String::new(),
        });
        let mut none = Vec::new();
        assert!(told(&item(1, "OWNER", &written), "owner", &mut none), "{written}");
    }
}

#[test]
fn the_bound_counts_the_messages_of_the_last_hour_that_are_only_about_strangers() {
    let mut state = State::default();
    for id in 0..STRANGERS_AN_HOUR as u64 {
        assert!(said(&mut state, &[item(id, "NONE", "x")], 0).is_some());
    }
    // Over the bound: nothing goes, and what waits is kept and counted.
    let many: Vec<Item> = (10..40).map(|id| item(id, "NONE", "x")).collect();
    assert_eq!(said(&mut state, &many, 1), None);
    assert_eq!((state.held.len(), state.held_more), (LINES, 10));
    // An hour later they go in one message that says how many are not listed.
    let text = said(&mut state, &[], HOUR_MS).unwrap();
    assert!(text.contains("30") && text.contains("10"), "{text}");
    assert_eq!(text.matches("https://").count(), LINES);
    assert_eq!((state.held.len(), state.held_more), (0, 0));
}

#[test]
fn a_message_in_japanese_for_a_repository_that_writes_it() {
    let text = compose(
        &mut State::default(),
        ("o/n", "https://github.com/o/n"),
        &[item(1, "OWNER", "x")],
        true,
        0,
        Lang::Ja,
    )
    .unwrap();
    assert!(
        text.contains("Issue のコメント") && text.contains("読んでいない"),
        "{text}"
    );
    assert_eq!(said(&mut State::default(), &[], 0), None);
}
