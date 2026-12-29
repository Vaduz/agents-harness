//! C32 The linters: the table tools are declared, and each linter starts and reports.

use std::fs;

use super::support::*;
use crate::common;
use crate::common::*;

#[test]
fn c32_table_tools_must_be_declared() {
    let tools = package_file("src/agents_harness/harness-tools.toml");
    let declared = |body: &str| (".config/mise/conf.d/harness-tools.toml", body.to_string());
    // Only the declaration and skip decisions are looked at, so the clone is built in the form of a harness repository
    // that has no pinned version (the name in crates/agents-harness/Cargo.toml). In a package-form clone, being unable
    // to launch the location's binary also makes the configured cell fail (the pair below).
    let run = |label: &str, tools: &str, config: &str| {
        let scratch = Scratch::new(label);
        let (rel, body) = declared(tools);
        doctor(&git_tree(
            &scratch,
            &[
                ("a.py", "A = 1\n"),
                (rel, &body),
                (CONFIG, config),
                (common::HARNESS_MARKER, "[package]\nname = \"agents-harness\"\n"),
            ],
        ))
    };
    assert_eq!(cell(&run("doctor-c32-pass", &tools, ""), "C32", "configured"), PASS);
    // Failing example: drop shellcheck, which is in the table, from the declaration.
    let rows = run("doctor-c32-undeclared", &without_tool(&tools, "shellcheck"), "");
    assert_eq!(cell(&rows, "C32", "configured"), FAIL);
    assert_eq!(strings(&evidence(&rows, "C32")["undeclared"]), ["shellcheck"]);
    // Failing example: an unknown name in skip.
    let rows = run("doctor-c32-skip", &tools, "[linters]\nskip = [\"no-such-linter\"]\n");
    assert_eq!(cell(&rows, "C32", "configured"), FAIL);
    // If turned off in the settings, the item is disabled (no cell is checked).
    let rows = run("doctor-c32-off", &tools, "[linters]\nenabled = false\n");
    assert_eq!(cells(&rows, "C32"), [UNCHECKED, UNCHECKED, UNCHECKED]);
    assert_eq!(state(&rows, "C32"), "disabled");
}

// The linter that resolves must start, pass a file with no finding and report a file with a finding (doctor starts it on
// its own probe files in a temporary directory, never on the clone's files). Failing examples: a tool that fails on every
// file, and one that reports nothing; the passing example: a tool whose exit code follows the content. A pair on the same
// clone. The clone's own file with a finding (`import os`) is never what decides this.
#[test]
fn c32_linter_must_start_and_report() {
    let tools = package_file("src/agents_harness/harness-tools.toml");
    // Only shell builtins are used: the PATH of this test has no other tool.
    let content_aware =
        "for f; do :; done\nread -r line < \"$f\"\ncase \"$line\" in 'import os') exit 1;; esac\nexit 0";
    for (label, body, want) in [
        ("broken", "exit 2", FAIL),
        ("silent", "exit 0", FAIL),
        ("aware", content_aware, PASS),
    ] {
        let scratch = Scratch::new(&format!("doctor-c32-probe-{label}"));
        let root = git_tree(
            &scratch,
            &[
                ("a.py", "import os\n"),
                (".config/mise/conf.d/harness-tools.toml", &tools),
                // The declaration is a .toml file, so taplo would also be a target; this test is about ruff.
                (CONFIG, "[linters]\nskip = [\"taplo\"]\n"),
                (common::HARNESS_MARKER, "[package]\nname = \"agents-harness\"\n"),
            ],
        );
        let bin = scratch.path.join("fakebin");
        fs::create_dir_all(&bin).expect("directory for the fake ruff");
        common::fake_bin(&bin, "ruff", body);
        let path = format!("{}:{}", bin.display(), common::bare_path(&root));
        let rows = rows_of(&run_isolated(&root, &["doctor", "--json"], &[("PATH", path)]));
        assert_eq!(
            cell(&rows, "C32", "installed"),
            PASS,
            "{label}: {}",
            evidence(&rows, "C32")
        );
        assert_eq!(
            cell(&rows, "C32", "invocation"),
            want,
            "{label}: {}",
            evidence(&rows, "C32")
        );
        assert_eq!(
            evidence(&rows, "C32")["probe"]["ruff"]["works"],
            want == PASS,
            "{label}"
        );
        if want == FAIL {
            assert_eq!(state(&rows, "C32"), "defect");
            assert!(cell(&rows, "C32", "remediation").contains("ruff"), "{label}");
        } else {
            assert_eq!(state(&rows, "C32"), "implemented");
            assert_eq!(cell(&rows, "C32", "remediation"), "");
        }
    }
}

#[test]
fn c32_names_the_missing_pin_like_python() {
    // In a clone (package form) with neither a pin file nor conf.d, the location's binary that runs linters cannot be
    // launched, so the configured cell is fail, and the fix includes the note that conf.d is missing and the guidance
    // for init.
    let tools = package_file("src/agents_harness/harness-tools.toml");
    let missing = format!("{CONF_D} が無い。harness init で導入する");
    let scratch = Scratch::new("doctor-c32-no-pin");
    let rows = doctor(&git_tree(
        &scratch,
        &[("a.py", "A = 1\n"), (".config/mise/conf.d/harness-tools.toml", &tools)],
    ));
    assert_eq!(cell(&rows, "C32", "configured"), FAIL);
    let remediation = cell(&rows, "C32", "remediation");
    assert!(remediation.contains(&missing), "{remediation}");
    // Passing example: the harness repository (a form with no pinned version) passes without that note being added.
    let scratch = Scratch::new("doctor-c32-harness");
    let rows = doctor(&git_tree(
        &scratch,
        &[
            ("a.py", "A = 1\n"),
            (".config/mise/conf.d/harness-tools.toml", &tools),
            (common::HARNESS_MARKER, "[package]\nname = \"agents-harness\"\n"),
        ],
    ));
    assert_eq!(cell(&rows, "C32", "configured"), PASS);
    let remediation = cell(&rows, "C32", "remediation");
    assert!(!remediation.contains(&missing), "{remediation}");
}

/// A fake linter whose exit code follows the content: 1 when a line is the flaw of the probe files of ruff (`import os`) or of
/// shellcheck (`echo $1`), 0 otherwise. Only shell builtins are used: the PATH of these tests has no other tool.
const AWARE_LINTER: &str = "for f; do :; done\nbad=0\nwhile IFS= read -r line; do case \"$line\" in 'import os'|'echo $1') bad=1;; esac; done < \"$f\"\nexit $bad";

/// The rows of a harness-form C32 clone that tracks `a.py` and `a.sh` (so ruff and shellcheck are the active linters; the
/// settings skip taplo, which the `.toml` files would turn on), with a fake linter for each name in `fakes` (name, body).
fn c32_rows(label: &str, tools: &str, config: &str, fakes: &[(&str, &str)]) -> Rows {
    c32_rows_in(label, true, tools, config, fakes)
}

/// `c32_rows` in the harness form (`harness_form`) or the derived form.
fn c32_rows_in(label: &str, harness_form: bool, tools: &str, config: &str, fakes: &[(&str, &str)]) -> Rows {
    let scratch = Scratch::new(label);
    let build = if harness_form { harness_tree } else { git_tree };
    let root = build(
        &scratch,
        &[
            ("a.py", "import os\n"),
            ("a.sh", "#!/bin/sh\ntrue\n"),
            (C31_DECLARATION, tools),
            (CONFIG, config),
        ],
    );
    let bin = scratch.path.join("fakebin");
    fs::create_dir_all(&bin).expect("directory for the fake linter");
    for (name, body) in fakes {
        common::fake_bin(&bin, name, body);
    }
    let path = format!("{}:{}", bin.display(), common::bare_path(&root));
    let rows = rows_of(&run_isolated(&root, &["doctor", "--json"], &[("PATH", path)]));
    assert_t03_passes(&rows);
    rows
}

const C32_SKIP_TAPLO: &str = "[linters]\nskip = [\"taplo\"]\n";

#[test]
fn c32_has_a_condition_for_each_linter() {
    // Passing example: a clone with two active linters (ruff and shellcheck), both resolved and working, has the declared tools
    // as conditions of the settings cell (one for each tool of the table) and, in each of the other two cells, the condition
    // that there is a target and one for each active linter (the set is known only at run time), all "pass". The package-form
    // condition (the binary of the pinned version) is not there in the harness form. Failing examples (the pairs): `shellcheck` not
    // installed gives only its two conditions as "missing" (installed and invocation); a ruff that reports nothing gives its
    // invocation condition "fail" with the sentence, and the missing shellcheck stays "missing" beside it.
    let tools = package_file("src/agents_harness/harness-tools.toml");
    let both = [("ruff", AWARE_LINTER), ("shellcheck", AWARE_LINTER)];
    let rows = c32_rows("doctor-c32-conditions", &tools, C32_SKIP_TAPLO, &both);
    assert_eq!(cells(&rows, "C32"), [PASS, PASS, PASS], "{}", evidence(&rows, "C32"));
    assert!(conditions_of(&rows, "C32").iter().all(|(_, _, result)| result == PASS));
    let declared = cell_ids(&rows, "C32", "configured");
    assert!(declared.contains(&"ruff.declared".to_string()) && declared.contains(&"skip.known".to_string()));
    assert!(declared.iter().all(|id| id != "install.launchable"), "{declared:?}");
    let derived = c32_rows_in("doctor-c32-listed-derived", false, &tools, C32_SKIP_TAPLO, &both);
    assert_listed_conditions("C32", &derived, Some(&rows));
    assert_eq!(
        cell_ids(&rows, "C32", "installed"),
        ["installed.has_target", "ruff.tool", "shellcheck.tool"]
    );
    assert_eq!(
        cell_ids(&rows, "C32", "invocation"),
        ["invocation.has_target", "ruff.works", "shellcheck.works"]
    );

    let rows = c32_rows(
        "doctor-c32-one-missing",
        &tools,
        C32_SKIP_TAPLO,
        &[("ruff", AWARE_LINTER)],
    );
    assert_eq!(cells(&rows, "C32"), [PASS, MISSING, MISSING]);
    assert_eq!(
        ids_with(&rows, "C32", MISSING),
        [("installed", "shellcheck.tool"), ("invocation", "shellcheck.works")]
            .map(|(a, b)| (a.to_string(), b.to_string()))
    );
    let (_, reason) = condition(&rows, "C32", "shellcheck.tool").expect("shellcheck");
    assert!(reason.contains("mise install shellcheck"), "{reason}");

    let rows = c32_rows("doctor-c32-silent", &tools, C32_SKIP_TAPLO, &[("ruff", "exit 0")]);
    assert_eq!(cells(&rows, "C32"), [PASS, MISSING, FAIL]);
    assert_eq!(
        ids_with(&rows, "C32", FAIL),
        [("invocation".to_string(), "ruff.works".to_string())]
    );
    assert!(condition(&rows, "C32", "ruff.works").expect("ruff").1.contains("ruff"));
    assert_eq!(
        condition(&rows, "C32", "shellcheck.works").expect("shellcheck").0,
        MISSING
    );
}

#[test]
fn c32_settings_conditions_name_what_is_wrong() {
    // Failing examples, each alone: a tool of the table that is not declared makes only that tool's condition "fail"; a name
    // in `skip` that is not in the table makes `skip.known` "fail" with the name as the reason. Passing example (the pair): the
    // clone with the tool declared and the name known has no "fail". In the package form without conf.d, the condition of the
    // binary of the pinned version is there and "fail" (and not there in the harness form).
    let tools = package_file("src/agents_harness/harness-tools.toml");
    let fakes = [("ruff", AWARE_LINTER), ("shellcheck", AWARE_LINTER)];
    let rows = c32_rows("doctor-c32-sound", &tools, C32_SKIP_TAPLO, &fakes);
    assert!(ids_with(&rows, "C32", FAIL).is_empty());
    let rows = c32_rows(
        "doctor-c32-undeclared-cond",
        &without_tool(&tools, "shellcheck"),
        C32_SKIP_TAPLO,
        &fakes,
    );
    assert_eq!(cell(&rows, "C32", "configured"), FAIL);
    assert_eq!(
        ids_with(&rows, "C32", FAIL),
        [("configured".to_string(), "shellcheck.declared".to_string())]
    );
    let rows = c32_rows(
        "doctor-c32-unknown-skip-cond",
        &tools,
        "[linters]\nskip = [\"taplo\", \"no-such-linter\"]\n",
        &fakes,
    );
    let (result, reason) = condition(&rows, "C32", "skip.known").expect("skip.known");
    assert_eq!(result, FAIL);
    assert!(reason.contains("no-such-linter"), "{reason}");

    let scratch = Scratch::new("doctor-c32-package-form");
    let rows = doctor(&git_tree(&scratch, &[("a.py", "A = 1\n"), (C31_DECLARATION, &tools)]));
    assert_eq!(
        condition(&rows, "C32", "install.launchable").expect("launchable").0,
        FAIL
    );
}

#[test]
fn c32_a_defect_with_no_target_does_not_check_the_other_cells() {
    // The settings are broken and no tracked file has a target extension (`skip` takes all): the item is a defect, the settings
    // cell `fail`, and the installed and invocation cells are "not checked" through the condition that there is a target, with the
    // reason. Passing example (the pair): the same clone with sound settings is `skipped` and has no condition.
    let tools = package_file("src/agents_harness/harness-tools.toml");
    let skip_all = "[linters]\nskip = [\"taplo\", \"ruff\", \"shellcheck\"]\n";
    let scratch = Scratch::new("doctor-c32-no-target");
    let root = harness_tree(
        &scratch,
        &[
            (C31_DECLARATION, &without_tool(&tools, "shellcheck")),
            (CONFIG, skip_all),
        ],
    );
    let rows = doctor(&root);
    assert_eq!(
        cells(&rows, "C32"),
        [FAIL, UNCHECKED, UNCHECKED],
        "{}",
        evidence(&rows, "C32")
    );
    assert_eq!(state(&rows, "C32"), "defect");
    assert_eq!(
        ids_with(&rows, "C32", UNCHECKED),
        [
            ("installed", "installed.has_target"),
            ("invocation", "invocation.has_target")
        ]
        .map(|(a, b)| (a.to_string(), b.to_string()))
    );
    let scratch = Scratch::new("doctor-c32-no-target-sound");
    let rows = doctor(&harness_tree(
        &scratch,
        &[(C31_DECLARATION, &tools), (CONFIG, skip_all)],
    ));
    assert_eq!(state(&rows, "C32"), "skipped");
    assert!(conditions_of(&rows, "C32").is_empty());
}
