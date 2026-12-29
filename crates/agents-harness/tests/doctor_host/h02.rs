//! H02: the variable the host puts in its environment, and the request for a suggestion.

use crate::{SETTINGS, Setup, expect_cells, rows_of, state};

// H02 is decided by the variable the host puts in its environment, and by whether the host asked for a suggestion. Failing
// examples (each pairs with the host that keeps the settings, above): a host that leaves the `env` out of the environment
// (`printenv` finds nothing), and a host that asks for a suggestion with the setting on, whether it shows in the debug log or as an
// event in the output.
#[test]
fn h02_is_decided_by_the_environment_and_by_the_request_for_a_suggestion() {
    let setup = Setup::new("host-no-env", Some(SETTINGS), true, &["claude", "codex"]);
    let done = setup.doctor(&["--with-ai=H02"], &[("FAKE_NO_ENV", "1")]);
    let rows = rows_of(&done);
    expect_cells(&rows, "H02", ["pass", "pass", "fail"]);
    assert_eq!(state(&rows, "H02"), "defect");
    assert!(
        rows["H02"]["remediation"]
            .as_str()
            .unwrap_or_default()
            .contains("printenv"),
        "{}",
        rows["H02"]
    );
    let setup = Setup::new("host-asks", Some(SETTINGS), true, &["claude", "codex"]);
    let rows = rows_of(&setup.doctor(&["--with-ai=H02"], &[("FAKE_IGNORE", "1")]));
    expect_cells(&rows, "H02", ["pass", "pass", "fail"]);
    assert!(
        rows["H02"]["remediation"]
            .as_str()
            .unwrap_or_default()
            .contains("リクエスト"),
        "{}",
        rows["H02"]
    );
    let setup = Setup::new("host-event", Some(SETTINGS), true, &["claude", "codex"]);
    let rows = rows_of(&setup.doctor(&["--with-ai=H02"], &[("FAKE_IGNORE", "1"), ("FAKE_EVENT", "1")]));
    expect_cells(&rows, "H02", ["pass", "pass", "fail"]);
    let setup = Setup::new("host-event-kept", Some(SETTINGS), true, &["claude", "codex"]);
    let rows = rows_of(&setup.doctor(&["--with-ai=H02"], &[("FAKE_EVENT", "1")]));
    expect_cells(&rows, "H02", ["pass", "pass", "pass"]);
}
