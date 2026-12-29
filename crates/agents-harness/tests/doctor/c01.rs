//! C01: the conditions that the cells check, and the pairs of the item.

use super::support::*;
use crate::common::*;

#[test]
fn c01_agents_md_must_be_read() {
    let scratch = Scratch::new("doctor-c01-pass");
    let rows = doctor(&git_tree(
        &scratch,
        &[("AGENTS.md", "# 目次\n"), ("CLAUDE.md", "@AGENTS.md\n")],
    ));
    assert_eq!(cells(&rows, "C01"), [PASS, PASS, UNCHECKED]);
    // Failing example: CLAUDE.md does not import AGENTS.md.
    let other = Scratch::new("doctor-c01-fail");
    let rows = doctor(&git_tree(
        &other,
        &[("AGENTS.md", "# 目次\n"), ("CLAUDE.md", "独自の指示\n")],
    ));
    assert_eq!(cell(&rows, "C01", "installed"), FAIL);
}

const WIRED: &str = "{\"hooks\":{\"InstructionsLoaded\":[{\"hooks\":[{\"type\":\"command\",\"command\":\"\\\"$CLAUDE_PROJECT_DIR/.agents/harness/bin/bootstrap\\\" hook instructions-loaded\"}]}]}}\n";

/// A clone with AGENTS.md, a CLAUDE.md that imports it, the settings of Claude Code (`settings`), and the record of one
/// session (`record`, if any) as the hook leaves it. The times are far in the future (fresh) or 1 (before any change).
fn c01_rows(label: &str, settings: &str, record: Option<&str>) -> Rows {
    let scratch = Scratch::new(label);
    let root = git_tree(
        &scratch,
        &[
            ("AGENTS.md", "# 目次\n"),
            ("CLAUDE.md", "@AGENTS.md\n"),
            (".claude/settings.json", settings),
        ],
    );
    if let Some(record) = record {
        write(&root, "log/agent/s1.instructions", record);
    }
    doctor(&root)
}

// The invocation cell of C01 is what the host's own hook recorded (the InstructionsLoaded record). A pair on the same
// clone: the latest session that loaded CLAUDE.md also loaded AGENTS.md → pass; it loaded CLAUDE.md only → fail (the import
// does not take effect; a defect). Not checked, with the reason and nothing for the user to do: no record yet, a record from
// before the files last changed, the hook not wired, and no CLAUDE.md (Claude Code reads AGENTS.md directly and the event
// does not fire). The record is never taken from the clone's own history in CI, which has none.
#[test]
fn c01_invocation_is_the_record_of_the_host() {
    let loaded = "4102444800\tCLAUDE.md\tsession_start\t\n4102444801\tAGENTS.md\tinclude\tCLAUDE.md\n";
    let rows = c01_rows("doctor-c01-loaded", WIRED, Some(loaded));
    assert_eq!(cells(&rows, "C01"), [PASS, PASS, PASS], "{}", evidence(&rows, "C01"));
    assert_eq!(state(&rows, "C01"), "implemented");
    assert_eq!(cell(&rows, "C01", "remediation"), "");
    let claude_only = "4102444800\tCLAUDE.md\tsession_start\t\n";
    let rows = c01_rows("doctor-c01-not-loaded", WIRED, Some(claude_only));
    assert_eq!(cells(&rows, "C01"), [PASS, PASS, FAIL], "{}", evidence(&rows, "C01"));
    assert_eq!(state(&rows, "C01"), "defect");
    assert!(cell(&rows, "C01", "remediation").contains("@AGENTS.md"));
    let not_checked = |rows: &Rows, reason: &str| {
        assert_eq!(cells(rows, "C01"), [PASS, PASS, UNCHECKED], "{}", evidence(rows, "C01"));
        let why = evidence(rows, "C01")["notCheckedHere"]["invocation"]
            .as_str()
            .unwrap_or("")
            .to_string();
        assert!(why.contains(reason), "{why}");
        assert_eq!(state(rows, "C01"), "implemented");
        assert_eq!(cell(rows, "C01", "remediation"), "");
    };
    not_checked(
        &c01_rows("doctor-c01-no-record", WIRED, None),
        "読み込みの記録がまだ無い",
    );
    let old = "1\tCLAUDE.md\tsession_start\t\n2\tAGENTS.md\tinclude\tCLAUDE.md\n";
    not_checked(&c01_rows("doctor-c01-stale", WIRED, Some(old)), "最後に変更する前");
    not_checked(
        &c01_rows("doctor-c01-unwired", "{}\n", Some(loaded)),
        "設定されていない",
    );
    let scratch = Scratch::new("doctor-c01-direct");
    let rows = doctor(&git_tree(&scratch, &[("AGENTS.md", "# 目次\n")]));
    not_checked(&rows, "直接読む");
    // The import in a code span is not an import: installed fails and the record is not read (a chain). It is the failing
    // example of the installed cell; the line at the start is the passing one.
    let scratch = Scratch::new("doctor-c01-span");
    let rows = doctor(&git_tree(
        &scratch,
        &[("AGENTS.md", "# 目次\n"), ("CLAUDE.md", "use `@AGENTS.md` here\n")],
    ));
    assert_eq!(
        cells(&rows, "C01"),
        [PASS, FAIL, UNCHECKED],
        "{}",
        evidence(&rows, "C01")
    );
    assert_eq!(state(&rows, "C01"), "defect");
}

// A record in which two hooks that started at the same moment wrote into one line (versions up to 2.14.1) is not read as the
// absence of a line. The same two records on separate lines pass (the pair). Form X (the CLAUDE.md line, the AGENTS.md line,
// an empty line) and form Y (the AGENTS.md line whose last field runs into the CLAUDE.md line, an empty line) are not
// checked, with the reason and nothing for the user to do, and are never a fail: the line cannot be split back into the
// two records for certain. A readable record that really lacks the AGENTS.md line fails still, and one with an unreadable
// line besides it is not checked.
#[test]
fn c01_a_line_that_two_records_were_mixed_into_is_not_a_failure() {
    let apart = "4102444800\tCLAUDE.md\tsession_start\t\n4102444800\tAGENTS.md\tinclude\tCLAUDE.md\n";
    let rows = c01_rows("doctor-c01-mix-apart", WIRED, Some(apart));
    assert_eq!(cells(&rows, "C01"), [PASS, PASS, PASS], "{}", evidence(&rows, "C01"));
    assert_eq!(state(&rows, "C01"), "implemented");
    let form_x = "4102444800\tCLAUDE.md\tsession_start\t4102444800\tAGENTS.md\tinclude\tCLAUDE.md\n\n";
    let form_y = "4102444800\tAGENTS.md\tinclude\tCLAUDE.md4102444800\tCLAUDE.md\tsession_start\t\n\n";
    for (label, record) in [("x", form_x), ("y", form_y)] {
        let rows = c01_rows(&format!("doctor-c01-mix-{label}"), WIRED, Some(record));
        assert_eq!(
            cells(&rows, "C01"),
            [PASS, PASS, UNCHECKED],
            "{label}: {}",
            evidence(&rows, "C01")
        );
        let why = evidence(&rows, "C01")["notCheckedHere"]["invocation"]
            .as_str()
            .unwrap_or("")
            .to_string();
        assert!(why.contains("読めない行"), "{label}: {why}");
        assert_eq!(state(&rows, "C01"), "implemented", "{label}");
        assert_eq!(cell(&rows, "C01", "remediation"), "", "{label}");
    }
    let claude_only_and_garbage = "4102444800\tCLAUDE.md\tsession_start\t\nnot a record\n";
    let rows = c01_rows("doctor-c01-mix-garbage", WIRED, Some(claude_only_and_garbage));
    assert_eq!(
        cells(&rows, "C01"),
        [PASS, PASS, UNCHECKED],
        "{}",
        evidence(&rows, "C01")
    );
    let claude_only = "4102444800\tCLAUDE.md\tsession_start\t\n";
    let rows = c01_rows("doctor-c01-mix-real-fail", WIRED, Some(claude_only));
    assert_eq!(cells(&rows, "C01"), [PASS, PASS, FAIL], "{}", evidence(&rows, "C01"));
}

#[test]
fn a_missing_seed_file_keeps_the_conditions_of_c01_that_were_checked() {
    // A clone without AGENTS.md (the template places it): the 3 cells are missing, by the conditions that the file settles. A
    // CLAUDE.md that does not import it is `missing` too and not `fail`, so the item is not a defect before the file is placed.
    // Passing example: a CLAUDE.md that imports it keeps its own condition "pass". Failing example (the pair): with AGENTS.md
    // placed, the same CLAUDE.md fails.
    let result = |rows: &Rows, id: &str| condition(rows, "C01", id).map_or_else(|| panic!("{id}"), |(r, _)| r);
    let scratch = Scratch::new("doctor-c01-seed-importing");
    let rows = doctor(&git_tree(&scratch, &[("CLAUDE.md", "@AGENTS.md\n")]));
    assert_eq!(
        cells(&rows, "C01"),
        [MISSING, MISSING, MISSING],
        "{}",
        evidence(&rows, "C01")
    );
    assert_eq!(state(&rows, "C01"), "missing");
    assert_eq!(result(&rows, "claude.imports_agents"), PASS);
    assert_eq!(result(&rows, "agents.exists"), MISSING);
    assert_eq!(result(&rows, "agents.tracked"), MISSING);
    assert_eq!(result(&rows, "record.loaded"), MISSING);
    let reason = condition(&rows, "C01", "agents.exists").unwrap().1;
    assert!(reason.contains("AGENTS.md"), "{reason}");

    let other = Scratch::new("doctor-c01-seed-plain");
    let rows = doctor(&git_tree(&other, &[("CLAUDE.md", "独自の指示\n")]));
    assert_eq!(cells(&rows, "C01"), [MISSING, MISSING, MISSING]);
    assert_eq!(result(&rows, "claude.imports_agents"), MISSING);

    let placed = Scratch::new("doctor-c01-seed-placed");
    let rows = doctor(&git_tree(
        &placed,
        &[("AGENTS.md", "# 目次\n"), ("CLAUDE.md", "独自の指示\n")],
    ));
    assert_eq!(result(&rows, "claude.imports_agents"), FAIL);
    assert_eq!(cell(&rows, "C01", "installed"), FAIL);
}
