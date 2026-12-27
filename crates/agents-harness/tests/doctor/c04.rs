//! C04: the wiring of the guard hook of both hosts.

use std::fs;

use super::support::*;
use crate::common::*;

#[test]
fn c04_conditions_of_a_wiring_that_cannot_be_read_are_not_checked_with_the_reason() {
    // A wiring file that is not JSON: the readable condition fails and the others are not checked, with the reason; a JSON with
    // no PreToolUse: that condition fails and the file is readable. Passing example: the clone where everything holds has
    // neither. The cells are fail, not checked, not checked in both.
    let rows = c0_clone("doctor-c04-garbled", C0_GUARD, |root| {
        write(root, ".agents/hooks.json", "{ not json");
    });
    assert_eq!(cells(&rows, "C04-codex"), [FAIL, UNCHECKED, UNCHECKED]);
    let list = conditions_of(&rows, "C04-codex");
    for (_, id, result) in &list {
        assert_eq!(result, if id == "wiring.readable" { FAIL } else { UNCHECKED }, "{id}");
    }
    assert_eq!(cells(&rows, "C04-claude"), [PASS, PASS, PASS]);
    let reason = condition(&rows, "C04-codex", "hooks.targets").unwrap().1;
    assert!(reason.contains("配線の欄が fail"), "{reason}");

    let rows = c0_clone("doctor-c04-no-pretooluse", C0_GUARD, |root| {
        write(root, ".agents/hooks.json", "{}\n");
    });
    assert_eq!(cells(&rows, "C04-codex"), [FAIL, UNCHECKED, UNCHECKED]);
    let failed: Vec<String> = conditions_of(&rows, "C04-codex")
        .into_iter()
        .filter(|(_, _, result)| result == FAIL)
        .map(|(_, id, _)| id)
        .collect();
    assert_eq!(failed, ["wiring.pretooluse"]);
    assert_eq!(
        condition(&rows, "C04-codex", "wiring.readable").map(|(r, _)| r),
        Some(PASS.to_string())
    );
}

// C04-claude lists in the evidence the allow rules that name the previous version's bootstrap path, and says to
// remove them, but does not fail the cell (What sync withdraws is only the 12 that the wiring
// delivered; what remains is hand-added rules).
#[test]
fn c04_lists_allow_rules_at_the_previous_path() {
    let scratch = Scratch::new("doctor-c04-previous-allow");
    let root = harness_tree(&scratch, &[]);
    let forward = format!("#!/bin/sh\nexec \"{}\" \"$@\"\n", bin().display());
    write_executable(&root, "src/agents_harness/bin/bootstrap", &forward);
    let settings = |allow: &[&str]| {
        let guard = "\"$CLAUDE_PROJECT_DIR/src/agents_harness/bin/bootstrap\" hook guard";
        serde_json::json!({
            "hooks": {"PreToolUse": [{"matcher": "Bash|Write|Edit|MultiEdit|NotebookEdit", "hooks": [{"type": "command", "command": guard}]}]},
            "permissions": {"allow": allow},
        })
        .to_string()
    };
    let previous = [
        "Bash(.agents/harness/bin/harness check:*)",
        "Bash(./.agents/harness/bin/harness:*)",
        "Bash(src/agents_harness/bin/harness sync:*)",
    ];
    // Passing example: rules that do not start with the previous path, and rules for another file that has the previous
    // path as a prefix (harness.py), are not listed.
    let others = [
        "Bash(.agents/harness/bin/bootstrap sync:*)",
        "Bash(harness sync:*)",
        "Bash(/usr/bin/python3 .agents/harness/bin/harness.py:*)",
        "Bash(.agents/harness/bin/harness.py:*)",
    ];
    write(&root, ".claude/settings.json", &settings(&others));
    let rows = doctor(&root);
    assert_eq!(
        cells(&rows, "C04-claude"),
        [PASS, PASS, PASS],
        "{}",
        evidence(&rows, "C04-claude")
    );
    assert_eq!(
        strings(&evidence(&rows, "C04-claude")["previousPathAllow"]),
        Vec::<String>::new()
    );
    assert_eq!(cell(&rows, "C04-claude", "remediation"), "");
    // The failing side: rules that name the previous path are listed, and it says to remove them. The cell stays pass.
    let mut allow = others.to_vec();
    allow.extend(previous);
    write(&root, ".claude/settings.json", &settings(&allow));
    let rows = doctor(&root);
    assert_eq!(
        cells(&rows, "C04-claude"),
        [PASS, PASS, PASS],
        "{}",
        evidence(&rows, "C04-claude")
    );
    assert_eq!(strings(&evidence(&rows, "C04-claude")["previousPathAllow"]), previous);
    let remedy = cell(&rows, "C04-claude", "remediation");
    assert!(
        remedy.contains("3 行残っている") && remedy.contains("previousPathAllow"),
        "{remedy}"
    );
}

// C04 does not launch the delivered bootstrap when the pinned version is not installed: the bootstrap would install the
// pinned version (`mise install`), and doctor does not install. The pair: with the pinned version installed, C04-claude and
// C04-codex launch the guard and see it deny; without it, they do not launch it, the "installed" cell fails, and no `mise
// install` is called, so a second run gives the same cells as the first and the pinned version is still not installed.
#[test]
fn c04_does_not_install_the_pinned_version() {
    const LAUNCHED: [&str; 2] = ["C04-claude", "C04-codex"];

    let Some(mise) = ClosedMise::new("doctor-c04-no-install") else {
        eprintln!("no mise, so the set that does not install the pinned version is not run");
        return;
    };
    let tree = DerivedTree::init(&mise, VERSION, &[], false);
    // A wrapper that records every call to mise (one line per call) and hands it to the real mise.
    let log = mise.scratch.path.join("mise-calls.log");
    let shim = mise.scratch.path.join("recording-shim");
    write_exec(
        &shim.join("mise"),
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> \"{}\"\nexec \"{}\" \"$@\"\n",
            log.display(),
            mise.mise.display()
        ),
    );
    let base_path = mise
        .env
        .iter()
        .find(|(key, _)| key == "PATH")
        .map(|(_, value)| value.clone())
        .expect("PATH");
    let path = format!("{}:{base_path}", shim.display());
    let run = || rows_of(&tree.run_env(None, &["doctor", "--local", "--json"], &[("PATH", path.as_str())]));
    let calls = || fs::read_to_string(&log).unwrap_or_default();
    // Passing example: the pinned version is installed, so the guard is launched and denies.
    let rows = run();
    for ident in LAUNCHED {
        assert_eq!(
            cells(&rows, ident),
            [PASS, PASS, PASS],
            "{ident}: {}",
            evidence(&rows, ident)
        );
        assert_eq!(evidence(&rows, ident)["probe"]["decision"], "deny", "{ident}");
    }
    // Failing example: the pinned version is not installed.
    fs::remove_dir_all(mise.scratch.path.join("mise/data/installs")).expect("installs");
    fs::write(&log, "").expect("empty the log");
    let first = run();
    for ident in LAUNCHED {
        assert_eq!(
            cells(&first, ident),
            [PASS, FAIL, UNCHECKED],
            "{ident}: {}",
            evidence(&first, ident)
        );
        assert_eq!(state(&first, ident), "defect", "{ident}");
        assert!(
            evidence(&first, ident).get("probe").is_none(),
            "{ident} launched the guard"
        );
        assert!(
            !cell(&first, ident, "remediation").contains("PreToolUse の matcher"),
            "{ident}: {}",
            cell(&first, ident, "remediation")
        );
    }
    // The wrapper is on the path doctor takes (if it recorded nothing, "no install call" would prove nothing).
    assert!(
        calls().lines().any(|line| line.starts_with("where")),
        "the wrapper was not called:\n{}",
        calls()
    );
    assert!(
        !calls().lines().any(|line| line.starts_with("install")),
        "mise install was called:\n{}",
        calls()
    );
    assert!(
        !mise.scratch.path.join("mise/data/installs").exists(),
        "the pinned version was installed"
    );
    let second = run();
    for ident in LAUNCHED {
        assert_eq!(cells(&second, ident), cells(&first, ident), "{ident}");
        assert_eq!(state(&second, ident), state(&first, ident), "{ident}");
    }
    assert!(
        !calls().lines().any(|line| line.starts_with("install")),
        "mise install was called on the second run:\n{}",
        calls()
    );
}

// For C04, in a clone whose pinned version delivers bootstrap under the previous name (v0.0.0 of VERSION is before
// v1.1.0), wiring that calls the previous name (.agents/harness/bin/harness) is read as a call to that version's
// bootstrap, and is verified by launching it. Failing example: in a clone whose pinned version is
// v1.1.0 or later, wiring with the previous name is not regarded as a call to bootstrap (the whole-path match
// stays).
#[test]
fn c04_reads_the_previous_name_only_before_the_rename() {
    let Some(mise) = ClosedMise::new("doctor-c04-previous") else {
        eprintln!("no mise, so the set of wiring under the previous names is not run");
        return;
    };
    let tree = DerivedTree::init(&mise, VERSION, &[], false);
    // Place a bootstrap under the previous name (since v1.3.0, init delivers nothing under the previous name).
    let bootstrap = fs::read_to_string(tree.root.join(".agents/harness/bin/bootstrap")).expect("bootstrap");
    write_executable(&tree.root, ".agents/harness/bin/harness", &bootstrap);
    for rel in [".claude/settings.json", ".agents/hooks.json"] {
        let body = fs::read_to_string(tree.root.join(rel)).expect("wiring");
        assert!(body.contains(".agents/harness/bin/bootstrap"), "{rel}: {body}");
        write(
            &tree.root,
            rel,
            &body.replace(".agents/harness/bin/bootstrap", ".agents/harness/bin/harness"),
        );
    }
    let rows = rows_of(&tree.run(None, &["doctor", "--json"]));
    for ident in ["C04-claude", "C04-codex"] {
        assert_eq!(
            cells(&rows, ident),
            [PASS, PASS, PASS],
            "{ident}: {}",
            evidence(&rows, ident)
        );
        assert_eq!(evidence(&rows, ident)["hooks"][0]["previousName"], true, "{ident}");
    }
    mise.install("v9.0.0");
    write(&tree.root, CONF_D, &format!("[tools]\n\"{TOOL}\" = \"v9.0.0\"\n"));
    let rows = rows_of(&tree.run(None, &["doctor", "--json"]));
    for ident in ["C04-claude", "C04-codex"] {
        assert_eq!(
            cell(&rows, ident, "installed"),
            FAIL,
            "{ident}: {}",
            evidence(&rows, ident)
        );
        assert!(
            evidence(&rows, ident)["hooks"][0].get("previousName").is_none(),
            "{ident}"
        );
    }
}

// A derived repository may have a PreToolUse block of its own whose matcher differs from the guard's. sync appends the guard's
// block after it, so the guard's block is not the first one. C04 finds the block by its hook, not by its position: with the
// derived repository's block first and the guard's block after it, both C04-claude and C04-codex are implemented, the
// derived repository's block stays, and a second sync does not change the file. Failing example (the pair): the same file
// with the derived repository's block only (no block of the guard) is still a defect.
#[test]
fn c04_finds_the_guard_block_after_a_block_of_the_derived_repository() {
    const OWN: &str = "\"$CLAUDE_PROJECT_DIR\"/.claude/hooks/own.sh";
    let Some(mise) = ClosedMise::new("doctor-c04-own-block") else {
        eprintln!("no mise, so the set next to the block of a derived repository is not run");
        return;
    };
    let tree = DerivedTree::init(&mise, VERSION, &[], false);
    write_executable(&tree.root, ".claude/hooks/own.sh", "#!/bin/sh\nexit 0\n");
    let own_block = serde_json::json!({"matcher": "Bash", "hooks": [{"type": "command", "command": OWN}]});
    let settings_with = |blocks: Vec<serde_json::Value>| {
        let mut data: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(tree.root.join(".claude/settings.json")).expect("wiring"))
                .expect("JSON");
        data["hooks"]["PreToolUse"] = serde_json::Value::Array(blocks);
        serde_json::to_string_pretty(&data).expect("JSON") + "\n"
    };
    let claude_cells = |tree: &DerivedTree| {
        let rows = rows_of(&tree.run(None, &["doctor", "--json"]));
        (cells(&rows, "C04-claude"), evidence(&rows, "C04-claude").to_string())
    };

    // The failing side: only the derived repository's block.
    write(
        &tree.root,
        ".claude/settings.json",
        &settings_with(vec![own_block.clone()]),
    );
    let (cells_without, shown) = claude_cells(&tree);
    assert_ne!(cells_without, [PASS, PASS, PASS], "{shown}");

    // The passing side: sync appends the guard's block after the derived repository's.
    let done = tree.run(None, &["sync"]);
    assert!(
        done.status.success(),
        "sync failed: {}{}",
        text(&done.stdout),
        text(&done.stderr)
    );
    let after: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(tree.root.join(".claude/settings.json")).expect("wiring"))
            .expect("JSON");
    let blocks = after["hooks"]["PreToolUse"].as_array().expect("PreToolUse");
    assert_eq!(blocks.len(), 2, "{after}");
    assert_eq!(
        blocks[0]["matcher"], "Bash",
        "the block of the derived repository stays first: {after}"
    );
    assert_eq!(blocks[0]["hooks"][0]["command"], OWN, "{after}");
    assert_eq!(
        blocks[1]["matcher"], "Bash|Write|Edit|MultiEdit|NotebookEdit",
        "{after}"
    );
    let (cells_with, shown) = claude_cells(&tree);
    assert_eq!(cells_with, [PASS, PASS, PASS], "{shown}");
    let rows = rows_of(&tree.run(None, &["doctor", "--json"]));
    assert_eq!(
        cells(&rows, "C04-codex"),
        [PASS, PASS, PASS],
        "{}",
        evidence(&rows, "C04-codex")
    );

    // A second sync does not change the file.
    let before = fs::read_to_string(tree.root.join(".claude/settings.json")).expect("wiring");
    let done = tree.run(None, &["sync"]);
    assert!(done.status.success(), "{}{}", text(&done.stdout), text(&done.stderr));
    assert_eq!(
        fs::read_to_string(tree.root.join(".claude/settings.json")).expect("wiring"),
        before
    );
}

/// Even for a child that ends without reading standard input (the target of the wiring's command), doctor does not end
/// silently by SIGPIPE; it prints the summary, and the result of that item is decided by the child's exit code and
/// output. Before the fix, when the child ended before the parent's write, it ended with 141 and
/// printed nothing (1 in 50 runs in a temporary clone). To check without depending on timing, it also checks that the
/// child's standard input is not a pipe (the parent writes nothing to the child).
#[test]
fn child_that_exits_without_reading_stdin() {
    let scratch = Scratch::new("doctor-sigpipe");
    let settings = fs::read_to_string(repo_root().join(".claude/settings.json")).expect("wiring");
    let fake =
        "#!/bin/sh\nif [ -p /dev/stdin ]; then echo pipe; else echo file; fi >> \"$HOME/stdin-kind.log\"\nexit 0\n";
    let root = harness_tree(
        &scratch,
        &[
            (".claude/settings.json", settings.as_str()),
            ("src/agents_harness/bin/bootstrap", fake),
        ],
    );
    // Rewrite the committed content in a child process and set execute permission (`write_exec` in common).
    write_exec(&root.join("src/agents_harness/bin/bootstrap"), fake);
    let done = run_isolated(&root, &["doctor", "--json"], &[]);
    assert!(
        text(&done.stderr).lines().any(|line| line.starts_with("項目 ")),
        "no summary was printed (exit code {:?}): {}",
        done.status.code(),
        text(&done.stderr)
    );
    let rows = rows_of(&done);
    assert_eq!(
        cells(&rows, "C04-claude"),
        [PASS, PASS, FAIL].map(String::from),
        "{}",
        rows["C04-claude"]
    );
    let kinds = fs::read_to_string(root.join("stdin-kind.log")).unwrap_or_default();
    assert!(
        !kinds.is_empty() && kinds.lines().all(|kind| kind == "file"),
        "the standard input of the child is still a pipe: {kinds:?}"
    );
}
