//! T01 Where the working directories and the settings are.

use std::fs;

use super::support::*;
use crate::common::*;

#[test]
fn t01_remediation_names_the_condition_that_failed() {
    // Passing example: every condition holds, so the cells pass and there is no remediation. Failing examples: each condition
    // that is dropped alone fails the settings cell, and the remediation names the work for that condition and none of the
    // work for the conditions that held (before, every failure said "create log/ and tmp/ and gitignore their contents").
    let rows = t01_rows(&[], &[], false);
    assert_eq!(cells(&rows, "T01"), [PASS, PASS, PASS], "{}", evidence(&rows, "T01"));
    assert_eq!(field(&rows["T01"], "remediation"), "");

    let rows = t01_rows(&[], &[], true);
    assert_eq!(cell(&rows, "T01", "configured"), FAIL, "{}", evidence(&rows, "T01"));
    assert_eq!(cell(&rows, "T01", "installed"), PASS);
    let fix = field(&rows["T01"], "remediation");
    assert!(fix.contains(CONFIG), "{fix}");
    assert!(
        !fix.contains("log/") && !fix.contains("tmp/") && !fix.contains("gitignore"),
        "{fix}"
    );

    let rows = t01_rows(&[], &[(".gitignore", "tmp/*\n!tmp/.gitkeep\n")], false);
    assert_eq!(cell(&rows, "T01", "configured"), FAIL, "{}", evidence(&rows, "T01"));
    let fix = field(&rows["T01"], "remediation");
    assert!(fix.contains("log/") && fix.contains("gitignore"), "{fix}");
    assert!(!fix.contains("tmp/") && !fix.contains(CONFIG), "{fix}");

    let rows = t01_rows(&[CONFIG], &[], false);
    assert_eq!(cells(&rows, "T01"), [FAIL, FAIL, FAIL], "{}", evidence(&rows, "T01"));
    let fix = field(&rows["T01"], "remediation");
    assert!(fix.contains(".config/ を作り") && fix.contains(CONFIG), "{fix}");
    assert!(!fix.contains("log/") && !fix.contains("gitignore"), "{fix}");
}

#[test]
fn t01_lists_one_condition_per_check_with_its_result() {
    // Passing example: a clone where everything holds lists the 6 conditions of the settings cell, the 3 of the installed
    // cell, and the one of the invocation cell, each "pass". Failing example: a clone whose settings file is not tracked has
    // that one condition "fail" (and the invocation cell, which has the same condition, "fail"), and the others still "pass".
    // The ids do not repeat, and the value of each cell follows its conditions.
    let rows = t01_rows(&[], &[], false);
    let ids: Vec<(String, String)> = conditions_of(&rows, "T01")
        .into_iter()
        .map(|(cell, id, result)| {
            assert_eq!(result, PASS, "{cell} {id}");
            (cell, id)
        })
        .collect();
    let want = [
        ("configured", "log.exists"),
        ("configured", "log.ignored"),
        ("configured", "tmp.exists"),
        ("configured", "tmp.ignored"),
        ("configured", ".config.exists"),
        ("configured", "config.tracked"),
        ("installed", "log.is_dir"),
        ("installed", "tmp.is_dir"),
        ("installed", ".config.is_dir"),
        ("invocation", "invocation.same_as_configured"),
    ];
    let mut got: Vec<(&str, &str)> = ids.iter().map(|(c, i)| (c.as_str(), i.as_str())).collect();
    got.sort_by_key(|(cell, _)| CELLS.iter().position(|c| c == cell));
    assert_eq!(got, want);

    let rows = t01_rows(&[], &[], true);
    let not_passed: Vec<(String, String)> = conditions_of(&rows, "T01")
        .into_iter()
        .filter(|(_, _, result)| result != PASS)
        .map(|(cell, id, result)| {
            assert_eq!(result, FAIL);
            (cell, id)
        })
        .collect();
    assert_eq!(
        not_passed,
        [
            ("configured".to_string(), "config.tracked".to_string()),
            ("invocation".to_string(), "invocation.same_as_configured".to_string())
        ]
    );
    assert_eq!(cells(&rows, "T01"), [FAIL, PASS, FAIL]);
}

#[test]
fn t01_keeps_the_conditions_that_were_checked_when_the_seed_is_missing() {
    // A derived clone that lacks the files the template places (here: the settings file, `.gitignore` and the `.gitkeep`
    // files) keeps every condition that was checked with its own result: the directories that exist are "pass", and the ones
    // that the missing files settle are "missing" with the file that is missing as the reason. The 3 cells are missing because
    // of one more condition for each cell (`absent_seed.<cell>`), so that `installed` is missing too when its own conditions
    // all pass. Failing example (before): the 3 cells showed only the one line "the files of the template are in this clone".
    let scratch = Scratch::new("doctor-t01-seed");
    let root = git_tree(&scratch, &[("README.md", "# probe\n")]);
    fs::create_dir_all(root.join("log")).expect("log");
    fs::create_dir_all(root.join("tmp")).expect("tmp");
    fs::create_dir_all(root.join(".config")).expect(".config");
    let rows = doctor(&root);
    assert_eq!(
        cells(&rows, "T01"),
        [MISSING, MISSING, MISSING],
        "{}",
        evidence(&rows, "T01")
    );
    let result = |id: &str| condition(&rows, "T01", id).unwrap_or_else(|| panic!("{id} is missing"));
    for id in [
        "log.exists",
        "tmp.exists",
        ".config.exists",
        "log.is_dir",
        "tmp.is_dir",
        ".config.is_dir",
    ] {
        assert_eq!(result(id).0, PASS, "{id}");
    }
    for (id, file) in [
        ("log.ignored", ".gitignore"),
        ("tmp.ignored", ".gitignore"),
        ("config.tracked", CONFIG),
    ] {
        let (outcome, reason) = result(id);
        assert_eq!(outcome, MISSING, "{id}");
        assert!(reason.contains(file), "{id}: {reason}");
    }
    for cell in CELLS {
        assert_eq!(result(&format!("absent_seed.{cell}")).0, MISSING, "{cell}");
    }
    assert_eq!(result("invocation.same_as_configured").0, MISSING);

    // Only `tmp/` and its `.gitkeep` are missing from the clone: that one directory is "missing" in its two conditions with
    // `tmp/.gitkeep` as the reason, `log/` is "pass", and the 3 cells are missing (the `installed` cell has a condition of its
    // own that is "missing", and `absent_seed.installed` besides).
    let rows = t01_rows(&["tmp/.gitkeep"], &[], false);
    assert_eq!(
        cells(&rows, "T01"),
        [MISSING, MISSING, MISSING],
        "{}",
        evidence(&rows, "T01")
    );
    let result = |id: &str| condition(&rows, "T01", id).unwrap_or_else(|| panic!("{id} is missing"));
    assert_eq!(result("log.exists").0, PASS);
    assert_eq!(result("log.is_dir").0, PASS);
    for id in ["tmp.exists", "tmp.is_dir"] {
        let (outcome, reason) = result(id);
        assert_eq!(outcome, MISSING, "{id}");
        assert!(reason.contains("tmp/.gitkeep"), "{id}: {reason}");
    }
    assert_eq!(result("absent_seed.installed").0, MISSING);

    // The pair: a clone that has everything (nothing is settled by the seed) has no `absent_seed` condition and no "missing".
    let rows = t01_rows(&[], &[], false);
    assert!(condition(&rows, "T01", "absent_seed.configured").is_none());
    assert!(conditions_of(&rows, "T01").iter().all(|(_, _, result)| result == PASS));
}
