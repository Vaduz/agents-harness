use super::*;

fn seen(pid: u32, status: &str, is_self: bool) -> Seen {
    Seen {
        pid,
        status: Status::from_host(Some(status)),
        is_self,
    }
}

#[test]
fn each_phase_asks_for_what_keeps_the_running_work_safe() {
    assert_eq!(guard_of(Phase::WorkerAdd), Guard::Empty);
    assert_eq!(guard_of(Phase::WorkerRemove), Guard::Free);
    assert_eq!(guard_of(Phase::TaskAccept), Guard::Idle);
    assert_eq!(guard_of(Phase::SessionStart), Guard::OnlyThisOne);
}

#[test]
fn the_sessions_in_the_clone_decide_whether_a_phase_runs() {
    // (guard, sessions, runs)
    let cases: Vec<(Guard, Vec<Seen>, bool)> = vec![
        // Passing examples.
        (Guard::Free, vec![seen(1, "busy", false)], true),
        (Guard::Empty, vec![], true),
        (Guard::Idle, vec![], true),
        (Guard::Idle, vec![seen(1, "idle", false), seen(2, "idle", false)], true),
        (Guard::OnlyThisOne, vec![seen(1, "busy", true)], true),
        (Guard::OnlyThisOne, vec![], true),
        // Failing examples: a session where there must be none, one that is not idle (busy, waiting, unreadable), and another session beside the starting one.
        (Guard::Empty, vec![seen(1, "idle", false)], false),
        (Guard::Idle, vec![seen(1, "busy", false)], false),
        (
            Guard::Idle,
            vec![seen(1, "idle", false), seen(2, "waiting", false)],
            false,
        ),
        (Guard::Idle, vec![seen(1, "?", false)], false),
        (
            Guard::OnlyThisOne,
            vec![seen(1, "busy", true), seen(2, "idle", false)],
            false,
        ),
    ];
    for (guard, sessions, runs) in cases {
        assert_eq!(judge(guard, &sessions).is_ok(), runs, "{guard:?} {sessions:?}");
    }
    assert!(
        judge(Guard::Empty, &[seen(7, "idle", false)])
            .unwrap_err()
            .contains("1 個")
    );
    assert!(
        judge(Guard::Idle, &[seen(7, "busy", false)])
            .unwrap_err()
            .contains("pid 7")
    );
}

#[test]
fn a_directory_beside_the_clone_with_a_name_that_starts_the_same_is_not_in_it() {
    use crate::worker_clone::inside;
    use std::path::Path;
    let inside = |cwd: &str, root: &str| inside(Path::new(cwd), Path::new(root));
    assert!(inside("/w/app", "/w/app"));
    assert!(inside("/w/app/", "/w/app"));
    assert!(inside("/w/app/crates/x", "/w/app"));
    assert!(!inside("/w/app2", "/w/app"));
    assert!(!inside("/w", "/w/app"));
}
