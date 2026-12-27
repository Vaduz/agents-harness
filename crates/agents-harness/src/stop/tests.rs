//! The arguments of `harness stop`, and the words of the reasons that are shown.

use super::members::Reason;
use super::*;
use crate::test_support::strings;

fn run(check: bool, force: bool, socket: &[&str]) -> Request {
    Request::Run {
        check,
        force,
        socket: strings(socket),
    }
}

#[test]
fn the_arguments_ask_for_one_stop() {
    // (arguments, expected request; None means it is refused)
    let rows: &[(&[&str], Option<Request>)] = &[
        (&[], Some(run(false, false, &[]))),
        (&["--check"], Some(run(true, false, &[]))),
        (&["--force"], Some(run(false, true, &[]))),
        (&["--check", "--force"], Some(run(true, true, &[]))),
        (&["-L", "probe"], Some(run(false, false, &["-L", "probe"]))),
        (&["-S", "/tmp/s", "--force"], Some(run(false, true, &["-S", "/tmp/s"]))),
        (&["--help"], Some(Request::Help)),
        (&["--force", "-h"], Some(Request::Help)),
        // Failing examples: an unknown argument, a server flag without its value, and what the other commands take.
        (&["--worker", "2"], None),
        (&["-L"], None),
        (&["-S"], None),
        (&["now"], None),
        (&["--resume"], None),
    ];
    for (args, want) in rows {
        assert_eq!(read_request(&strings(args)).ok(), *want, "{args:?}");
    }
}

#[test]
fn reasons_stop_the_command_unless_force_goes_past_them() {
    let reason = Reason {
        pane: "%1".to_string(),
        text: "busy".to_string(),
    };
    // (reasons, force, goes on)
    assert!(show_reasons(&[], false));
    assert!(show_reasons(&[], true));
    assert!(!show_reasons(std::slice::from_ref(&reason), false));
    assert!(show_reasons(std::slice::from_ref(&reason), true));
}
