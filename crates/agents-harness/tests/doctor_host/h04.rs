//! H04: the guard file that the wiring starts.

use std::fs;

use crate::{SETTINGS, Setup, assert_t03_agrees, condition, expect_cells, not_checked, rows_of, state};

// H04 with the wiring but not the guard file it starts: the installed cell is `missing` (the file condition says which file is
// missing) and the launch is not made, with the cascade of the cell. The host that cannot be used keeps the cell not checked
// whatever the file is: no `guard.file` condition (a `missing` one would beat the not-checked one).
#[test]
fn h04_without_the_guard_file_is_missing_and_a_host_that_cannot_be_used_keeps_it_not_checked() {
    let setup = Setup::new("host-cond-no-guard", Some(SETTINGS), true, &["claude", "codex"]);
    fs::remove_file(setup.root.join(".agents/harness/bin/bootstrap")).unwrap();
    let rows = rows_of(&setup.doctor(&["--with-ai=H04"], &[]));
    expect_cells(&rows, "H04", ["pass", "missing", "null"]);
    assert_eq!(state(&rows, "H04"), "partial");
    assert_eq!(condition(&rows, "H04", "guard.file").unwrap().0, "missing");
    assert!(!condition(&rows, "H04", "guard.file").unwrap().1.is_empty());
    let cascade = condition(&rows, "H04", "launch.ended").unwrap();
    assert_eq!(cascade.0, "null");
    assert!(cascade.1.contains("guard"), "{}", cascade.1);
    assert_eq!(cascade.1, not_checked(&rows, "H04", "invocation"));
    assert!(setup.launches().is_empty());
    assert_t03_agrees(&rows);

    let out = Setup::new("host-cond-no-guard-out", Some(SETTINGS), true, &["claude", "codex"]);
    fs::remove_file(out.root.join(".agents/harness/bin/bootstrap")).unwrap();
    let rows = rows_of(&out.doctor(&["--with-ai=H04"], &[("FAKE_LOGGED_OUT", "1")]));
    expect_cells(&rows, "H04", ["pass", "null", "null"]);
    assert!(condition(&rows, "H04", "guard.file").is_none());
    assert_eq!(condition(&rows, "H04", "host.ready").unwrap().0, "null");
    assert_t03_agrees(&rows);
}
