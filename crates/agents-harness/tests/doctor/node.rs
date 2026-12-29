//! C16 to C19 Node checkers (language guard), and the example that lists the conditions of C16 to C19 and T04 together
//! (the examples of T04 alone are in `t04`).

use super::support::*;
use crate::common::*;

#[test]
fn node_checks_follow_the_language_guard() {
    // In a clone without package.json, the 4 items are skipped (the language guard).
    let rows = node_rows(None);
    for item in NODE_ITEMS {
        assert_eq!(cells(&rows, item), [UNCHECKED, UNCHECKED, UNCHECKED], "{item}");
        assert_eq!(state(&rows, item), "skipped", "{item}");
    }
    // With package.json placed and checks written, it leaves skipped, and the checkers exist through bundling in the
    // executable (the derived clone's src/ is not looked at). A clone without node_modules does not run them: the installed cell is
    // `missing` (partial), the invocation is not checked (null), and the remediation is the install command. (The runs are in
    // the tests below.)
    let rows = node_rows(Some("[\"exports\", \"cycles\", \"mocks\", \"deps\"]"));
    for item in NODE_ITEMS {
        assert_eq!(state(&rows, item), "partial", "{item}: {}", evidence(&rows, item));
        assert_eq!(
            cells(&rows, item),
            [PASS, MISSING, UNCHECKED],
            "{item}: {}",
            evidence(&rows, item)
        );
        assert!(cell(&rows, item, "remediation").contains("install"), "{item}");
        assert!(
            evidence(&rows, item)["notCheckedHere"]["invocation"].is_string(),
            "{item}"
        );
        let script = evidence(&rows, item)["script"].as_str().unwrap_or("").to_string();
        assert!(
            script.contains("同梱") && !script.contains("src/agents_harness/"),
            "{item}: {script}"
        );
    }
    assert!(
        !rows.contains_key("T04"),
        "T04 was reported although there is no unknown name"
    );
    // `[node] checks` left empty is missing (nothing is set up), and a name that is not in a non-empty list is disabled
    // (a setting that does not run it); `[node] enabled = false` turns all 4 off (disabled).
    let rows = node_rows(Some("[]"));
    for item in NODE_ITEMS {
        assert_eq!(cells(&rows, item), [MISSING, MISSING, MISSING], "{item}");
        assert_eq!(state(&rows, item), "missing", "{item}");
    }
    let rows = node_rows(Some("[\"exports\"]"));
    assert_eq!(state(&rows, "C16"), "partial", "{}", evidence(&rows, "C16"));
    for item in ["C17", "C18", "C19"] {
        assert_eq!(cells(&rows, item), [UNCHECKED, UNCHECKED, UNCHECKED], "{item}");
        assert_eq!(state(&rows, item), "disabled", "{item}");
    }
    let scratch = Scratch::new("doctor-node-off");
    let rows = doctor(&git_tree(
        &scratch,
        &[
            ("README.md", "# probe\n"),
            ("package.json", "{\"name\": \"probe\", \"private\": true}\n"),
            (CONFIG, "[node]\nenabled = false\nchecks = [\"exports\"]\n"),
        ],
    ));
    for item in NODE_ITEMS {
        assert_eq!(state(&rows, item), "disabled", "{item}");
    }
}

// A check registered in `[node.commands]` is run by doctor, and the exit code decides the item (the registered name counts as listed even
// though `[node] checks` is empty): 0 is implemented, another code is a defect (the end of the output is in evidence and the remediation), and 127 is partial
// (the invocation is `missing`). Failing and passing examples of one clone: the same commands without `node_modules` are not run
// (partial; the installed cell is `missing`, the invocation is not checked, and the remediation is the install command).
#[test]
fn a_registered_check_is_judged_by_its_exit_code() {
    let config = "[node.commands]\n\
        exports = \"exit 0\"\n\
        cycles = \"echo 親子の循環 >&2; exit 1\"\n\
        mocks = \"exit 127\"\n\
        deps = \"echo ok; exit 0\"\n";
    let rows = node_rows_in(config, true, None);
    assert_eq!(cells(&rows, "C16"), [PASS, PASS, PASS]);
    assert_eq!(state(&rows, "C16"), "implemented", "{}", evidence(&rows, "C16"));
    assert_eq!(evidence(&rows, "C16")["command"], "exit 0");
    assert_eq!(evidence(&rows, "C16")["registered"], true);
    assert_eq!(evidence(&rows, "C16")["exitCode"], 0);
    // A registered command does not run the bundled checker, so evidence does not name one. A pair with the bundled run (the next test).
    for item in NODE_ITEMS {
        assert!(
            evidence(&rows, item).get("script").is_none(),
            "{item}: {}",
            evidence(&rows, item)
        );
        assert!(evidence(&rows, item).get("exists").is_none(), "{item}");
    }
    assert_eq!(cells(&rows, "C17"), [PASS, PASS, FAIL]);
    assert_eq!(state(&rows, "C17"), "defect");
    assert_eq!(evidence(&rows, "C17")["exitCode"], 1);
    assert_eq!(evidence(&rows, "C17")["output"], "親子の循環");
    assert!(cell(&rows, "C17", "remediation").contains("親子の循環"));
    assert_eq!(cells(&rows, "C18"), [PASS, PASS, MISSING]);
    assert_eq!(state(&rows, "C18"), "partial");
    assert_eq!(state(&rows, "C19"), "implemented");
    assert!(!rows.contains_key("T04"));
    // The same commands without node_modules are not run.
    let rows = node_rows_in(config, false, None);
    for item in NODE_ITEMS {
        assert_eq!(cells(&rows, item), [PASS, MISSING, UNCHECKED], "{item}");
        assert_eq!(state(&rows, item), "partial", "{item}");
        assert!(evidence(&rows, item).get("exitCode").is_none(), "{item}");
        assert!(cell(&rows, item, "remediation").contains("npm install"), "{item}");
    }
}

// A listed name that is not registered runs the bundled checker (`harness <name>`), judged the same way: a bun that exits with 0 makes the item
// implemented, and one that exits with 1 makes it a defect; without a bun in the PATH the checker exits with 127, which is partial. A pair on the same clone,
// with `deps` (it does not need typescript).
#[test]
fn a_listed_check_that_is_not_registered_runs_the_bundled_checker() {
    let config = "[node]\nchecks = [\"deps\"]\n";
    let scratch = Scratch::new("doctor-node-fake-bun");
    let fake = |exit: &str| {
        let dir = scratch.path.join(format!("bun-{exit}"));
        std::fs::create_dir_all(&dir).unwrap();
        write_exec(&dir.join("bun"), &format!("#!/bin/sh\nexit {exit}\n"));
        dir
    };
    let rows = node_rows_in(config, true, Some(&fake("0")));
    assert_eq!(cells(&rows, "C19"), [PASS, PASS, PASS], "{}", evidence(&rows, "C19"));
    assert_eq!(state(&rows, "C19"), "implemented");
    assert_eq!(evidence(&rows, "C19")["command"], "harness deps");
    assert_eq!(evidence(&rows, "C19")["registered"], false);
    let script = evidence(&rows, "C19")["script"].as_str().unwrap_or("").to_string();
    assert!(
        script.contains("同梱") && evidence(&rows, "C19")["exists"] == true,
        "{script}"
    );
    let rows = node_rows_in(config, true, Some(&fake("1")));
    assert_eq!(state(&rows, "C19"), "defect", "{}", evidence(&rows, "C19"));
    let rows = node_rows_in(config, true, None);
    assert_eq!(cells(&rows, "C19"), [PASS, PASS, MISSING], "{}", evidence(&rows, "C19"));
    assert_eq!(state(&rows, "C19"), "partial");
    assert!(cell(&rows, "C19", "remediation").contains("bun"));
    // Names that are neither listed nor registered are not run while others are (disabled).
    for item in ["C16", "C17", "C18"] {
        assert_eq!(state(&rows, item), "disabled", "{item}");
    }
}

// C16 to C19 declare 3 conditions that a clone with all four registered, `node_modules` and a passing command has in every row (`listed`,
// `node_modules.present`, `exit.zero`), and the document lists the same ones. `checker.file` is there only for a checker that runs the
// bundled one (a registered command never looks at it): a pair on the same clone with the fake bun of `deps`. Failing examples, one
// condition each on the same clone: a command that exits with 1 fails only `exit.zero` (the reason is the exit code), 127 is `missing`,
// a clone without `node_modules` is `missing` for `node_modules.present` and does not check `exit.zero`, and an empty `[node] checks` makes the 3
// conditions `missing`. A name that the setting does not list has no condition (the row is `disabled`).
#[test]
fn node_checks_list_the_conditions_of_their_cells() {
    let all = |code: &str| {
        format!("[node.commands]\nexports = \"{code}\"\ncycles = \"{code}\"\nmocks = \"{code}\"\ndeps = \"{code}\"\n")
    };
    let rows = node_rows_in(&all("exit 0"), true, None);
    for item in NODE_ITEMS {
        assert_eq!(
            conditions_of(&rows, item),
            [
                ("configured".to_string(), "listed".to_string(), PASS.to_string()),
                (
                    "installed".to_string(),
                    "node_modules.present".to_string(),
                    PASS.to_string()
                ),
                ("invocation".to_string(), "exit.zero".to_string(), PASS.to_string()),
            ],
            "{item}"
        );
        assert_listed_conditions(item, &rows, None);
        assert_eq!(cells(&rows, item), [PASS, PASS, PASS], "{item}");
    }
    // A command that exits with 1: only `exit.zero` fails, and its reason is the exit code.
    let rows = node_rows_in(
        "[node.commands]\nexports = \"exit 0\"\ncycles = \"exit 1\"\nmocks = \"exit 127\"\ndeps = \"exit 0\"\n",
        true,
        None,
    );
    let (result, reason) = condition(&rows, "C17", "exit.zero").unwrap();
    assert_eq!((result.as_str(), reason.as_str()), (FAIL, "exit 1"));
    assert_eq!(condition(&rows, "C17", "listed").unwrap().0, PASS);
    assert_eq!(condition(&rows, "C17", "node_modules.present").unwrap().0, PASS);
    assert_eq!(cells(&rows, "C17"), [PASS, PASS, FAIL]);
    let (result, reason) = condition(&rows, "C18", "exit.zero").unwrap();
    assert_eq!(result, MISSING);
    assert!(
        reason.contains("exit 127") && reason.contains("終了コード 127"),
        "{reason}"
    );
    assert_eq!(cells(&rows, "C18"), [PASS, PASS, MISSING]);
    assert_eq!(condition(&rows, "C16", "exit.zero").unwrap().0, PASS);
    // No `node_modules`: it is `missing`, and the command is not run, so `exit.zero` is not checked (null) with the reason.
    let rows = node_rows_in(&all("exit 0"), false, None);
    for item in NODE_ITEMS {
        let (result, reason) = condition(&rows, item, "node_modules.present").unwrap();
        assert_eq!(result, MISSING, "{item}");
        assert!(reason.contains("node_modules"), "{item}: {reason}");
        let (result, reason) = condition(&rows, item, "exit.zero").unwrap();
        assert_eq!(result, UNCHECKED, "{item}");
        assert!(reason.contains("node_modules"), "{item}: {reason}");
        assert_eq!(cells(&rows, item), [PASS, MISSING, UNCHECKED], "{item}");
    }
    // An empty list: nothing is set up, so the 3 conditions are `missing` and no checker is looked at (no `checker.file`).
    let rows = node_rows(Some("[]"));
    for item in NODE_ITEMS {
        let want: Vec<(String, String, String)> = [
            ("configured", "listed"),
            ("installed", "node_modules.present"),
            ("invocation", "exit.zero"),
        ]
        .iter()
        .map(|(cell, id)| (cell.to_string(), id.to_string(), MISSING.to_string()))
        .collect();
        assert_eq!(conditions_of(&rows, item), want, "{item}");
        assert_eq!(cells(&rows, item), [MISSING, MISSING, MISSING], "{item}");
    }
    // A name the list does not have is `disabled` and has no condition; the one it lists has.
    let rows = node_rows(Some("[\"exports\"]"));
    assert!(conditions_of(&rows, "C17").is_empty());
    assert!(!conditions_of(&rows, "C16").is_empty());
}

// `checker.file` comes out only for a checker that runs the bundled one (the setting decides it): with the fake bun that exits with 0,
// `deps` listed in `[node] checks` has it, as the first condition of the installed cell, and a registered `deps` does not.
#[test]
fn a_bundled_checker_has_the_condition_of_its_file_and_a_registered_command_does_not() {
    let scratch = Scratch::new("doctor-node-cond-bundled");
    let dir = scratch.path.join("bun-0");
    std::fs::create_dir_all(&dir).unwrap();
    write_exec(&dir.join("bun"), "#!/bin/sh\nexit 0\n");
    let rows = node_rows_in("[node]\nchecks = [\"deps\"]\n", true, Some(&dir));
    let ids: Vec<String> = conditions_of(&rows, "C19").into_iter().map(|(_, id, _)| id).collect();
    assert_eq!(ids, ["listed", "checker.file", "node_modules.present", "exit.zero"]);
    assert_eq!(condition(&rows, "C19", "checker.file").unwrap().0, PASS);
    assert_listed_conditions("C19", &rows, None);
    let rows = node_rows_in("[node.commands]\ndeps = \"exit 0\"\n", true, None);
    assert!(condition(&rows, "C19", "checker.file").is_none());
}

// `-v` lists the conditions of C16 to C19 and T04 in the display language, with the mark of the result: a command that exits with 1
// (`✗`), one that exits with 0 (`✓`), a clone without `node_modules` (`○` and `—`); the same lines are English with `en`.
#[test]
fn verbose_shows_the_conditions_of_the_node_checks_in_the_display_language() {
    let scratch = Scratch::new("doctor-node-verbose");
    let root = git_tree(
        &scratch,
        &[
            ("README.md", "# probe\n"),
            ("package.json", "{\"name\": \"probe\", \"private\": true}\n"),
            (
                CONFIG,
                "[node]\nchecks = [\"exprots\"]\n[node.commands]\nexports = \"exit 0\"\ncycles = \"exit 1\"\n",
            ),
        ],
    );
    std::fs::create_dir_all(root.join("node_modules")).unwrap();
    let run =
        |lang: &str| text(&run_isolated(&root, &["doctor", "-v", "--local"], &[(LANG_ENV, lang.to_string())]).stdout);
    let ja = run("ja");
    for line in [
        "✓ このチェッカーの名前が [node] checks にあるか、[node.commands] にコマンドがある",
        "✓ clone に node_modules がある",
        "✓ [node.commands] のコマンド（無ければ同梱のチェッカー）を実行すると、終了コード 0 で終わる",
        "✗ [node.commands] のコマンド（無ければ同梱のチェッカー）を実行すると、終了コード 0 で終わる（標準入力を閉じ、GIT_* を渡さない）: exit 1",
        "✗ [node] checks に書いた名前が、すべて同梱のチェッカーの名前",
    ] {
        assert!(ja.contains(line), "{line}\n{ja}");
    }
    let en = run("en");
    for line in [
        "✓ the name of this checker is in [node] checks, or [node.commands] has a command for it",
        "✓ the clone has node_modules",
        "✓ running the command in [node.commands] (or the bundled checker when there is none) ends with exit code 0",
        "✗ running the command in [node.commands] (or the bundled checker when there is none) ends with exit code 0 (standard input is closed and GIT_* is not passed): exit 1",
        "✗ every name in [node] checks is the name of a bundled checker",
    ] {
        assert!(en.contains(line), "{line}\n{en}");
    }
    assert!(!en.contains("にあるか、"), "{en}");
    let bare = Scratch::new("doctor-node-verbose-bare");
    let root = git_tree(
        &bare,
        &[
            ("README.md", "# probe\n"),
            ("package.json", "{\"name\": \"probe\", \"private\": true}\n"),
            (CONFIG, "[node.commands]\nexports = \"exit 0\"\n"),
        ],
    );
    let ja = text(&run_isolated(&root, &["doctor", "-v", "--local"], &[(LANG_ENV, "ja".to_string())]).stdout);
    for line in [
        "○ clone に node_modules がある（依存パッケージをインストールしてある。[node.commands] のコマンドを実行するときも必要）: node_modules が無い（依存パッケージをインストールしていない）",
        "— [node.commands] のコマンド（無ければ同梱のチェッカー）を実行すると、終了コード 0 で終わる（標準入力を閉じ、GIT_* を渡さない）: node_modules が無いので、実行していない",
    ] {
        assert!(ja.contains(line), "{line}\n{ja}");
    }
}
