//! T04: the names in `[node]` that are not a checker.

use super::support::*;
use crate::common::*;

// Failing example: an unknown name in [node] checks (a typo) becomes a separate row of T04.
#[test]
fn t04_reports_unknown_node_checks() {
    let rows = node_rows(Some("[\"exports\", \"exprots\"]"));
    assert_eq!(cells(&rows, "T04"), [FAIL, FAIL, FAIL]);
    assert_eq!(strings(&evidence(&rows, "T04")["unknownChecks"]), ["exprots"]);
}

// Failing example: a name in `[node.commands]` that is not a checker, and a value that is not a command, make a separate T04 row (and the registered
// names that can run still run). Passing example: a clone whose registered names are all checkers has no T04 row (above).
#[test]
fn t04_reports_unknown_registered_names() {
    let rows = node_rows_in(
        "[node.commands]\nexprots = \"exit 0\"\nmocks = \"\"\ndeps = \"exit 0\"\n",
        true,
        None,
    );
    assert_eq!(cells(&rows, "T04"), [FAIL, FAIL, FAIL]);
    assert_eq!(
        strings(&evidence(&rows, "T04")["unknownCommands"]),
        ["exprots", "mocks"]
    );
    assert!(evidence(&rows, "T04").get("unknownChecks").is_none());
    assert_eq!(state(&rows, "C19"), "implemented");
    assert_eq!(state(&rows, "C18"), "disabled");
}

// A name in the list that is not a checker makes the T04 row, which fails every cell by 2 conditions of the settings cell (which side is
// wrong, with the names as the reason) and the other cells follow them. Passing example: the side that has no wrong name stays `pass`.
#[test]
fn t04_lists_which_side_has_the_wrong_name() {
    let rows = node_rows_in(
        "[node]\nchecks = [\"exports\", \"exprots\"]\n[node.commands]\nmocks = \"\"\ndeps = \"exit 0\"\n",
        true,
        None,
    );
    let (result, reason) = condition(&rows, "T04", "checks.known").unwrap();
    assert_eq!((result.as_str(), reason.as_str()), (FAIL, "exprots"));
    let (result, reason) = condition(&rows, "T04", "commands.known").unwrap();
    assert_eq!((result.as_str(), reason.as_str()), (FAIL, "mocks"));
    assert_eq!(cells(&rows, "T04"), [FAIL, FAIL, FAIL]);
    assert_eq!(
        conditions_of(&rows, "T04")
            .into_iter()
            .map(|(cell, id, _)| (cell, id))
            .collect::<Vec<_>>(),
        [
            ("configured".to_string(), "checks.known".to_string()),
            ("configured".to_string(), "commands.known".to_string()),
            ("installed".to_string(), "installed.same_as_configured".to_string()),
            ("invocation".to_string(), "invocation.same_as_configured".to_string()),
        ]
    );
    assert_listed_conditions("T04", &rows, None);
    let rows = node_rows_in("[node]\nchecks = [\"exprots\"]\n", true, None);
    assert_eq!(condition(&rows, "T04", "commands.known").unwrap().0, PASS);
    assert_eq!(condition(&rows, "T04", "checks.known").unwrap().0, FAIL);
}
