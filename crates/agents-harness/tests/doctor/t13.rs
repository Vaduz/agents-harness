//! T13 Harness version lag.

use super::support::*;
use crate::common;
use crate::common::*;
use std::fs;

// The harness repository (the [package] name in crates/agents-harness/Cargo.toml is agents-harness) is skipped (it is the
// source of the delivery), and the evidence has the clone identification, the marker file, and the executable that ran
// doctor.
#[test]
fn t13_harness_tree_is_skipped() {
    let scratch = Scratch::new("doctor-t13-harness");
    let root = harness_tree(&scratch, &[]);
    let rows = doctor(&root);
    assert_eq!(cells(&rows, "T13"), [UNCHECKED, UNCHECKED, UNCHECKED]);
    assert_eq!(state(&rows, "T13"), "skipped");
    let found = evidence(&rows, "T13");
    assert_eq!(found["tree"], "harness");
    assert_eq!(found["marker"], common::HARNESS_MARKER);
    assert_eq!(found["markerDeclaresHarness"], true);
    assert!(
        found["executable"].as_str().is_some_and(|exe| exe.ends_with("harness")),
        "{found}"
    );
    assert!(
        found["reason"].as_str().is_some_and(
            |reason| reason.contains("crates/agents-harness/Cargo.toml の [package] name が agents-harness")
        ),
        "{found}"
    );
    // Failing example: a derived clone with no version pin has the configured cell fail.
    let other = Scratch::new("doctor-t13-bare");
    let rows = doctor(&git_tree(&other, &[("pyproject.toml", OTHER_PYPROJECT)]));
    assert_eq!(cell(&rows, "T13", "configured"), FAIL);
    assert_eq!(state(&rows, "T13"), "defect");
    assert!(
        !cell(&rows, "T13", "remediation").contains("git rebase --skip"),
        "shows the way to fix a conflict to a clone without a pin"
    );
    // Failing example: a pin file with a conflict mark (a rebase stopped on it) is also a defect, and the remediation
    // names the commands that go back (the pin file itself is blocked for the agent).
    let conflicted = Scratch::new("doctor-t13-conflict");
    let tree = git_tree(
        &conflicted,
        &[(
            common::CONF_D,
            "[tools]\n<<<<<<< HEAD\n\"github:Vaduz/agents-harness\" = \"v1.0.0\"\n=======\n\"github:Vaduz/agents-harness\" = \"v1.0.1\"\n>>>>>>> origin/main\n",
        )],
    );
    // With nothing in progress (the markers are in a commit), the file is written anew.
    let fix = cell(&doctor(&tree), "T13", "remediation");
    assert!(fix.contains("sync --to <tag>") && !fix.contains("git rebase"), "{fix}");
    fs::create_dir_all(tree.join(".git/rebase-merge")).expect("a stopped rebase");
    let rows = doctor(&tree);
    assert_eq!(cell(&rows, "T13", "configured"), FAIL);
    assert_eq!(state(&rows, "T13"), "defect");
    let fix = cell(&rows, "T13", "remediation");
    assert!(
        fix.contains("衝突のマーカー") && fix.contains("git rebase --skip") && fix.contains("git rebase --abort"),
        "{fix}"
    );
}

/// T13 for a derived clone whose location is in a closed mise. `latest` is the answer of `mise latest` (empty means
/// out of reach).
fn t13_derived(installed: bool, latest: &str, pyproject: Option<&str>) -> Option<Rows> {
    let Some(mut mise) = ClosedMise::new("doctor-t13") else {
        eprintln!("no mise, so the T13 derived-clone set is not run");
        return None;
    };
    mise.fake_latest(latest);
    if installed {
        mise.install(VERSION);
    }
    let tree = DerivedTree::build(&mise, VERSION);
    if let Some(body) = pyproject {
        write(&tree.root, "pyproject.toml", body);
    }
    Some(rows_of(&tree.run(None, &["doctor", "--json"])))
}

#[test]
fn t13_derived_tree_reads_the_github_place() {
    // Passing example: the pinned version is installed and equals the latest. The harness called by name exists only in
    // this location.
    let Some(rows) = t13_derived(true, VERSION, None) else {
        return;
    };
    assert_eq!(cells(&rows, "T13"), [PASS, PASS, PASS], "{}", evidence(&rows, "T13"));
    assert_eq!(evidence(&rows, "T13")["installed"], env!("CARGO_PKG_VERSION"));
    // Failing example: older than the latest Release.
    let Some(rows) = t13_derived(true, "v99.0.0", None) else {
        return;
    };
    assert_eq!(cell(&rows, "T13", "configured"), FAIL);
    assert!(cell(&rows, "T13", "remediation").contains("sync --to"));
    // Failing example: the pinned version is not installed.
    let Some(rows) = t13_derived(false, VERSION, None) else {
        return;
    };
    assert_eq!(cell(&rows, "T13", "installed"), FAIL);
    // When the latest is out of reach, the configured cell is not checked (null) with a reason, and the others still
    // pass (so the item is implemented: the exit code does not depend on the network).
    let Some(rows) = t13_derived(true, "", None) else {
        return;
    };
    assert_eq!(
        cells(&rows, "T13"),
        [UNCHECKED, PASS, PASS],
        "{}",
        evidence(&rows, "T13")
    );
    assert_eq!(state(&rows, "T13"), "implemented");
    assert!(evidence(&rows, "T13")["notCheckedHere"]["configured"].is_string());
    // The derived repository's own pyproject.toml (a Python app) is not used for the decision; it is viewed as a
    // derived repository.
    let Some(rows) = t13_derived(true, VERSION, Some(OTHER_PYPROJECT)) else {
        return;
    };
    assert_eq!(cells(&rows, "T13"), [PASS, PASS, PASS], "{}", evidence(&rows, "T13"));
}

#[test]
fn t13_sees_releases_hidden_by_the_release_age() {
    // Mise latest does not answer a new Release hidden by minimum_release_age. When the pin looks
    // like the latest, run mise latest once more without the filtering, and look at the hidden version.
    let hiding = |visible: &str, including_hidden: &str| -> Option<Rows> {
        let Some(mut mise) = ClosedMise::new("doctor-t13-hidden") else {
            eprintln!("no mise, so the T13 hidden-version set is not run");
            return None;
        };
        mise.fake_latest_hiding(visible, including_hidden);
        mise.install(VERSION);
        let tree = DerivedTree::build(&mise, VERSION);
        Some(rows_of(&tree.run(None, &["doctor", "--json"])))
    };
    // Failing example: the visible latest equals the pin, but a hidden newer version exists. The configured cell is
    // null (not checked), and shows the hidden version, the reason and how to fix it.
    let Some(rows) = hiding(VERSION, "v99.0.0") else {
        return;
    };
    assert_eq!(
        cells(&rows, "T13"),
        [UNCHECKED, PASS, PASS],
        "{}",
        evidence(&rows, "T13")
    );
    assert_eq!(state(&rows, "T13"), "implemented");
    let found = evidence(&rows, "T13");
    assert_eq!(found["latest"], VERSION, "{found}");
    assert_eq!(found["latestIncludingHidden"], "v99.0.0", "{found}");
    assert!(
        found["notCheckedHere"]["configured"]
            .as_str()
            .is_some_and(|why| why.contains("minimum_release_age で隠れている新しい Release v99.0.0")),
        "{found}"
    );
    let remediation = cell(&rows, "T13", "remediation");
    assert!(
        remediation
            .contains("時間が経てば自動でバージョンアップされる。すぐにするには harness sync --to v99.0.0 を実行する"),
        "{remediation}"
    );
    // Passing example: pass if it is the same version even without the filtering.
    let Some(rows) = hiding(VERSION, VERSION) else {
        return;
    };
    assert_eq!(cells(&rows, "T13"), [PASS, PASS, PASS], "{}", evidence(&rows, "T13"));
    assert_eq!(evidence(&rows, "T13")["latestIncludingHidden"], VERSION);
    // If a newer version is visible, fail regardless of the hidden version (the second run is not made).
    let Some(rows) = hiding("v98.0.0", "v99.0.0") else {
        return;
    };
    assert_eq!(cell(&rows, "T13", "configured"), FAIL);
    assert!(evidence(&rows, "T13").get("latestIncludingHidden").is_none());
}

const T13_CONDITIONS: [&str; 5] = [
    "pinned",
    "latest",
    "installed",
    "bin_paths.provided",
    "bin_paths.only_pinned",
];

#[test]
fn t13_lists_a_condition_for_each_check_and_names_only_the_one_that_fails() {
    // Passing example: a clone whose pinned version is installed and is the latest lists the 5 conditions, all "pass", in
    // the order of the cells, and the harness repository (where T13 is skipped) lists none, so the conditions the document says
    // are of the derived form only are exactly the ones the row has (`assert_listed_conditions`). Failing examples, each
    // with only its own condition not "pass": a pin older than the latest Release (`latest`, naming the Release), a pin that is
    // not installed (`installed`; the two of the invocation cell are not checked, with the reason), a latest Release out of reach
    // or hidden (`latest` is not checked, with the reason), and a clone with no pin (`pinned` fails and the four others are not
    // checked).
    let Some(rows) = t13_derived(true, VERSION, None) else {
        return;
    };
    let ids: Vec<String> = results_of(&rows, "T13").into_iter().map(|(id, _)| id).collect();
    assert_eq!(ids, T13_CONDITIONS);
    assert!(
        results_of(&rows, "T13").iter().all(|(_, result)| result == PASS),
        "{:?}",
        results_of(&rows, "T13")
    );
    let harness = Scratch::new("doctor-t13-listed");
    let harness_rows = doctor(&harness_tree(&harness, &[]));
    assert!(conditions_of(&harness_rows, "T13").is_empty());
    assert_listed_conditions("T13", &rows, Some(&harness_rows));

    let Some(rows) = t13_derived(true, "v99.0.0", None) else {
        return;
    };
    let only_latest: Vec<String> = results_of(&rows, "T13")
        .into_iter()
        .filter(|(_, result)| result != PASS)
        .map(|(id, result)| format!("{id}:{result}"))
        .collect();
    assert_eq!(only_latest, ["latest:fail"]);
    assert!(condition_reason(&rows, "T13", "latest").contains("v99.0.0"));
    assert_eq!(cells(&rows, "T13"), [FAIL, PASS, PASS]);

    let Some(rows) = t13_derived(false, VERSION, None) else {
        return;
    };
    let got = results_of(&rows, "T13");
    assert_eq!(
        got.iter().filter(|(_, r)| r != PASS).collect::<Vec<_>>(),
        [
            &("installed".to_string(), FAIL.to_string()),
            &("bin_paths.provided".to_string(), UNCHECKED.to_string()),
            &("bin_paths.only_pinned".to_string(), UNCHECKED.to_string())
        ]
    );
    assert!(!condition_reason(&rows, "T13", "bin_paths.provided").is_empty());
    assert_eq!(cells(&rows, "T13"), [PASS, FAIL, UNCHECKED]);

    let Some(rows) = t13_derived(true, "", None) else {
        return;
    };
    let got = results_of(&rows, "T13");
    assert_eq!(
        got.iter().filter(|(_, r)| r != PASS).collect::<Vec<_>>(),
        [&("latest".to_string(), UNCHECKED.to_string())]
    );
    assert!(!condition_reason(&rows, "T13", "latest").is_empty());
    assert_eq!(cells(&rows, "T13"), [UNCHECKED, PASS, PASS]);

    let hiding = ClosedMise::new("doctor-t13-hidden-conditions");
    let Some(mut mise) = hiding else {
        return;
    };
    mise.fake_latest_hiding(VERSION, "v99.0.0");
    mise.install(VERSION);
    let tree = DerivedTree::build(&mise, VERSION);
    let rows = rows_of(&tree.run(None, &["doctor", "--json"]));
    assert_eq!(
        results_of(&rows, "T13")
            .into_iter()
            .filter(|(_, r)| r != PASS)
            .collect::<Vec<_>>(),
        [("latest".to_string(), UNCHECKED.to_string())]
    );
    assert!(condition_reason(&rows, "T13", "latest").contains("v99.0.0"));

    let bare = Scratch::new("doctor-t13-unpinned");
    let rows = doctor(&git_tree(&bare, &[("pyproject.toml", OTHER_PYPROJECT)]));
    let got = results_of(&rows, "T13");
    assert_eq!(
        got.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(),
        T13_CONDITIONS
    );
    assert_eq!(got[0].1, FAIL);
    assert!(got[1..].iter().all(|(_, result)| result == UNCHECKED), "{got:?}");
    assert_eq!(cells(&rows, "T13"), [FAIL, UNCHECKED, UNCHECKED]);
    for id in &T13_CONDITIONS[1..] {
        assert!(!condition_reason(&rows, "T13", id).is_empty(), "{id}");
    }
}
