//! C01 to C06: the conditions that the cells of the six items check in one clone where everything holds, and the
//! examples that drop one of them.

use super::support::*;
use crate::common::*;
use std::fs;

const C0_ITEMS: [&str; 7] = ["C01", "C02", "C03", "C04-claude", "C04-codex", "C05", "C06"];

#[test]
fn c01_to_c06_list_their_conditions_and_all_pass_in_a_clone_where_everything_holds() {
    // Passing example: a clone where everything holds lists, for each item, the conditions of each cell, every one "pass", and
    // the ids do not repeat. The cells follow them. Failing example: the same clone without the condition of a cell (a cell
    // with no condition is not checked): the invocation cell of C02 has none, and is null.
    let rows = c0_clone("doctor-c0-all-pass", C0_GUARD, |_| {});
    assert_c0_items_all_pass_with_unique_ids(&rows);
    assert_c01_to_c03_condition_ids(&rows);
    assert_c04_condition_ids(&rows);
    assert_c05_c06_condition_ids(&rows);
}

/// The ids of the conditions of one cell of one item, in the order they are listed.
fn cell_ids(rows: &Rows, item: &str, cell: &str) -> Vec<String> {
    conditions_of(rows, item)
        .into_iter()
        .filter(|(c, _, _)| c == cell)
        .map(|(_, id, _)| id)
        .collect()
}

/// Every condition is "pass", the ids do not repeat, and the item is implemented.
fn assert_c0_items_all_pass_with_unique_ids(rows: &Rows) {
    for item in ["C01", "C02", "C03"] {
        assert_listed_conditions(item, rows, None);
    }
    for item in C0_ITEMS {
        assert_eq!(not_passed(rows, item), Vec::<(String, String)>::new(), "{item}");
        let all: Vec<String> = conditions_of(rows, item).into_iter().map(|(_, id, _)| id).collect();
        let mut unique = all.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), all.len(), "{item}: duplicate id");
        assert_eq!(state(rows, item), "implemented", "{item}: {}", evidence(rows, item));
    }
}

/// The condition ids of C01, C02 and C03 (C02 has none in the invocation cell, so it stays unchecked).
fn assert_c01_to_c03_condition_ids(rows: &Rows) {
    let ids = |item: &str, cell: &str| cell_ids(rows, item, cell);
    assert_eq!(ids("C03", "configured"), ["configured.fixed"]);
    assert_eq!(ids("C01", "configured"), ["agents.tracked"]);
    assert_eq!(
        ids("C01", "installed"),
        ["agents.exists", "claude.imports_agents", "claude_local.not_alone"]
    );
    assert_eq!(ids("C01", "invocation"), ["record.loaded"]);
    assert_eq!(ids("C02", "configured"), ["links.tracked"]);
    assert_eq!(ids("C02", "installed"), ["links.resolve"]);
    assert!(ids("C02", "invocation").is_empty());
    assert_eq!(cells(rows, "C02"), [PASS, PASS, UNCHECKED]);
    assert_eq!(ids("C03", "installed"), ["skills.exist"]);
    assert_eq!(ids("C03", "invocation"), ["frontmatter.ok"]);
}

/// The condition ids of C04-claude and C04-codex.
fn assert_c04_condition_ids(rows: &Rows) {
    let ids = |item: &str, cell: &str| cell_ids(rows, item, cell);
    assert_eq!(
        ids("C04-claude", "configured"),
        [
            "wiring.readable",
            "wiring.pretooluse",
            "Bash.matcher",
            "Write.matcher",
            "Edit.matcher",
            "MultiEdit.matcher",
            "NotebookEdit.matcher",
            "hooks.some"
        ]
    );
    assert_eq!(
        ids("C04-codex", "configured"),
        [
            "wiring.readable",
            "wiring.pretooluse",
            "Bash.matcher",
            "apply_patch.matcher",
            "Edit.matcher",
            "Write.matcher",
            "hooks.some"
        ]
    );
    for item in ["C04-claude", "C04-codex"] {
        // The pinned version is asked only in a clone in the package form.
        assert_eq!(ids(item, "installed"), ["hooks.targets"], "{item}");
        assert_eq!(ids(item, "invocation"), ["guard.denies"], "{item}");
    }
}

/// The condition ids of C05 and C06.
fn assert_c05_c06_condition_ids(rows: &Rows) {
    let ids = |item: &str, cell: &str| cell_ids(rows, item, cell);
    assert_eq!(ids("C05", "configured"), ["configured.fixed"]);
    assert_eq!(ids("C05", "installed"), ["hook.exists"]);
    assert_eq!(ids("C05", "invocation").len(), 11);
    assert!(ids("C05", "invocation").contains(&"force_push.probe".to_string()));
    assert_eq!(ids("C06", "configured"), ["configured.fixed"]);
    assert_eq!(ids("C06", "installed"), ["installed.fixed"]);
    assert_eq!(
        ids("C06", "invocation"),
        [
            "scripts.written",
            "pipeline_name_pattern.readable",
            "pipeline_path_pattern.readable",
            "deploy.irreversible"
        ]
    );
}

#[test]
fn a_dropped_condition_is_the_only_one_that_is_not_pass() {
    // Each failing example drops one condition of a clone where everything holds, and only that condition is "fail" (the
    // cell follows it, the neighbours stay "pass"): one symlink that git does not track (C02 configured; the other two are
    // not named), a `[guard]` whose pattern Rust's regex cannot read (C06; the other pattern and the script stay "pass"), a
    // skill whose frontmatter is broken (C03), a wiring whose matcher lacks one tool (C04-claude; the other tools stay "pass").
    let rows = c0_clone("doctor-c0-untracked", C0_GUARD, |root| {
        git(root, &["rm", "-q", "--cached", "--", ".codex/hooks.json"]);
    });
    assert_eq!(
        not_passed(&rows, "C02"),
        [("configured".to_string(), "links.tracked".to_string())]
    );
    assert_eq!(cells(&rows, "C02"), [FAIL, PASS, UNCHECKED]);
    let reason = condition(&rows, "C02", "links.tracked").expect("links.tracked").1;
    assert!(
        reason.contains(".codex/hooks.json") && !reason.contains(".claude/skills"),
        "{reason}"
    );

    let pattern = format!("{C0_GUARD}pipeline_name_pattern = \"(?=deploy)\"\n");
    let rows = c0_clone("doctor-c0-pattern", &pattern, |_| {});
    assert_eq!(
        not_passed(&rows, "C06"),
        [("invocation".to_string(), "pipeline_name_pattern.readable".to_string())]
    );
    assert_eq!(cells(&rows, "C06"), [PASS, PASS, FAIL]);
    assert_eq!(
        condition(&rows, "C06", "pipeline_name_pattern.readable").map(|(_, reason)| reason),
        Some("(?=deploy)".to_string())
    );

    let rows = c0_clone("doctor-c0-frontmatter", C0_GUARD, |root| {
        write(
            root,
            "src/agents_harness/skills/a/SKILL.md",
            &SKILL.replace("説明。", "issue #x を直す"),
        );
    });
    assert_eq!(
        not_passed(&rows, "C03"),
        [("invocation".to_string(), "frontmatter.ok".to_string())]
    );

    let rows = c0_clone("doctor-c0-matcher", C0_GUARD, |root| {
        let body = fs::read_to_string(root.join(".claude/settings.json")).unwrap();
        write(root, ".claude/settings.json", &body.replace("|MultiEdit", ""));
    });
    assert_eq!(
        not_passed(&rows, "C04-claude"),
        [("configured".to_string(), "MultiEdit.matcher".to_string())]
    );
    assert_eq!(cells(&rows, "C04-claude"), [FAIL, PASS, PASS]);
    assert_eq!(state(&rows, "C04-codex"), "implemented");
}

/// With the hooks launchable: the executable and the 11 probes of C05 pass, and the document lists the conditions of the
/// derived form, including the ones only that form has (the pinned version).
fn assert_launchable_conditions(rows: &Rows) {
    assert_eq!(not_passed(rows, "C05"), Vec::<(String, String)>::new());
    // The executable and the 11 probes (the configured cell is not asked anything).
    let healthy: Vec<String> = conditions_of(rows, "C05")
        .into_iter()
        .filter(|(cell, _, _)| cell != "configured")
        .map(|(_, id, _)| id)
        .collect();
    assert_eq!(healthy.len(), 12, "{healthy:?}");
    // The document lists the conditions of the derived form, including the ones only that form has (the pinned version).
    let harness_rows = c0_clone("doctor-c0-listed-harness", C0_GUARD, |_| {});
    for item in ["C04-claude", "C04-codex", "C05", "C06"] {
        assert_listed_conditions(item, rows, Some(&harness_rows));
    }
    assert_eq!(
        condition(rows, "C04-claude", "pin.launchable").map(|(r, _)| r),
        Some(PASS.to_string())
    );
    assert_eq!(
        condition(rows, "C06", "pin.launchable").map(|(r, _)| r),
        Some(PASS.to_string())
    );
    assert!(condition(&harness_rows, "C04-claude", "pin.launchable").is_none());
    assert!(condition(&harness_rows, "C06", "pin.launchable").is_none());
}

/// Without the bootstrap: the conditions that ask the guard are `missing` with the reason of T10, and the ones that do not
/// need the guard keep their results. The bootstrap is put back at the end.
fn assert_missing_bootstrap_conditions(tree: &DerivedTree) {
    let bootstrap = tree.root.join(".agents/harness/bin/bootstrap");
    let kept = fs::read(&bootstrap).expect("bootstrap");
    fs::remove_file(&bootstrap).expect("remove bootstrap");
    let rows = rows_of(&tree.run(None, &["doctor", "--json"]));
    assert_t03_passes(&rows);
    let probes: Vec<(String, String)> = not_passed(&rows, "C05");
    assert_eq!(probes.len(), 11, "{probes:?}");
    for (cell, id) in &probes {
        assert_eq!(cell, "invocation");
        let (result, reason) = condition(&rows, "C05", id).expect(id);
        assert_eq!(
            (result.as_str(), reason.contains("bootstrap（")),
            (MISSING, true),
            "{id}: {reason}"
        );
    }
    assert_eq!(cells(&rows, "C05"), [PASS, PASS, MISSING]);
    assert_eq!(
        not_passed(&rows, "C06"),
        [("invocation".to_string(), "deploy.irreversible".to_string())]
    );
    assert_eq!(cells(&rows, "C06"), [PASS, PASS, MISSING]);
    assert_eq!(
        condition(&rows, "C06", "pipeline_name_pattern.readable").map(|(r, _)| r),
        Some(PASS.to_string())
    );
    fs::write(&bootstrap, kept).expect("restore bootstrap");
    write_executable(
        &tree.root,
        ".agents/harness/bin/bootstrap",
        &fs::read_to_string(&bootstrap).unwrap(),
    );
}

/// With the pinned version not installed: the installed cell fails and the conditions that ask the guard are not checked.
fn assert_not_installed_conditions(tree: &DerivedTree, mise: &ClosedMise) {
    fs::remove_dir_all(mise.scratch.path.join("mise/data/installs")).expect("installs");
    let rows = rows_of(&tree.run(None, &["doctor", "--json"]));
    assert_eq!(
        cells(&rows, "C05"),
        [PASS, FAIL, UNCHECKED],
        "{}",
        evidence(&rows, "C05")
    );
    assert_eq!(not_passed(&rows, "C05").len(), 12);
    assert_eq!(
        condition(&rows, "C05", "hook.exists").map(|(r, _)| r),
        Some(FAIL.to_string())
    );
    assert_eq!(
        condition(&rows, "C05", "add_all.probe").map(|(r, _)| r),
        Some(UNCHECKED.to_string())
    );
    assert_eq!(
        cells(&rows, "C06"),
        [PASS, FAIL, UNCHECKED],
        "{}",
        evidence(&rows, "C06")
    );
    assert_eq!(
        condition(&rows, "C06", "pin.launchable").map(|(r, _)| r),
        Some(FAIL.to_string())
    );
    for id in [
        "deploy.irreversible",
        "pipeline_name_pattern.readable",
        "pipeline_path_pattern.readable",
    ] {
        assert_eq!(
            condition(&rows, "C06", id).map(|(r, _)| r),
            Some(UNCHECKED.to_string()),
            "{id}"
        );
    }
    for ident in ["C04-claude", "C04-codex"] {
        assert_eq!(
            condition(&rows, ident, "guard.denies").map(|(r, _)| r),
            Some(UNCHECKED.to_string())
        );
        assert_eq!(
            condition(&rows, ident, "pin.launchable").map(|(r, _)| r),
            Some(FAIL.to_string())
        );
    }
}

// In a derived clone: without bootstrap, the conditions that ask the guard are `missing` with the reason of T10 (C05's 11
// probes, C06's script) and the ones that do not need the guard keep their results (C06's patterns pass); with the pinned
// version not installed, the installed cell fails with the condition of the executable (C05) or of the pinned version
// (C06), and the conditions that ask the guard are not checked, with the reason. Failing example: a single probe
// reported as "fail" for a guard that was never asked.
#[test]
fn c05_and_c06_conditions_follow_whether_the_hooks_can_be_launched() {
    let Some(mise) = ClosedMise::new("doctor-c05-c06-launch") else {
        eprintln!("no mise, so the set where the hook cannot be started is not run");
        return;
    };
    let config = "[guard]\nname = \"probe\"\nirreversible_scripts = [\"deploy\"]\n";
    let tree = DerivedTree::init(&mise, VERSION, &[(CONFIG, config)], true);
    let rows = rows_of(&tree.run(None, &["doctor", "--json"]));
    assert_t03_passes(&rows);
    assert_launchable_conditions(&rows);
    assert_missing_bootstrap_conditions(&tree);
    assert_not_installed_conditions(&tree, &mise);
}
