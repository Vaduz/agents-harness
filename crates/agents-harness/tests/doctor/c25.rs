//! C25 The runner and the install agree.

use std::fs;

use super::support::*;
use crate::common;
use crate::common::*;

#[test]
fn c25_install_and_runner_agree() {
    let package = ("package.json", "{\"name\": \"probe\", \"private\": true}\n");
    let install = |body: String| uncomment(&body, "install = \"\"", "install = \"bun install --frozen-lockfile\"");
    // Failing example: install is bun but there is no lockfile, and the runner falls back to npm.
    let rows = templated_rows("doctor-c25-fail", &[package], install);
    assert_eq!(cell(&rows, "C25", "configured"), FAIL);
    let (result, reason) = condition(&rows, "C25", "install.agrees").unwrap();
    assert_eq!(
        (result.as_str(), reason.as_str()),
        (FAIL, "[node] install: bun, runner: npm")
    );
    // Passing example: place bun.lock.
    let rows = templated_rows("doctor-c25-pass", &[package, ("bun.lock", "")], install);
    assert_eq!(cell(&rows, "C25", "configured"), PASS);
    assert_eq!(condition(&rows, "C25", "install.agrees").unwrap().0, PASS);
}

// The runner that resolves on PATH must also start (`<runner> --version`). A pair on the same settings: a runner that
// fails to start (a mise shim whose version is not installed behaves like this) fails the invocation cell, and one that
// prints its version passes it.
#[test]
fn c25_runner_must_start() {
    let package = ("package.json", "{\"name\": \"probe\", \"private\": true}\n");
    let install = |body: String| uncomment(&body, "install = \"\"", "install = \"bun install --frozen-lockfile\"");
    for (label, body, want) in [("broken", "exit 1", FAIL), ("works", "echo 1.3.0", PASS)] {
        let scratch = Scratch::new(&format!("doctor-c25-start-{label}"));
        let config = install(template(&scratch));
        let root = git_tree(&scratch, &[(CONFIG, config.as_str()), package, ("bun.lock", "")]);
        let bin = scratch.path.join("fakebin");
        fs::create_dir_all(&bin).expect("directory for the fake bun");
        common::fake_bin(&bin, "bun", body);
        let path = format!("{}:{}", bin.display(), common::bare_path(&root));
        let rows = rows_of(&run_isolated(&root, &["doctor", "--json"], &[("PATH", path)]));
        assert_eq!(
            cell(&rows, "C25", "installed"),
            PASS,
            "{label}: {}",
            evidence(&rows, "C25")
        );
        assert_eq!(
            cell(&rows, "C25", "invocation"),
            want,
            "{label}: {}",
            evidence(&rows, "C25")
        );
        // The conditions: the runner is found and agrees; only the start differs, and its reason is the exit code.
        assert_eq!(condition(&rows, "C25", "install.agrees").unwrap().0, PASS, "{label}");
        assert_eq!(condition(&rows, "C25", "runner.found").unwrap().0, PASS, "{label}");
        let (result, reason) = condition(&rows, "C25", "runner.version").unwrap();
        assert_eq!(result, want, "{label}");
        if want == FAIL {
            assert_eq!(reason, "exit 1", "{label}");
            assert!(cell(&rows, "C25", "remediation").contains("--version"));
            assert_eq!(state(&rows, "C25"), "defect");
        } else {
            assert_eq!(evidence(&rows, "C25")["version"], "1.3.0");
            // A clone where everything passes lists the three conditions, and the document lists the same ones.
            let ids: Vec<String> = conditions_of(&rows, "C25").into_iter().map(|(_, id, _)| id).collect();
            assert_eq!(ids, ["install.agrees", "runner.found", "runner.version"]);
            assert_listed_conditions("C25", &rows, None);
        }
    }
}
/// A form: the label, the lockfile, the `ls --current` output of the fake mise (none: no mise), whether mise resolves a
/// bun, whether a shim of bun is on PATH, and the wanted cells.
struct Form(
    &'static str,
    &'static str,
    Option<&'static str>,
    bool,
    bool,
    [&'static str; 3],
);

fn missing_runner_forms() -> [Form; 8] {
    [
        Form("absent", "bun.lock", None, false, false, [PASS, MISSING, MISSING]),
        Form(
            "declared",
            "bun.lock",
            Some("{\"bun\":[{\"installed\":false}]}"),
            false,
            false,
            [PASS, MISSING, MISSING],
        ),
        Form(
            "shim",
            "bun.lock",
            Some("{\"bun\":[{\"installed\":false}]}"),
            false,
            true,
            [PASS, MISSING, MISSING],
        ),
        Form(
            "mise-only",
            "bun.lock",
            Some("{\"bun\":[{\"installed\":true}]}"),
            true,
            false,
            [PASS, PASS, PASS],
        ),
        // What counts as installed is the same as C31 (an entry, and every entry installed): the second entry not installed and
        // an empty list are not installed (the first used to count as installed); every entry installed is the passing pair.
        Form(
            "second-entry-not-installed",
            "bun.lock",
            Some("{\"bun\":[{\"installed\":true},{\"installed\":false}]}"),
            false,
            false,
            [PASS, MISSING, MISSING],
        ),
        Form(
            "no-entry",
            "bun.lock",
            Some("{\"bun\":[]}"),
            false,
            false,
            [PASS, MISSING, MISSING],
        ),
        Form(
            "every-entry-installed",
            "bun.lock",
            Some("{\"bun\":[{\"installed\":true},{\"installed\":true}]}"),
            true,
            false,
            [PASS, PASS, PASS],
        ),
        Form(
            "npm",
            "package-lock.json",
            Some("{\"node\":[{\"installed\":true}]}"),
            false,
            false,
            [PASS, MISSING, MISSING],
        ),
    ]
}

/// Runs doctor on the clone of a form (the install command follows the lockfile; a fake mise and a shim of bun are placed
/// as the form says).
fn runner_rows(form: &Form) -> Rows {
    let Form(label, lock, listing, mise_resolves, shim, _) = *form;
    let package = ("package.json", "{\"name\": \"probe\", \"private\": true}\n");
    let scratch = Scratch::new(&format!("doctor-c25-missing-{label}"));
    let command = if lock == "bun.lock" { "bun install" } else { "npm ci" };
    let config = uncomment(
        &template(&scratch),
        "install = \"\"",
        &format!("install = \"{command}\""),
    );
    let root = git_tree(&scratch, &[(CONFIG, config.as_str()), package, (lock, "")]);
    let bin = scratch.path.join("fakebin");
    let store = scratch.path.join("store");
    fs::create_dir_all(&bin).expect("directory for the fake tools");
    fs::create_dir_all(&store).expect("directory of the bun that mise resolves");
    let real_bun = common::fake_bin(&store, "bun", "echo 1.3.0");
    if let Some(listing) = listing {
        let which = if mise_resolves {
            format!("echo {}", real_bun.display())
        } else {
            "exit 1".to_string()
        };
        let body = format!(
            "case \"$1 $2\" in\n\"ls --current\") echo '{listing}';;\n\"which bun\") {which};;\n*) exit 1;;\nesac"
        );
        common::fake_bin(&bin, "mise", &body);
    }
    if shim {
        common::fake_bin(&bin, "bun", "echo shim cannot start >&2; exit 1");
    }
    let path = format!("{}:{}", bin.display(), common::bare_path(&root));
    rows_of(&run_isolated(&root, &["doctor", "--json"], &[("PATH", path)]))
}

/// The conditions say which of the three causes made the runner missing, and that the start was not tried.
fn assert_runner_conditions(rows: &Rows, label: &str, want: [&str; 3]) {
    let (found, why) = condition(rows, "C25", "runner.found").unwrap();
    let (started, not_started) = condition(rows, "C25", "runner.version").unwrap();
    if want[1] == MISSING {
        let expected = match label {
            "absent" => "mise にも宣言されていない",
            "npm" => "PATH に無い",
            _ => "宣言されているが、インストールされていない",
        };
        assert_eq!(found, MISSING, "{label}");
        assert!(why.contains(expected), "{label}: {why}");
        assert_eq!(started, MISSING, "{label}");
        assert!(not_started.contains("実行していない"), "{label}: {not_started}");
    } else {
        assert_eq!((found.as_str(), started.as_str()), (PASS, PASS), "{label}");
    }
}

/// A runner that is missing makes the item `partial` without starting it, and says in the remediation what to do next; one
/// that resolves is `implemented` with its version.
fn assert_runner_state_and_remediation(rows: &Rows, label: &str, want: [&str; 3]) {
    let remediation = cell(rows, "C25", "remediation");
    if want[1] == MISSING {
        assert_eq!(state(rows, "C25"), "partial", "{label}");
        assert!(
            evidence(rows, "C25").get("version").is_none(),
            "{label}: must not be launched"
        );
        // A `missing` cell says what to do next in the remediation; the reason of a cell that is not checked is not left.
        assert!(
            evidence(rows, "C25").get("notCheckedHere").is_none(),
            "{label}: {}",
            evidence(rows, "C25")
        );
        assert!(!remediation.is_empty(), "{label}");
        match label {
            "absent" => assert!(
                remediation.contains("宣言") && !remediation.contains("mise install bun"),
                "{remediation}"
            ),
            "npm" => assert!(
                remediation.contains("PATH") && !remediation.contains("mise install node"),
                "{remediation}"
            ),
            _ => assert!(remediation.contains("mise install bun"), "{remediation}"),
        }
    } else {
        assert_eq!(state(rows, "C25"), "implemented", "{label}");
        assert_eq!(evidence(rows, "C25")["resolvedFrom"], "mise");
        assert_eq!(evidence(rows, "C25")["version"], "1.3.0");
    }
}

// A runner that is not installed is not a failure (the rule that a tool that is not installed is not a failure): the
// installed and invocation cells are `missing` and the item is `partial`, the same state C31 gives for the same cause. The
// remediation carries the command to install only when mise declares the runner. A runner that is installed but cannot
// start stays `defect` (the pair is `c25_runner_must_start`). Forms, all on the same settings (bun.lock, so the runner is bun):
// not declared and absent; declared and not installed (a fake mise lists it with installed false); declared and not
// installed while a shim of it is on PATH (the shim is not started); resolved by mise but absent from PATH (passes);
// npm that mise has installed but PATH lacks (the harness starts npm from PATH, so it is `missing`).
#[test]
fn c25_runner_that_is_not_installed_is_missing_not_defect() {
    for form in missing_runner_forms() {
        let Form(label, _, _, _, _, want) = form;
        let rows = runner_rows(&form);
        assert_eq!(cells(&rows, "C25"), want, "{label}: {}", evidence(&rows, "C25"));
        assert_runner_conditions(&rows, label, want);
        assert_runner_state_and_remediation(&rows, label, want);
    }
}
