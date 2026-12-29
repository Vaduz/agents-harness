//! C31 The tools that the settings declare in mise.

use std::fs;

use super::support::*;
use crate::common;
use crate::common::*;

#[test]
fn c31_declaration_must_be_readable() {
    let declared = (common::HARNESS_MARKER, HARNESS_CARGO);
    // Failing example: no declaration file, or [tools] is not a table.
    let scratch = Scratch::new("doctor-c31-gone");
    assert_eq!(cell(&doctor(&harness_tree(&scratch, &[])), "C31", "configured"), FAIL);
    let broken = Scratch::new("doctor-c31-broken");
    let rows = doctor(&git_tree(
        &broken,
        &[declared, (".config/mise/conf.d/harness-tools.toml", "tools = 1\n")],
    ));
    assert_eq!(cell(&rows, "C31", "configured"), FAIL);
    // Passing example: a readable declaration. This PATH has no mise, so in the harness repository the installed and
    // invocation cells are not checked (null; mise is something the harness repository uses when it is there).
    let fine = Scratch::new("doctor-c31-fine");
    let rows = doctor(&git_tree(
        &fine,
        &[
            declared,
            (".config/mise/conf.d/harness-tools.toml", "[tools]\nruff = \"0.16\"\n"),
        ],
    ));
    assert_eq!(cells(&rows, "C31"), [PASS, UNCHECKED, UNCHECKED]);
}

// C31 when mise cannot list the installed tools: the installed cell is not checked (the reason under notCheckedHere and a
// note with how to run it again), so the item is implemented, not partial, and the failed observation does not make the exit
// code depend on the state of mise. Passing example (the pair): a declared tool that is not installed is `missing` and the
// item is partial (the test above).
#[test]
fn c31_unreadable_list_of_installed_tools_is_not_checked_and_not_partial() {
    let Some(mise) = ClosedMise::new("doctor-c31-unreadable") else {
        eprintln!("no mise, so the C31 set is not run");
        return;
    };
    let clean = CleanTree::new(&mise, CLEAN_CONFIG);
    let (rows, _) = clean.rows_with_an_unreadable_list();
    assert_eq!(
        cells(&rows, "C31"),
        [PASS, UNCHECKED, PASS],
        "{}",
        evidence(&rows, "C31")
    );
    assert_eq!(state(&rows, "C31"), "implemented");
    assert!(evidence(&rows, "C31")["notCheckedHere"]["installed"].is_string());
    assert!(cell(&rows, "C31", "remediation").contains("もう一度実行する"));
    let (rows, _) = clean.rows_without_the_tools();
    assert_eq!(cells(&rows, "C31"), [PASS, MISSING, PASS]);
    assert_eq!(state(&rows, "C31"), "partial");
}

/// The rows of a C31 clone. `harness_form` builds the harness form (otherwise the derived form), `declaration` is the body of the
/// declaration file (none: no file), `pinned` places the pin of the harness itself in conf.d (derived form), and `mise` is the
/// fake mise on PATH: the output of `mise ls --current` (None: it fails) and the files that `mise config ls` lists (none of this
/// when there is no mise).
fn c31_rows(
    label: &str,
    harness_form: bool,
    declaration: Option<&str>,
    pinned: bool,
    mise: Option<(Option<&str>, &[&str])>,
) -> Rows {
    let scratch = Scratch::new(label);
    let pin = format!("[tools]\n\"{TOOL}\" = \"{VERSION}\"\n");
    let mut files = vec![("README.md", "# probe\n")];
    if let Some(body) = declaration {
        files.push((".config/mise/conf.d/harness-tools.toml", body));
    }
    if pinned {
        files.push((CONF_D, pin.as_str()));
    }
    let root = if harness_form {
        harness_tree(&scratch, &files)
    } else {
        git_tree(&scratch, &files)
    };
    let bin = scratch.path.join("fakebin");
    fs::create_dir_all(&bin).expect("directory for the fake mise");
    if let Some((listing, listed)) = mise {
        let ls = listing.map_or("exit 1".to_string(), |json| format!("echo '{json}'"));
        let configs: Vec<String> = listed
            .iter()
            .map(|rel| format!("{{\"path\":\"{}\"}}", root.join(rel).display()))
            .collect();
        let body = format!(
            "case \"$1 $2\" in\n\"ls --current\") {ls};;\n\"config ls\") echo '[{}]';;\n*) exit 1;;\nesac",
            configs.join(",")
        );
        common::fake_bin(&bin, "mise", &body);
    }
    let path = format!("{}:{}", bin.display(), common::bare_path(&root));
    let rows = rows_of(&run_isolated(&root, &["doctor", "--json"], &[("PATH", path)]));
    assert_t03_passes(&rows);
    rows
}

const C31_TOOLS: &str = "[tools]\nruff = \"0.16\"\nshellcheck = \"0.11\"\n";

const C31_BOTH: &str = "{\"ruff\":[{\"installed\":true}],\"shellcheck\":[{\"installed\":true}]}";

#[test]
fn c31_has_a_condition_for_each_declared_tool() {
    // Passing example: a clone with two declared tools, both installed and read by mise, has the 3 conditions of the settings
    // cell, and in the installed cell one condition for each tool (so 2 of them: the set is known only at run time), all "pass".
    // Failing example (the pair): the same clone with `shellcheck` not installed has only that tool's condition "missing", with
    // the command in its reason, the other conditions still "pass", and the cells `pass`, `missing`, `pass` (partial).
    let rows = c31_rows(
        "doctor-c31-all",
        true,
        Some(C31_TOOLS),
        false,
        Some((Some(C31_BOTH), &[C31_DECLARATION])),
    );
    assert_eq!(cells(&rows, "C31"), [PASS, PASS, PASS], "{}", evidence(&rows, "C31"));
    assert!(conditions_of(&rows, "C31").iter().all(|(_, _, result)| result == PASS));
    assert_eq!(
        cell_ids(&rows, "C31", "configured"),
        ["declaration.exists", "declaration.readable", "tools.declared"]
    );
    assert_eq!(
        cell_ids(&rows, "C31", "installed"),
        [
            "installed.declaration_ready",
            "installed.mise_found",
            "ruff.installed",
            "shellcheck.installed"
        ]
    );
    assert_eq!(
        cell_ids(&rows, "C31", "invocation"),
        [
            "invocation.declaration_ready",
            "invocation.mise_found",
            "mise.reads_declaration"
        ]
    );

    let one = "{\"ruff\":[{\"installed\":true}],\"shellcheck\":[{\"installed\":false}]}";
    let rows = c31_rows(
        "doctor-c31-one-missing",
        true,
        Some(C31_TOOLS),
        false,
        Some((Some(one), &[C31_DECLARATION])),
    );
    assert_eq!(cells(&rows, "C31"), [PASS, MISSING, PASS]);
    assert_eq!(state(&rows, "C31"), "partial");
    assert_eq!(
        ids_with(&rows, "C31", MISSING),
        [("installed".to_string(), "shellcheck.installed".to_string())]
    );
    let (_, reason) = condition(&rows, "C31", "shellcheck.installed").expect("shellcheck");
    assert!(reason.contains("mise install shellcheck"), "{reason}");
    assert_eq!(condition(&rows, "C31", "ruff.installed").expect("ruff").0, PASS);
}

#[test]
fn c31_a_tool_is_installed_only_when_every_entry_of_it_is_installed() {
    // mise lists a tool as a list of entries (one for each requested version). The tool is installed only when it has an entry
    // and every entry is installed. Passing example: both entries of `ruff` are installed (the cells are `pass`). Failing
    // examples (the pair): the second entry is not installed (it used to count as installed, because only the first entry
    // was read), and `ruff` has no entry; each makes only that tool's condition "missing" (partial).
    let both = "{\"ruff\":[{\"installed\":true},{\"installed\":true}],\"shellcheck\":[{\"installed\":true}]}";
    let rows = c31_rows(
        "doctor-c31-entries-all",
        true,
        Some(C31_TOOLS),
        false,
        Some((Some(both), &[C31_DECLARATION])),
    );
    assert_eq!(cells(&rows, "C31"), [PASS, PASS, PASS], "{}", evidence(&rows, "C31"));
    for (label, ruff) in [
        ("second-not-installed", "[{\"installed\":true},{\"installed\":false}]"),
        ("no-entry", "[]"),
    ] {
        let listing = format!("{{\"ruff\":{ruff},\"shellcheck\":[{{\"installed\":true}}]}}");
        let rows = c31_rows(
            &format!("doctor-c31-entries-{label}"),
            true,
            Some(C31_TOOLS),
            false,
            Some((Some(&listing), &[C31_DECLARATION])),
        );
        assert_eq!(cells(&rows, "C31"), [PASS, MISSING, PASS], "{label}");
        assert_eq!(state(&rows, "C31"), "partial", "{label}");
        assert_eq!(
            ids_with(&rows, "C31", MISSING),
            [("installed".to_string(), "ruff.installed".to_string())],
            "{label}"
        );
        assert_eq!(
            condition(&rows, "C31", "shellcheck.installed").expect("shellcheck").0,
            PASS
        );
    }
}

#[test]
fn c31_keeps_the_cells_when_the_declaration_is_missing_or_unreadable() {
    // The cells that were all `fail` stay `fail`: a declaration that is not there, and one that is not a table, make the
    // installed and invocation cells `fail` through the condition of their own (the premise that the declaration is ready),
    // not "not checked". The conditions that need the file are "not checked" with the reason, and no tool has a condition (the
    // set is not known). Passing example: the declaration with no tool is `missing` in all 3 cells, through the same
    // conditions.
    let rows = c31_rows("doctor-c31-no-file", true, None, false, None);
    assert_eq!(cells(&rows, "C31"), [FAIL, FAIL, FAIL]);
    assert_eq!(
        ids_with(&rows, "C31", FAIL),
        [
            ("configured", "declaration.exists"),
            ("installed", "installed.declaration_ready"),
            ("invocation", "invocation.declaration_ready")
        ]
        .map(|(a, b)| (a.to_string(), b.to_string()))
    );
    assert_eq!(
        condition(&rows, "C31", "declaration.readable").expect("readable").0,
        UNCHECKED
    );
    assert!(
        all_ids(&rows, "C31")
            .iter()
            .all(|id| !id.ends_with(".installed") || id == "installed.mise_found")
    );

    let rows = c31_rows("doctor-c31-not-table", false, Some("tools = 1\n"), false, None);
    assert_eq!(cells(&rows, "C31"), [FAIL, FAIL, FAIL]);
    assert_eq!(condition(&rows, "C31", "declaration.exists").expect("exists").0, PASS);
    let (result, reason) = condition(&rows, "C31", "declaration.readable").expect("readable");
    assert_eq!(result, FAIL);
    assert!(!reason.is_empty());
    assert_eq!(
        condition(&rows, "C31", "tools.declared").expect("declared").0,
        UNCHECKED
    );

    let rows = c31_rows("doctor-c31-empty", true, Some("[tools]\n"), false, None);
    assert_eq!(cells(&rows, "C31"), [MISSING, MISSING, MISSING]);
    assert_eq!(ids_with(&rows, "C31", MISSING).len(), 3);
}

#[test]
fn c31_mise_that_is_missing_or_cannot_answer_keeps_its_cells() {
    // No mise: the harness form does not check the installed and invocation cells (mise is used when it is there; the condition
    // is "not checked" with that reason), and the derived form fails them (mise is required). Passing example: mise is there.
    // `mise ls --current` that fails: the installed cell is not checked through the condition of each tool, and the other
    // cells pass. `mise config ls` that fails: the invocation cell is not checked.
    let rows = c31_rows("doctor-c31-no-mise-harness", true, Some(C31_TOOLS), false, None);
    assert_eq!(cells(&rows, "C31"), [PASS, UNCHECKED, UNCHECKED]);
    assert_eq!(
        ids_with(&rows, "C31", UNCHECKED),
        [
            ("installed", "installed.mise_found"),
            ("invocation", "invocation.mise_found")
        ]
        .map(|(a, b)| (a.to_string(), b.to_string()))
    );
    let rows = c31_rows("doctor-c31-no-mise-derived", false, Some(C31_TOOLS), false, None);
    assert_eq!(cells(&rows, "C31"), [PASS, FAIL, FAIL]);
    assert_eq!(
        ids_with(&rows, "C31", FAIL),
        [
            ("installed", "installed.mise_found"),
            ("invocation", "invocation.mise_found")
        ]
        .map(|(a, b)| (a.to_string(), b.to_string()))
    );

    let rows = c31_rows(
        "doctor-c31-ls-fails",
        true,
        Some(C31_TOOLS),
        false,
        Some((None, &[C31_DECLARATION])),
    );
    assert_eq!(cells(&rows, "C31"), [PASS, UNCHECKED, PASS]);
    assert_eq!(
        ids_with(&rows, "C31", UNCHECKED),
        [("installed", "ruff.installed"), ("installed", "shellcheck.installed")]
            .map(|(a, b)| (a.to_string(), b.to_string()))
    );
    let (_, reason) = condition(&rows, "C31", "ruff.installed").expect("ruff");
    assert!(reason.contains("mise ls --current"), "{reason}");
    assert_eq!(state(&rows, "C31"), "implemented");

    let rows = c31_rows(
        "doctor-c31-config-ls",
        true,
        Some(C31_TOOLS),
        false,
        Some((Some(C31_BOTH), &[])),
    );
    assert_eq!(cells(&rows, "C31"), [PASS, PASS, FAIL]);
    assert_eq!(
        condition(&rows, "C31", "mise.reads_declaration").expect("reads").0,
        FAIL
    );
}

#[test]
fn c31_reads_the_pin_of_the_harness_in_the_package_form() {
    // In the package form (a pin in conf.d) the harness itself is a declared tool with its own condition, and mise has to read
    // conf.d as well: the condition `mise.reads_conf_d` is there and "pass" when mise lists it, and "fail" (the invocation cell
    // `fail`) when mise lists only the declaration file. In the harness form there is no such condition (the pair).
    let both = format!(
        "{{\"ruff\":[{{\"installed\":true}}],\"shellcheck\":[{{\"installed\":true}}],\"{TOOL}\":[{{\"installed\":true}}]}}"
    );
    let rows = c31_rows(
        "doctor-c31-pinned",
        false,
        Some(C31_TOOLS),
        true,
        Some((Some(&both), &[C31_DECLARATION, CONF_D])),
    );
    assert_eq!(cells(&rows, "C31"), [PASS, PASS, PASS], "{}", evidence(&rows, "C31"));
    let harness = c31_rows(
        "doctor-c31-listed-harness",
        true,
        Some(C31_TOOLS),
        false,
        Some((Some(C31_BOTH), &[C31_DECLARATION])),
    );
    assert_listed_conditions("C31", &rows, Some(&harness));
    assert_eq!(condition(&rows, "C31", "mise.reads_conf_d").expect("conf.d").0, PASS);
    assert_eq!(
        condition(&rows, "C31", &format!("{TOOL}.installed")).expect("pin").0,
        PASS
    );
    let rows = c31_rows(
        "doctor-c31-pinned-unread",
        false,
        Some(C31_TOOLS),
        true,
        Some((Some(&both), &[C31_DECLARATION])),
    );
    assert_eq!(cells(&rows, "C31"), [PASS, PASS, FAIL]);
    assert_eq!(condition(&rows, "C31", "mise.reads_conf_d").expect("conf.d").0, FAIL);
    let rows = c31_rows(
        "doctor-c31-harness-form",
        true,
        Some(C31_TOOLS),
        false,
        Some((Some(C31_BOTH), &[C31_DECLARATION])),
    );
    assert!(condition(&rows, "C31", "mise.reads_conf_d").is_none());
}

// C31 when `mise config ls` cannot be read: the invocation cell is not checked, and the next step says what to do. Passing
// example (the pair): the tables above, where the list is readable and the next step does not mention it.
#[test]
fn c31_unreadable_list_of_config_files_says_what_to_do() {
    let scratch = Scratch::new("doctor-c31-config-ls");
    let root = harness_tree(&scratch, &[("README.md", "# probe\n"), (C31_DECLARATION, C31_TOOLS)]);
    let bin = scratch.path.join("fakebin");
    fs::create_dir_all(&bin).expect("directory for the fake mise");
    let body = format!("case \"$1 $2\" in\n\"ls --current\") echo '{C31_BOTH}';;\n*) exit 1;;\nesac");
    common::fake_bin(&bin, "mise", &body);
    let path = format!("{}:{}", bin.display(), common::bare_path(&root));
    let rows = rows_of(&run_isolated(&root, &["doctor", "--json"], &[("PATH", path)]));
    assert_eq!(cell(&rows, "C31", "invocation"), UNCHECKED);
    let remediation = cell(&rows, "C31", "remediation");
    assert!(remediation.contains("mise config ls が読めない"), "{remediation}");
    assert!(remediation.contains("もう一度実行する"), "{remediation}");
}
