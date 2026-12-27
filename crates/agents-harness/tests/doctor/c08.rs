//! C08 The formatter resolves and is wired.

use std::fs;
use std::path::PathBuf;

use super::support::*;
use crate::common::*;
use serde_json::Value;

/// The settings of Claude with or without `hook post-format` in PostToolUse (C08 reads the wiring from it).
fn c08_settings(post_format: bool) -> String {
    let mut hooks = serde_json::json!({
        "PreToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": "bootstrap hook guard"}]}],
    });
    if post_format {
        hooks["PostToolUse"] = serde_json::json!([{"matcher": "Edit", "hooks": [{"type": "command", "command": "bootstrap hook post-format"}]}]);
    }
    serde_json::json!({ "hooks": hooks }).to_string()
}

/// A stand-in for mise: `mise ls --current --json` prints `ls.json` next to it, and `mise exec <options> -- <command>`
/// runs the command after `--` (`sh` through `/bin/sh`, because the PATH of the test has no sh). It records the
/// environment that decides whether mise may install.
const FAKE_MISE: &str = "#!/bin/sh\n\
if [ \"$1\" = ls ]; then read -r line < \"${0%/*}/ls.json\"; echo \"$line\"; exit 0; fi\n\
echo \"$MISE_EXEC_AUTO_INSTALL $MISE_NOT_FOUND_AUTO_INSTALL $*\" >> \"${0%/*}/mise.log\"\n\
shift\n\
while [ \"$#\" -gt 0 ] && [ \"$1\" != \"--\" ]; do shift; done\n\
shift\n\
if [ \"$1\" = sh ]; then shift; exec /bin/sh \"$@\"; fi\n\
exec \"$@\"\n";

/// A formatter that leaves a mark when it is started (doctor must never start it: it would rewrite real files).
const MARKING_FORMATTER: &str = "#!/bin/sh\necho > \"${0%/*}/started\"\n";

/// What `mise ls --current --json` says when a tool is declared and not installed (the version is not installed).
const LS_PRETTIER_MISSING: &str = "{\"npm:prettier\":[{\"requested_version\":\"3.0.0\",\"installed\":false}]}";

/// The same with the tool installed.
const LS_PRETTIER_INSTALLED: &str = "{\"npm:prettier\":[{\"requested_version\":\"3.0.0\",\"installed\":true}]}";

/// The same with the tool declared and no entry in the list.
const LS_PRETTIER_NO_ENTRY: &str = "{\"npm:prettier\":[]}";

/// The same with two entries (two requested versions), the second not installed.
const LS_PRETTIER_SECOND_MISSING: &str = "{\"npm:prettier\":[{\"requested_version\":\"3.0.0\",\"installed\":true},{\"requested_version\":\"4.0.0\",\"installed\":false}]}";

/// What a C08 run is given: the command of `[advisory.format]`, the settings of Claude (None: no file), and what is put in
/// the `bin` directory at the head of PATH.
struct C08<'a> {
    command: &'a str,
    settings: Option<String>,
    /// A stand-in mise with this `ls.json` (None: no mise on PATH).
    mise: Option<&'a str>,
    /// Executables put in `bin` (a formatter that leaves a mark when started).
    tools: &'a [&'a str],
    /// Executables put in `bin/shims`, which is also on PATH (the shims of mise exist whether or not the tool is installed).
    shims: &'a [&'a str],
}

/// What a C08 run left: the rows, the `bin` directory, and the scratch directory (kept so that `bin` stays until the value is dropped).
struct C08Run {
    rows: Rows,
    bin: PathBuf,
    scratch: Scratch,
}

impl C08<'_> {
    fn run(&self, label: &str) -> C08Run {
        let scratch = Scratch::new(label);
        let config = format!(
            "[advisory.format]\ncommand = {}\nextensions = [\".txt\"]\n",
            self.command
        );
        let mut files = vec![(CONFIG, config)];
        if let Some(settings) = &self.settings {
            files.push((".claude/settings.json", settings.clone()));
        }
        let files: Vec<(&str, &str)> = files.iter().map(|(rel, body)| (*rel, body.as_str())).collect();
        let root = git_tree(&scratch, &files);
        let bin = scratch.path.join("bin");
        fs::create_dir_all(&bin).expect("bin");
        if let Some(ls) = self.mise {
            write_executable(&bin, "mise", FAKE_MISE);
            write(&bin, "ls.json", ls);
        }
        for tool in self.tools {
            write_executable(&bin, tool, MARKING_FORMATTER);
        }
        for shim in self.shims {
            write_executable(&bin, &format!("shims/{shim}"), MARKING_FORMATTER);
        }
        let path = format!(
            "{}:{}:{}",
            bin.display(),
            bin.join("shims").display(),
            bare_path(&scratch.path)
        );
        let rows = rows_of(&run_isolated(
            &root,
            &["doctor", "--json"],
            &[("PATH", path), ("HOME", scratch.path.display().to_string())],
        ));
        C08Run { rows, bin, scratch }
    }
}

#[test]
fn c08_lists_the_conditions_of_its_cells() {
    // Passing example: a wired clone with the formatter lists every condition as passing, except that the formatter is never started
    // (the reason is shown, as ever), and the document lists the same ones. Failing examples, each dropping one condition: an unwired
    // clone fails only the wiring; a formatter that is not installed is missing with the tool as the reason; an unreadable settings
    // file fails the reading and leaves the wiring not checked; a formatter behind a mise that is not there is missing with that
    // reason; an unset `[advisory.format]` is missing in every cell, for the reason that it is empty.
    let wired = || Some(c08_settings(true));
    let case = |command, mise, tools| C08 {
        command,
        settings: wired(),
        mise,
        tools,
        shims: &[],
    };
    let results = |rows: &Rows| -> Vec<(String, String, String)> { conditions_of(rows, "C08") };
    let C08Run { rows, .. } = case("[\"/bin/sh\"]", None, &[]).run("doctor-c08-conds");
    assert_eq!(
        results(&rows),
        [
            ("configured", "format.configured", PASS),
            ("configured", "settings.readable", PASS),
            ("configured", "wiring.post_format", PASS),
            ("installed", "formatter.exists", PASS),
            ("invocation", "formatter.started", "null"),
        ]
        .map(|(c, id, r)| (c.to_string(), id.to_string(), r.to_string()))
    );
    assert!(
        condition(&rows, "C08", "formatter.started")
            .unwrap()
            .1
            .contains("doctor は起動しない")
    );
    assert_listed_conditions("C08", &rows, None);

    let unwired = C08 {
        settings: Some(c08_settings(false)),
        ..case("[\"/bin/sh\"]", None, &[])
    };
    let C08Run { rows, .. } = unwired.run("doctor-c08-conds-unwired");
    assert_eq!(condition(&rows, "C08", "wiring.post_format").unwrap().0, FAIL);
    assert_eq!(condition(&rows, "C08", "settings.readable").unwrap().0, PASS);
    assert_eq!(condition(&rows, "C08", "formatter.exists").unwrap().0, PASS);
    assert_eq!(cells(&rows, "C08"), [FAIL, PASS, UNCHECKED]);

    let prettier = "[\"prettier\", \"--write\"]";
    let C08Run { rows, .. } = case(prettier, Some(LS_PRETTIER_MISSING), &[]).run("doctor-c08-conds-declared");
    let (result, reason) = condition(&rows, "C08", "formatter.exists").unwrap();
    assert_eq!(result, MISSING);
    assert!(reason.contains("prettier"), "{reason}");
    assert_eq!(condition(&rows, "C08", "wiring.post_format").unwrap().0, PASS);

    let through = "[\"mise\", \"exec\", \"--\", \"fmt-tool\", \"--write\", \"--\"]";
    let C08Run { rows, .. } = case(through, None, &["fmt-tool"]).run("doctor-c08-conds-no-mise");
    let (result, reason) = condition(&rows, "C08", "formatter.exists").unwrap();
    assert_eq!(result, MISSING);
    assert!(reason.contains("mise が見つからない"), "{reason}");

    let broken = "[\"mise\", \"exec\", \"--\", \"no-such-formatter\", \"--write\", \"--\"]";
    let C08Run { rows, .. } = case(broken, Some(LS_PRETTIER_INSTALLED), &[]).run("doctor-c08-conds-broken");
    let (result, reason) = condition(&rows, "C08", "formatter.exists").unwrap();
    assert_eq!(result, FAIL);
    assert!(reason.contains("no-such-formatter"), "{reason}");

    let unreadable = C08 {
        settings: Some("{ not json".to_string()),
        ..case("[\"/bin/sh\"]", None, &[])
    };
    let C08Run { rows, .. } = unreadable.run("doctor-c08-conds-unreadable");
    assert_eq!(condition(&rows, "C08", "settings.readable").unwrap().0, FAIL);
    assert_eq!(condition(&rows, "C08", "wiring.post_format").unwrap().0, "null");
    assert_eq!(cells(&rows, "C08"), [FAIL, PASS, UNCHECKED]);

    let rows = templated_rows("doctor-c08-conds-empty", &[], |body| body);
    assert_eq!(cells(&rows, "C08"), [MISSING, MISSING, MISSING]);
    let ids: Vec<String> = results(&rows).into_iter().map(|(_, id, _)| id).collect();
    assert_eq!(ids, ["format.configured", "formatter.exists", "formatter.started"]);
    assert!(results(&rows).iter().all(|(_, _, result)| result == MISSING));
    assert!(
        condition(&rows, "C08", "format.configured")
            .unwrap()
            .1
            .contains("FORMAT_COMMAND か FORMAT_EXTENSIONS が空")
    );
}

/// The formatter that C08 runs against: wired in the settings of Claude, with `command`, the stand-in mise, and the
/// executables put in `bin` and `bin/shims`.
fn wired_c08<'a>(command: &'a str, mise: Option<&'a str>, tools: &'a [&'a str], shims: &'a [&'a str]) -> C08<'a> {
    C08 {
        command,
        settings: Some(c08_settings(true)),
        mise,
        tools,
        shims,
    }
}

/// A command through `mise exec --` whose tool nothing declares.
const THROUGH_MISE_BROKEN: &str = "[\"mise\", \"exec\", \"--\", \"no-such-formatter\", \"--write\", \"--\"]";

/// The formatter exists and is wired: the pair of the failing examples below.
fn assert_c08_passes_when_wired_and_present() {
    let case = wired_c08;
    // Passing example: wired, and the formatter exists. The third cell is not checked (null; doctor does not start it), by
    // design: the reason is in `notCheckedHere`, and there is no next step (in particular, no "edit a file and see it
    // formatted"). The item is implemented, because the cell is left out of the state. T03 accepts the cell because of that
    // reason.
    let C08Run { rows, .. } = case("[\"/bin/sh\"]", None, &[], &[]).run("doctor-c08-pass");
    assert_eq!(
        cells(&rows, "C08"),
        [PASS, PASS, UNCHECKED],
        "{}",
        evidence(&rows, "C08")
    );
    assert_eq!(state(&rows, "C08"), "implemented");
    assert_eq!(evidence(&rows, "C08")["wired"], true);
    assert_eq!(cell(&rows, "C08", "remediation"), "", "{}", evidence(&rows, "C08"));
    let reason = evidence(&rows, "C08")["notCheckedHere"]["invocation"]
        .as_str()
        .expect("reason why invocation is not checked")
        .to_string();
    assert!(
        reason.contains("C09") && !reason.contains("編集して確認する"),
        "{reason}"
    );
    let t03 = evidence(&rows, "T03");
    assert!(
        !t03["uncheckedWithoutReason"]
            .as_array()
            .expect("uncheckedWithoutReason")
            .iter()
            .any(|cell| cell == "C08/invocation"),
        "{t03}"
    );
}

fn assert_c08_fails_for_a_missing_tool_in_the_repository() {
    let case = wired_c08;
    // Failing example: it points to a tool inside the repository, but the tool does not exist.
    let C08Run { rows, .. } = case("[\"./no-such-formatter\"]", None, &[], &[]).run("doctor-c08-fail");
    assert_eq!(cells(&rows, "C08"), [PASS, FAIL, UNCHECKED]);
    assert_eq!(state(&rows, "C08"), "defect");
}

fn assert_c08_bare_names_on_path() {
    let case = wired_c08;
    // A bare name on PATH (a form that does not go through a launcher). Passing example: it is there, and not started.
    let bare = "[\"fmt-tool\", \"--write\"]";
    let C08Run {
        rows,
        bin,
        scratch: _keep,
    } = case(bare, None, &["fmt-tool"], &[]).run("doctor-c08-bare");
    assert_eq!(
        cells(&rows, "C08"),
        [PASS, PASS, UNCHECKED],
        "{}",
        evidence(&rows, "C08")
    );
    assert!(!bin.join("started").exists(), "the formatter must not be launched");
    // A bare name that is not on PATH cannot be told from a name that is not installed, so the installed cell is missing
    // (not fail): the item is partial, and the fix names both causes with what to do for each (install it, or fix the spelling)
    // and does not ask the reader to check.
    let C08Run { rows, .. } = case(bare, None, &[], &[]).run("doctor-c08-bare-missing");
    assert_eq!(cells(&rows, "C08"), [PASS, MISSING, UNCHECKED]);
    assert_eq!(state(&rows, "C08"), "partial");
    let fix = cell(&rows, "C08", "remediation");
    assert!(
        fix.contains("PATH") && fix.contains("mise install") && fix.contains("綴りの誤りなら"),
        "{fix}"
    );
    assert!(!fix.contains("確認する"), "{fix}");
    assert!(!cell(&rows, "C08", "remediation").contains("編集"));
    // A declared tool that is not installed is named, with how to install it.
    let prettier = "[\"prettier\", \"--write\"]";
    let C08Run { rows, .. } = case(prettier, Some(LS_PRETTIER_MISSING), &[], &[]).run("doctor-c08-bare-declared");
    assert_eq!(cells(&rows, "C08"), [PASS, MISSING, UNCHECKED]);
    assert!(
        cell(&rows, "C08", "remediation").contains("mise install"),
        "{} {}",
        cell(&rows, "C08", "remediation"),
        evidence(&rows, "C08")
    );
    // The shim of mise is not a finding: it is there whether or not the declared version is installed. The result is the
    // same with and without the shim on PATH.
    let C08Run { rows, .. } = case(prettier, Some(LS_PRETTIER_MISSING), &[], &["prettier"]).run("doctor-c08-bare-shim");
    assert_eq!(
        cells(&rows, "C08"),
        [PASS, MISSING, UNCHECKED],
        "{}",
        evidence(&rows, "C08")
    );
    assert!(evidence(&rows, "C08")["formatter"]["shim"].is_string());
    assert!(cell(&rows, "C08", "remediation").contains("mise install"));
}

fn assert_c08_through_mise_exec() {
    let case = wired_c08;
    // Through `mise exec --`: the tool after `--` is looked for. Passing example: it exists; mise may not install
    // anything and the formatter is not started.
    let through = "[\"mise\", \"exec\", \"--\", \"fmt-tool\", \"--write\", \"--\"]";
    let C08Run {
        rows,
        bin,
        scratch: _keep,
    } = case(through, Some("{}"), &["fmt-tool"], &[]).run("doctor-c08-mise");
    assert_eq!(
        cells(&rows, "C08"),
        [PASS, PASS, UNCHECKED],
        "{}",
        evidence(&rows, "C08")
    );
    assert!(!bin.join("started").exists(), "the formatter must not be launched");
    let log = fs::read_to_string(bin.join("mise.log")).expect("log of mise calls");
    // Other items that run in parallel may also call mise (the log is shared), so the line is looked for, not the head.
    assert!(log.lines().any(|line| line.starts_with("0 0 exec -- sh -c")), "{log}");
    // Failing example: mise is there, and nothing declares the tool while every declared tool is installed (the shape of
    // the report: the name is broken). The fix says to correct the spelling or declare it.
    let broken = THROUGH_MISE_BROKEN;
    let C08Run { rows, .. } = case(broken, Some(LS_PRETTIER_INSTALLED), &[], &[]).run("doctor-c08-mise-missing");
    assert_eq!(
        cells(&rows, "C08"),
        [PASS, FAIL, UNCHECKED],
        "{}",
        evidence(&rows, "C08")
    );
    assert!(cell(&rows, "C08", "remediation").contains("no-such-formatter"));
    // Passing-side example of the same: the tool is declared and not installed, which is the state of a machine that has
    // not run `mise install`: missing with how to install it (the item is partial), not fail. This is the form that was
    // wrong before.
    let declared = "[\"mise\", \"exec\", \"--\", \"prettier\", \"--write\", \"--\"]";
    let C08Run { rows, .. } = case(declared, Some(LS_PRETTIER_MISSING), &[], &[]).run("doctor-c08-mise-declared");
    assert_eq!(
        cells(&rows, "C08"),
        [PASS, MISSING, UNCHECKED],
        "{}",
        evidence(&rows, "C08")
    );
    assert!(cell(&rows, "C08", "remediation").contains("mise install"));
    // The same machine with the shim of mise on PATH: the probe finds the shim, and the result must not change.
    let C08Run { rows, .. } = case(declared, Some(LS_PRETTIER_MISSING), &[], &["prettier"]).run("doctor-c08-mise-shim");
    assert_eq!(
        cells(&rows, "C08"),
        [PASS, MISSING, UNCHECKED],
        "{}",
        evidence(&rows, "C08")
    );
    assert!(evidence(&rows, "C08")["formatter"]["shim"].is_string());
    // What counts as installed is the same as C31: the tool has an entry and every entry is installed. Passing example (the
    // declaration is broken, since mise says it is installed and the probe still finds nothing): fail. Failing examples (the
    // pair): a tool with no entry, and one with a second entry that is not installed, are not installed: missing.
    let C08Run { rows, .. } = case(declared, Some(LS_PRETTIER_INSTALLED), &[], &[]).run("doctor-c08-entries-all");
    assert_eq!(
        cells(&rows, "C08"),
        [PASS, FAIL, UNCHECKED],
        "{}",
        evidence(&rows, "C08")
    );
    for (label, ls) in [
        ("no-entry", LS_PRETTIER_NO_ENTRY),
        ("second-not-installed", LS_PRETTIER_SECOND_MISSING),
    ] {
        let C08Run { rows, .. } = case(declared, Some(ls), &[], &[]).run(&format!("doctor-c08-entries-{label}"));
        assert_eq!(cells(&rows, "C08"), [PASS, MISSING, UNCHECKED], "{label}");
        assert!(cell(&rows, "C08", "remediation").contains("mise install"), "{label}");
    }
    // A name that matches no declared tool, while a declared tool is not installed, cannot be proved a broken declaration
    // (the name of a tool and of its executable can differ): missing. The fail needs every declared tool installed.
    let C08Run { rows, .. } = case(broken, Some(LS_PRETTIER_MISSING), &[], &[]).run("doctor-c08-mise-unclear");
    assert_eq!(cells(&rows, "C08"), [PASS, MISSING, UNCHECKED]);
    // Without mise on PATH the tool behind it cannot be looked for: missing with the reason (C31 checks mise), not fail.
    let C08Run { rows, .. } = case(through, None, &["fmt-tool"], &[]).run("doctor-c08-no-mise");
    assert_eq!(cells(&rows, "C08"), [PASS, MISSING, UNCHECKED]);
    assert!(cell(&rows, "C08", "remediation").contains("C31"));
}

fn assert_c08_wiring() {
    let case = wired_c08;
    let broken = THROUGH_MISE_BROKEN;
    // The wiring. Failing example: PostToolUse has no post-format (the formatter exists, so only the first cell fails),
    // and the fix says how. Also failing: no settings file at all (Codex has no wiring of post-format).
    let unwired = C08 {
        settings: Some(c08_settings(false)),
        ..case("[\"/bin/sh\"]", None, &[], &[])
    };
    let C08Run { rows, .. } = unwired.run("doctor-c08-unwired");
    assert_eq!(cells(&rows, "C08"), [FAIL, PASS, UNCHECKED]);
    assert_eq!(evidence(&rows, "C08")["wired"], false);
    assert!(cell(&rows, "C08", "remediation").contains("hook post-format"));
    let none = C08 {
        settings: None,
        ..case("[\"/bin/sh\"]", None, &[], &[])
    };
    let C08Run { rows, .. } = none.run("doctor-c08-no-settings");
    assert_eq!(cells(&rows, "C08"), [FAIL, PASS, UNCHECKED]);
    assert!(evidence(&rows, "C08").get("error").is_some());
    // Both broken at once report both fixes.
    let both = C08 {
        settings: Some(c08_settings(false)),
        ..case(broken, Some("{}"), &[], &[])
    };
    let C08Run { rows, .. } = both.run("doctor-c08-both");
    assert_eq!(cells(&rows, "C08"), [FAIL, FAIL, UNCHECKED]);
    let fix = cell(&rows, "C08", "remediation");
    assert!(
        fix.contains("hook post-format") && fix.contains("no-such-formatter"),
        "{fix}"
    );
}

fn assert_c08_without_formatting_settings_is_missing() {
    // Without formatting settings nothing is set up: missing in every cell, with how to fill it in.
    let scratch = Scratch::new("doctor-c08-empty");
    let rows = doctor(&git_tree(
        &scratch,
        &[(CONFIG, ""), (".claude/settings.json", &c08_settings(false))],
    ));
    assert_eq!(cells(&rows, "C08"), [MISSING, MISSING, MISSING]);
    assert_eq!(state(&rows, "C08"), "missing");
}

#[test]
fn c08_formatter_must_resolve_and_be_wired() {
    assert_c08_passes_when_wired_and_present();
    assert_c08_fails_for_a_missing_tool_in_the_repository();
    assert_c08_bare_names_on_path();
    assert_c08_through_mise_exec();
    assert_c08_wiring();
    assert_c08_without_formatting_settings_is_missing();
}

/// The settings of `CleanTree` with the formatting set to `command` (a TOML array).
fn with_formatter(command: &str) -> String {
    format!("{CLEAN_CONFIG}\n[advisory.format]\ncommand = {command}\nextensions = [\".txt\"]\n")
}

// C08, the form of the check in the decision on its invocation: a clone that nobody touched is implemented and exits 0; breaking the name of
// the formatter does not stay implemented and exits 1 (a path in the repository that is not there is a defect, and a bare
// name that is neither on PATH nor declared is partial: a misspelling cannot be told from a tool that is not installed);
// removing the PostToolUse wiring is a defect (the configured cell) and exits 1. Each case is the only failing item.
#[test]
fn c08_three_forms_untouched_formatter_broken_and_wiring_removed() {
    let Some(mise) = ClosedMise::new("doctor-c08-forms") else {
        eprintln!("no mise, so the three forms of C08 are not run");
        return;
    };
    let clean = CleanTree::new(&mise, &with_formatter("[\"/bin/sh\"]"));
    // 1. Untouched: configured and installed pass, and the invocation cell is not checked by design.
    let (rows, code) = clean.rows();
    assert_eq!(
        cells(&rows, "C08"),
        [PASS, PASS, UNCHECKED],
        "{}",
        evidence(&rows, "C08")
    );
    assert_eq!(state(&rows, "C08"), "implemented");
    assert!(evidence(&rows, "C08")["notCheckedHere"]["invocation"].is_string());
    assert_eq!(failing_items(&rows), Vec::<String>::new());
    assert_eq!(code, 0);
    // 2. The name of the formatter is broken: a path in the repository that is not there.
    clean.settings(&with_formatter("[\"./no-such-formatter\"]"));
    let (rows, code) = clean.rows();
    assert_eq!(
        cells(&rows, "C08"),
        [PASS, FAIL, UNCHECKED],
        "{}",
        evidence(&rows, "C08")
    );
    assert_eq!(state(&rows, "C08"), "defect");
    assert_eq!(failing_items(&rows), ["C08"]);
    assert_eq!(code, 1);
    // 2'. The same with a bare name that is on no PATH and in no declaration: it is partial, and the exit code is 1 too.
    clean.settings(&with_formatter("[\"no-such-formatter\", \"--write\"]"));
    let (rows, code) = clean.rows();
    assert_eq!(
        cells(&rows, "C08"),
        [PASS, MISSING, UNCHECKED],
        "{}",
        evidence(&rows, "C08")
    );
    assert_eq!(state(&rows, "C08"), "partial");
    assert_eq!(failing_items(&rows), ["C08"]);
    assert_eq!(code, 1);
    // 3. The PostToolUse wiring is removed: the configured cell fails, and the formatter that exists does not hide it.
    clean.settings(&with_formatter("[\"/bin/sh\"]"));
    let path = clean.tree.root.join(".claude/settings.json");
    let mut settings: Value = serde_json::from_str(&fs::read_to_string(&path).expect("settings.json")).expect("JSON");
    let wired = settings["hooks"]["PostToolUse"].clone();
    assert!(wired.to_string().contains("post-format"), "no wiring: {wired}");
    settings["hooks"]["PostToolUse"] = serde_json::json!([]);
    fs::write(&path, settings.to_string()).expect("cannot write settings.json");
    let (rows, code) = clean.rows();
    assert_eq!(
        cells(&rows, "C08"),
        [FAIL, PASS, UNCHECKED],
        "{}",
        evidence(&rows, "C08")
    );
    assert_eq!(evidence(&rows, "C08")["wired"], false);
    assert_eq!(state(&rows, "C08"), "defect");
    // T10 also fails here: the wiring is a file that the harness delivered, and it now differs from the pinned version.
    assert_eq!(failing_items(&rows), ["C08", "T10"]);
    assert_eq!(code, 1);
}

// partial and defect, by C08: a cell that passes with a cell that is missing is partial, and a cell that fails is a defect
// whatever else passes. Failing examples: a bare formatter name that is on no PATH and in no declaration (the installed
// cell is missing: partial) and a path in the repository that is not there (fail: defect). Passing example: the formatter
// is on PATH (implemented).
#[test]
fn state_partial_and_defect_for_the_formatter() {
    let settings = Some(c08_settings(true));
    let case = |command| C08 {
        command,
        settings: settings.clone(),
        mise: None,
        tools: &[],
        shims: &[],
    };
    let bare = "[\"fmt-tool\", \"--write\"]";
    let C08Run { rows, .. } = case(bare).run("doctor-state-partial");
    assert_eq!(cells(&rows, "C08"), [PASS, MISSING, UNCHECKED]);
    assert_eq!(state(&rows, "C08"), "partial");
    let C08Run { rows, .. } = C08 {
        tools: &["fmt-tool"],
        ..case(bare)
    }
    .run("doctor-state-implemented-formatter");
    assert_eq!(cells(&rows, "C08"), [PASS, PASS, UNCHECKED]);
    assert_eq!(state(&rows, "C08"), "implemented");
    let C08Run { rows, .. } = case("[\"./no-such-formatter\"]").run("doctor-state-defect");
    assert_eq!(cells(&rows, "C08"), [PASS, FAIL, UNCHECKED]);
    assert_eq!(state(&rows, "C08"), "defect");
}
