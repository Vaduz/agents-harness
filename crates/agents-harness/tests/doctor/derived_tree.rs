//! The items of a derived clone that `init` made and of a clone without the bootstrap.

use std::fs;

use super::support::*;
use crate::common::*;

/// The decision table of the clones of this file: one case, `git add -A` is denied.
const PROBE_CASES: &str = "[[config]]\nexpect = \"deny\"\ncommand = \"git add -A\"\n";

/// A derived clone made with `init`, with a decision table of one case (`git add -A` is denied) and a `[guard]` that only names the repository.
fn probe_tree(mise: &ClosedMise) -> DerivedTree<'_> {
    let config = "[guard]\nname = \"probe\"\n";
    DerivedTree::init(
        mise,
        VERSION,
        &[(".config/agent-harness-cases.toml", PROBE_CASES), (CONFIG, config)],
        true,
    )
}

// A derived clone's hooks and subcommands are launched from the delivered bootstrap The pair of paths: in an initialized clone, the invocation cells of C04, C05, C09, C10, T10 and
// C07 pass, and if only the bootstrap is broken while the binary in the pinned version's location is left, all of them
// fail (if the location's binary were launched directly, they would stay passing even if broken).
#[test]
fn derived_tree_items_go_through_the_bootstrap() {
    const ROUTED: [&str; 7] = ["C04-claude", "C04-codex", "C05", "C09", "C10", "T10", "C07"];

    let Some(mise) = ClosedMise::new("doctor-bootstrap") else {
        eprintln!("no mise, so the set that goes through bootstrap is not run");
        return;
    };
    let tree = probe_tree(&mise);
    // The delivered bootstrap launches the executable in the location.
    let started = tree.bootstrap(&["--version"]);
    assert_eq!(
        text(&started.stdout).trim(),
        format!("agents-harness {}", env!("CARGO_PKG_VERSION")),
        "{}",
        text(&started.stderr)
    );
    let rows = rows_of(&tree.run(None, &["doctor", "--json"]));
    for ident in ROUTED {
        assert_eq!(
            cell(&rows, ident, "invocation"),
            PASS,
            "{ident}: {}",
            evidence(&rows, ident)
        );
        assert!(
            evidence(&rows, ident).get("viaBootstrap").is_none(),
            "{ident} emitted viaBootstrap"
        );
    }
    write(&tree.root, ".agents/harness/bin/bootstrap", "#!/bin/sh\nexit 1\n");
    assert!(
        mise.place(VERSION).join("harness").is_file(),
        "there is no binary at the install location"
    );
    let rows = rows_of(&tree.run(None, &["doctor", "--json"]));
    for ident in ROUTED {
        assert_eq!(
            cell(&rows, ident, "invocation"),
            FAIL,
            "{ident}: {}",
            evidence(&rows, ident)
        );
    }
}

// A derived clone without bootstrap (an executable newer than the pin looking at a clone of a version that delivered
// bootstrap under the previous name). Items that launch hooks are not launched; all of them make
// the invocation cell missing (not set up: the fix is to deliver bootstrap), with the same reason as T10 states in its
// notCheckedHere in their remediation, and do not show the rule-fault messages. The side where the
// invocation cell fails in a clone where bootstrap exists and is broken is checked by
// derived_tree_items_go_through_the_bootstrap. As the fix, only when the pinned version is one that delivers bootstrap
// under the previous name (v0.0.0 of VERSION is before v1.1.0) and a bootstrap under the previous name exists, the way
// of running from that bootstrap and sync --to are shown; otherwise, deliver with sync.
#[test]
fn derived_tree_without_bootstrap_does_not_start_hooks() {
    const HOOKED: [&str; 6] = ["C05", "C06", "C07", "C09", "C10", "C11"];
    const RULE_FAULTS: [&str; 6] = [
        "guard の共通の規則の判定が、期待と違う",
        "取り消せないスクリプトが、Claude で ask、Codex で deny にならない",
        "guard のリポジトリ固有のテーブルテストが失敗している",
        "編集の記録がセッションごとに正しく分かれていない",
        "そのセッションが編集したファイルだけを対象にしていないか",
        "セッションの開始時の通知がそのファイルを知らせない",
    ];

    let Some(mise) = ClosedMise::new("doctor-no-bootstrap") else {
        eprintln!("no mise, so the set of a clone without bootstrap is not run");
        return;
    };
    let config = "[guard]\nname = \"probe\"\nirreversible_scripts = [\"deploy\"]\n";
    let tree = DerivedTree::init(
        &mise,
        VERSION,
        &[(".config/agent-harness-cases.toml", PROBE_CASES), (CONFIG, config)],
        true,
    );
    // Make it a clone that has a bootstrap under the previous name (since v1.3.0, nothing is delivered under the
    // previous name).
    let previous = ".agents/harness/bin/harness";
    fs::rename(
        tree.root.join(".agents/harness/bin/bootstrap"),
        tree.root.join(previous),
    )
    .expect("cannot move bootstrap to the previous name");
    // Check that the reason is the same as T10's, that the items that launch hooks are missing and none gives fail, and
    // that the rule-fault messages are not shown. The return value is the reason.
    let same_reason = |rows: &Rows| -> String {
        let why = evidence(rows, "T10")["notCheckedHere"]["invocation"]
            .as_str()
            .unwrap_or_else(|| panic!("T10 has no reason: {}", evidence(rows, "T10")))
            .to_string();
        assert!(
            why.contains("bootstrap（.agents/harness/bin/bootstrap）が無いので起動しない"),
            "{why}"
        );
        for ident in HOOKED {
            let row = &rows[ident];
            assert_eq!(cell(rows, ident, "invocation"), MISSING, "{ident}: {row}");
            assert!(!cells(rows, ident).contains(&FAIL.to_string()), "{ident}: {row}");
            assert!(
                row["remediation"]
                    .as_str()
                    .is_some_and(|said| said.contains(why.as_str())),
                "{ident}: {row}"
            );
            let said = row.to_string();
            for fault in RULE_FAULTS {
                assert!(!said.contains(fault), "{ident} reported a rule fault: {row}");
            }
        }
        assert!(evidence(rows, "C05").get("probes").is_none(), "C05 ran the probes");
        for item in ["C09", "C10"] {
            for (cell, id, result) in conditions_of(rows, item) {
                assert_eq!(result, MISSING, "{item} {cell} {id}");
                assert!(
                    condition(rows, item, &id).is_some_and(|(_, reason)| reason.contains(why.as_str())),
                    "{item} {id}"
                );
            }
        }
        let (result, reason) = condition(rows, "C11", "dirty.notified").expect("condition of C11");
        assert!(result == MISSING && reason.contains(why.as_str()), "{result} {reason}");
        why
    };
    // A bootstrap under the previous name exists, and the pinned version is before v1.1.0: shows the way of running
    // from that bootstrap and sync --to, and does not show sync.
    let rows = rows_of(&tree.run(None, &["doctor", "--json"]));
    let why = same_reason(&rows);
    assert!(
        why.contains(&format!("{previous} doctor")) && why.contains("harness sync --to"),
        "{why}"
    );
    assert!(!why.contains("sync で配布する"), "{why}");
    let remedy = rows["T10"]["remediation"].as_str().unwrap_or("").to_string();
    assert!(remedy.contains(&format!("{previous} doctor")), "{remedy}");
    assert!(!remedy.contains("harness sync で配布する"), "{remedy}");
    // Even if a file under the previous name exists, if the pinned version is v1.1.0 or later it is a forwarding sh, so
    // deliver with sync.
    mise.install("v9.0.0");
    write(&tree.root, CONF_D, &format!("[tools]\n\"{TOOL}\" = \"v9.0.0\"\n"));
    let rows = rows_of(&tree.run(None, &["doctor", "--json"]));
    let why = same_reason(&rows);
    assert!(
        why.contains("sync で配布する") && !why.contains("doctor を打ち"),
        "{why}"
    );
    // Even if the pinned version is before v1.1.0, if there is no bootstrap under the previous name, deliver with sync.
    write(&tree.root, CONF_D, &format!("[tools]\n\"{TOOL}\" = \"{VERSION}\"\n"));
    fs::remove_file(tree.root.join(previous)).expect("cannot delete the bootstrap under the previous name");
    let rows = rows_of(&tree.run(None, &["doctor", "--json"]));
    let why = same_reason(&rows);
    assert!(
        why.contains("sync で配布する") && !why.contains("doctor を打ち"),
        "{why}"
    );
}

/// The delivered wiring, symlinks and hooks of an initialized derived clone pass in every cell of T10, C02, C04, C07, C11
/// and C12.
fn assert_init_items_pass(rows: &Rows) {
    assert_eq!(cells(rows, "T10"), [PASS, PASS, PASS], "{}", evidence(rows, "T10"));
    assert_eq!(cells(rows, "C02"), [PASS, PASS, UNCHECKED], "{}", evidence(rows, "C02"));
    assert_eq!(
        cell(rows, "C04-claude", "invocation"),
        PASS,
        "{}",
        evidence(rows, "C04-claude")
    );
    assert_eq!(cells(rows, "C07"), [PASS, PASS, PASS], "{}", evidence(rows, "C07"));
    assert_eq!(evidence(rows, "C07")["configCasesRan"], 1);
    assert_eq!(cells(rows, "C12"), [PASS, PASS, PASS], "{}", evidence(rows, "C12"));
    assert_eq!(evidence(rows, "C12")["hookMode"], "pre-commit");
    assert_eq!(cells(rows, "C11"), [PASS, PASS, PASS], "{}", evidence(rows, "C11"));
    assert_listed_conditions("C11", rows, None);
}

/// The conditions of C07 in the form of a derived clone that passes: the three of the package form (the decision table, the pinned
/// version, guard-cases) and the one for each cell (a specific case ran), all passing, and the document lists them with the
/// conditions that only the harness repository has; a clone in the form of the harness repository, with the file of its decision
/// table, has the harness conditions and none of the package ones.
fn assert_c07_conditions(rows: &Rows) {
    let package_ids: Vec<(String, String)> = conditions_of(rows, "C07")
        .into_iter()
        .map(|(cell, id, result)| {
            assert_eq!(result, PASS, "{id}");
            (cell, id)
        })
        .collect();
    let want = [
        ("configured", "cases.exists"),
        ("installed", "install.launchable"),
        ("invocation", "guard_cases.passes"),
        ("configured", "cases.ran.configured"),
        ("installed", "cases.ran.installed"),
        ("invocation", "cases.ran.invocation"),
    ];
    assert_eq!(package_ids, want.map(|(c, id)| (c.to_string(), id.to_string())));
    let harness_scratch = Scratch::new("doctor-c07-harness");
    let harness_rows = doctor(&harness_tree(
        &harness_scratch,
        &[("crates/agents-harness/tests/hook_guard.rs", "// cases\n")],
    ));
    assert_eq!(cells(&harness_rows, "C07"), [PASS, PASS, UNCHECKED]);
    let harness_ids: Vec<(String, String, String)> = conditions_of(&harness_rows, "C07");
    assert_eq!(
        harness_ids,
        [
            ("configured", "harness.cases.exists", PASS),
            ("installed", "harness.installed.fixed", PASS),
            ("invocation", "harness.cases.run", "null"),
        ]
        .map(|(c, id, r)| (c.to_string(), id.to_string(), r.to_string()))
    );
    assert!(
        condition(&harness_rows, "C07", "harness.cases.run")
            .unwrap()
            .1
            .contains("rust-test")
    );
    assert_listed_conditions("C07", rows, Some(&harness_rows));
}

/// The conditions of T10 in the package form that passes: the delivered list, the kinds and the pinned version, and `sync --check`,
/// all passing; the document lists them with the ones only the harness repository has (the ledger), which this clone does not have.
fn assert_t10_conditions(rows: &Rows) {
    let t10_ids: Vec<(String, String)> = conditions_of(rows, "T10")
        .into_iter()
        .map(|(cell, id, result)| {
            assert_eq!(result, PASS, "{id}");
            (cell, id)
        })
        .collect();
    let want = [
        ("configured", "pin.delivered"),
        ("installed", "required.present"),
        ("installed", "install.launchable"),
        ("invocation", "sync.check_exit_zero"),
    ];
    assert_eq!(t10_ids, want.map(|(c, id)| (c.to_string(), id.to_string())));
    let t10_scratch = Scratch::new("doctor-t10-listed-harness");
    let ledger = package_file("src/agents_harness/harness-template.toml");
    let t10_harness = doctor(&harness_tree(
        &t10_scratch,
        &[("src/agents_harness/harness-template.toml", &ledger)],
    ));
    assert_listed_conditions("T10", rows, Some(&t10_harness));
}

/// Failing example: rewrite a delivered file (T10), and break the expectation of the repository's own decision table
/// (C07).
fn assert_rewritten_files_fail(tree: &DerivedTree, cases: &str) {
    let delivered = tree.root.join(".agents/harness/githooks/pre-commit");
    let body = fs::read_to_string(&delivered).expect("delivered hook");
    write(
        &tree.root,
        ".agents/harness/githooks/pre-commit",
        &format!("{body}# 書き換えた\n"),
    );
    write(
        &tree.root,
        ".config/agent-harness-cases.toml",
        &cases.replace("deny", "allow"),
    );
    let rows = rows_of(&tree.run(None, &["doctor", "--json"]));
    assert_eq!(cell(&rows, "T10", "invocation"), FAIL, "{}", evidence(&rows, "T10"));
    assert!(!strings(&evidence(&rows, "T10")["syncCheck"]).is_empty());
    // Only `sync --check` is not `pass`, with its exit code as the reason.
    assert_eq!(
        not_passed(&rows, "T10"),
        [("invocation".to_string(), "sync.check_exit_zero".to_string())]
    );
    assert!(
        condition(&rows, "T10", "sync.check_exit_zero")
            .unwrap()
            .1
            .starts_with("exit ")
    );
    assert_eq!(cell(&rows, "C07", "invocation"), FAIL, "{}", evidence(&rows, "C07"));
}

// An initialized derived clone (DerivedTree::init). Looks at the delivered wiring, symlinks and hooks, and
// bootstrap's sync --check (T10) and guard-cases (C07).
#[test]
fn init_derived_tree_items() {
    let Some(mise) = ClosedMise::new("doctor-init") else {
        eprintln!("no mise, so the set of an init-ed derived clone is not run");
        return;
    };
    let tree = probe_tree(&mise);
    let rows = rows_of(&tree.run(None, &["doctor", "--json"]));
    assert_init_items_pass(&rows);
    assert_c07_conditions(&rows);
    assert_t10_conditions(&rows);
    assert_rewritten_files_fail(&tree, PROBE_CASES);
}

// An initialized derived clone that has not written specific cases (the seed alone): C07 is not set up (all 3 cells
// missing), so it does not make the exit code 1 (the pair of `init_derived_tree_items`, where one case was written and all 3
// cells pass).
#[test]
fn init_derived_tree_without_specific_cases_is_not_set_up() {
    let Some(mise) = ClosedMise::new("doctor-init-nocases") else {
        eprintln!("no mise, so the set of an init-ed derived clone is not run");
        return;
    };
    // The seed of the decision table as delivered (no case in it).
    let seed = include_str!("../../../../src/agents_harness/template/.config/agent-harness-cases.toml.seed");
    let tree = DerivedTree::init(&mise, VERSION, &[(".config/agent-harness-cases.toml", seed)], true);
    let rows = rows_of(&tree.run(None, &["doctor", "--json"]));
    assert_eq!(
        cells(&rows, "C07"),
        [MISSING, MISSING, MISSING],
        "{}",
        evidence(&rows, "C07")
    );
    assert_eq!(state(&rows, "C07"), "missing");
    assert!(
        evidence(&rows, "C07").get("absentSeed").is_none(),
        "{}",
        evidence(&rows, "C07")
    );
    assert!(cell(&rows, "C07", "remediation").contains("[guard] name"));
    assert!(!cell(&rows, "C07", "remediation").is_empty());
    // Only the condition that a case ran is missing in each cell, and the conditions that were checked keep their results: the
    // decision table exists, the pinned version starts and guard-cases passed (failing example: the same clone with a case written
    // passes all of them in `init_derived_tree_items`).
    for id in ["cases.exists", "install.launchable", "guard_cases.passes"] {
        assert_eq!(condition(&rows, "C07", id).unwrap().0, PASS, "{id}");
    }
    for cell_name in ["configured", "installed", "invocation"] {
        let id = format!("cases.ran.{cell_name}");
        assert_eq!(condition(&rows, "C07", &id).unwrap().0, MISSING, "{id}");
    }
}
