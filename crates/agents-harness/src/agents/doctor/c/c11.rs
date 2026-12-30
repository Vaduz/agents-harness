//! C11: the notification at start and the identification of the destination.
//!
//! `check_c11` calls the stage functions in this order: `unreadable_row` (1, `.claude/settings.json` cannot be read) →
//! `wiring_evidence` and `is_wired` (2, whether the hooks are wired and exist) → `add_cases_not_run` (3, the harness
//! repository) or `broken_install_row` and `package_not_started_row` (3, a clone in the package form that cannot launch
//! hooks) → `dirty_probe` (4, asks the hook in a temporary dirty clone) → `fixes` and `probed_row` (5, the verdict).

use crate::agents::doctor::common::cases::{Cases, cases_not_run};
use crate::agents::doctor::common::draft::Draft;
use crate::agents::doctor::common::install::{bootstrap_missing, env_remediation, harness_install};
use crate::agents::doctor::common::spawn::{own_command, run_with};
use crate::agents::doctor::common::{is_harness, root};
use crate::agents::doctor::conditions::conds::Outcome;
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Exc, Per, Reach};
use crate::agents::doctor::conditions::reused_decls::{
    INSTALL_PROBLEM, NO_BOOTSTRAP, PROCESS_TIMED_OUT, settings_readable,
};
use crate::agents::doctor::conditions::words::Arg;
use crate::agents::doctor::row::{Origin, PASS, Row, Verdict};
use crate::agents::doctor::words::notes;
use crate::delivery::required::CLAUDE_SETTINGS;
use crate::i18n::Lang;
use crate::pyjson::value::Json as J;
use crate::{here, msg, msg_in};

use super::files::{is_wired, read_json};
use super::launch::{HookSpot, hook_call, hook_exists, probe_dir};

/// The decision table of C11 (the decision table of session-title).
const C11_CASES: Cases = Cases {
    file: "crates/agents-harness/tests/hook_session_title.rs",
};

/// The two hooks the item looks at, with the event that wires each.
const HOOKS: [(&str, &str); 2] = [("SessionStart", "session-start"), ("UserPromptSubmit", "session-title")];

/// The event that wires a hook (empty for a name that is not one of the two).
fn event_of(hook: &str) -> &'static str {
    HOOKS
        .iter()
        .find(|(_, name)| *name == hook)
        .map_or("", |(event, _)| event)
}

fn unreadable_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.c11.cascade_unreadable",
        "「設定」が fail（.claude/settings.json が読めない）なので確認していない"
    )
}

const UNREADABLE: Exc = Exc {
    name: "unreadable",
    outcome: Outcome::NotChecked,
    arg: Arg::None,
    reason: unreadable_reason,
};

static SETTINGS_READABLE: Decl = settings_readable(|lang, _| {
    msg_in!(
        lang,
        "doctor.c11.cond.settings_readable",
        ".claude/settings.json が読める"
    )
});

static WIRED: Decl = Decl {
    id: "wired",
    cell: CellOf::One("configured"),
    per: Per::Fixed(&["session-start", "session-title"]),
    text: |lang, hook| {
        msg_in!(
            lang,
            "doctor.c11.cond.wired",
            "{event} に hook {hook} が設定されている",
            event = event_of(hook),
            hook = hook
        )
    },
    exceptions: &[UNREADABLE],
    reach: Reach::Always,
};

static HOOK_EXISTS: Decl = Decl {
    id: "exists",
    cell: CellOf::One("installed"),
    per: Per::Fixed(&["session-start", "session-title"]),
    text: |lang, hook| {
        msg_in!(
            lang,
            "doctor.c11.cond.exists",
            "hook {hook} を起動する実行ファイルがある",
            hook = hook
        )
    },
    exceptions: &[UNREADABLE],
    reach: Reach::Always,
};

static NOTIFIED: Decl = Decl {
    id: "dirty.notified",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c11.cond.notified",
            "git が追跡していないファイルを置いた一時リポジトリで、session-start の出力にそのファイルの名前がある"
        )
    },
    exceptions: &[UNREADABLE, INSTALL_PROBLEM, NO_BOOTSTRAP, PROCESS_TIMED_OUT],
    reach: Reach::Always,
};

/// The declarations of C11, in the order they are shown.
pub static DECLS: &[&Decl] = &[&SETTINGS_READABLE, &WIRED, &HOOK_EXISTS, &NOTIFIED];

/// The remediation that points at the wiring of the two hooks (the form for a clone that can be synced).
fn fix_wiring_sync() -> String {
    msg!(
        "doctor.c11.fix_wiring",
        ".claude/settings.json の SessionStart と UserPromptSubmit のフックを直す（ハーネスを入れたリポジトリでは harness sync を実行する）"
    )
}

/// The row when `.claude/settings.json` cannot be read (the cells are fail, not checked, not checked; the reason for the
/// last two is in `notCheckedHere`).
fn unreadable_row(error: String, origin: Origin) -> Row {
    let mut draft = Draft::new(DECLS);
    draft.evidence.set("error", error.as_str());
    draft.conds.put(&SETTINGS_READABLE, "", Outcome::Fail, error);
    for (_, hook) in HOOKS {
        draft.conds.put_exc(&WIRED, hook, "unreadable", "");
        draft.put_not_checked(&HOOK_EXISTS, hook, "unreadable", "");
    }
    draft.put_not_checked(&NOTIFIED, "", "unreadable", "");
    draft.row("C11", origin).remediation(msg!(
        "doctor.c11.unreadable",
        ".claude/settings.json が読めないので、JSON の書式を直す。ファイルが無ければ、ハーネスを入れたリポジトリでは harness sync を実行する"
    ))
}

/// The evidence of the wiring of the two hooks (event -> wired, script, exists), and the conditions of the first two cells (that
/// the file is read, and for each hook that it is wired and that its body exists).
fn wiring_evidence(settings: &serde_json::Value) -> Draft {
    let mut draft = Draft::new(DECLS);
    draft.conds.check(&SETTINGS_READABLE, "", true);
    for (event, name) in HOOKS {
        let wired = is_wired(settings, event, name);
        let exists = hook_exists();
        draft.conds.check(&WIRED, name, wired);
        draft.conds.check(&HOOK_EXISTS, name, exists);
        let mut row = J::obj();
        row.set("wired", wired)
            .set("script", format!("hook {name}"))
            .set("exists", exists);
        draft.evidence.set(event, row);
    }
    draft
}

/// Adds that the decision table is not launched here (the harness repository: the rust-test stage of `check --harness`
/// runs it).
fn add_cases_not_run(evidence: &mut J) {
    let mut found = J::obj();
    found.set("notRun", cases_not_run(&C11_CASES));
    evidence.set("cases", found);
}

/// The row for a clone in the package form whose install is broken (None if the install has no problem). The evidence is
/// changed to the package form in any case. The "invocation" cell is not checked, because "installed" fails.
fn broken_install_row(mut draft: Draft, origin: Origin) -> Result<Row, Draft> {
    let problems = &harness_install().problems;
    draft.evidence.set("treeForm", "package");
    if problems.is_empty() {
        return Err(draft);
    }
    draft.evidence.set("env", problems.clone());
    let mut fixes = Vec::new();
    if draft.conds.verdict("configured") != PASS {
        fixes.push(fix_wiring_sync());
    }
    fixes.push(env_remediation(problems));
    draft.put_not_checked(&NOTIFIED, "", "install_problem", "");
    Ok(draft.row("C11", origin).remediation(notes(&fixes)))
}

/// Adds that the decision table does not reach a clone in the package form, and returns the row when the bootstrap cannot
/// start (the conditions given back if it can). The "invocation" cell is then missing, and the remediation says that sync delivers
/// bootstrap (after the wiring fix, if the wiring is not right).
fn package_not_started_row(mut draft: Draft, origin: Origin) -> Result<Row, Draft> {
    let mut found = J::obj();
    found.set(
        "notRun",
        msg!(
            "doctor.c11.cases_not_delivered",
            "session-title のテーブルテストは package に入らないので、ハーネスを入れたリポジトリには無い（ハーネスのリポジトリのテストが実行する）"
        ),
    );
    draft.evidence.set("cases", found);
    let Some(why) = bootstrap_missing() else {
        return Err(draft);
    };
    draft.evidence.set("treeForm", "package");
    draft.conds.put_exc(&NOTIFIED, "", "no_bootstrap", &why);
    let wiring_ok = draft.conds.verdict("configured") == PASS;
    let row = draft.row("C11", origin).remediation(why.clone());
    Ok(if wiring_ok {
        row
    } else {
        row.remediation(notes(&[fix_wiring_sync(), why]))
    })
}

/// What asking the hook in a temporary dirty clone came to: the evidence (`notified`, `exit`), whether the hook named the
/// file, and the process as the reader would type it if it did not end in time.
struct DirtyProbe {
    evidence: J,
    notified: bool,
    timed_out: Option<String>,
}

/// The state directory of mise as the caller has it.
fn mise_state_dir() -> String {
    let set = |name: &str| std::env::var(name).ok().filter(|value| !value.is_empty());
    set("MISE_STATE_DIR").unwrap_or_else(|| {
        let state =
            set("XDG_STATE_HOME").unwrap_or_else(|| format!("{}/.local/state", set("HOME").unwrap_or_default()));
        format!("{state}/mise")
    })
}

/// Runs `session-start` in a temporary clone with an untracked file (`git init` of the temporary clone counts for the
/// timeout too; `exit` is not set then).
fn dirty_probe() -> DirtyProbe {
    let scratch = probe_dir("c11");
    let probe = scratch.path.join("repo");
    let _ = std::fs::create_dir_all(&probe);
    let init = run_with(&["git", "init", "-q", "."], &probe, None, &[], true);
    let _ = std::fs::write(probe.join("dirty.txt"), "x\n");
    // The hook claims the records of its repository, and the probe's repository is thrown away: its state directory goes with it.
    let env = vec![
        ("CLAUDE_PROJECT_DIR", probe.display().to_string()),
        ("XDG_STATE_HOME", scratch.path.join("state").display().to_string()),
        // mise keeps its list of trusted files there unless told otherwise, and a mise config with an `[env]` table that it does not trust makes the hook slow to start.
        ("MISE_STATE_DIR", mise_state_dir()),
    ];
    let spot = HookSpot {
        cwd: &probe,
        env: &env,
        clean: true,
    };
    let out = hook_call(
        "session-start",
        &[],
        &serde_json::json!({"cwd": probe.display().to_string()}),
        spot,
    );
    let notified = out.stdout.contains("dirty.txt");
    let timed_out = if init.timed_out {
        Some("git".to_string())
    } else if out.timed_out {
        Some(own_command("hook session-start"))
    } else {
        None
    };
    let mut dirty = J::obj();
    dirty.set("notified", notified);
    if timed_out.is_none() {
        dirty.set("exit", i64::from(out.code));
    }
    DirtyProbe {
        evidence: dirty,
        notified,
        timed_out,
    }
}

/// What to fix: the wiring (when a hook is not wired or does not exist) and the notice (when the dirty clone is not
/// notified).
fn fixes(configured: Verdict, installed: Verdict, notified: bool) -> Vec<String> {
    let mut problems = Vec::new();
    if configured != PASS || installed != PASS {
        problems.push(msg!(
            "doctor.c11.fix_wiring",
            ".claude/settings.json の SessionStart と UserPromptSubmit のフックを直す（ハーネスを入れたリポジトリでは harness sync を実行する）"
        ));
    }
    if !notified {
        problems.push(msg!(
            "doctor.c11.not_notified",
            "未コミットの変更がある一時リポジトリで、セッションの開始時の通知がそのファイルを知らせない。.claude/settings.json の SessionStart のフックが hook session-start を呼ぶことを確認する。ハーネスを入れたリポジトリでは、まず harness sync --check を実行し、差があれば harness sync を実行する。どちらも原因でなければハーネスの不具合なので、ハーネスのリポジトリに報告する"
        ));
    }
    problems
}

/// The row after the hook was asked: the third cell is pass only when the dirty clone was notified. If the hook did not
/// end in time and did not notify, the cell is not checked (`timed_out` is the process that did not end).
fn probed_row(mut draft: Draft, dirty: J, notified: bool, timed_out: Option<&str>, origin: Origin) -> Row {
    draft.evidence.set("dirtyProbe", dirty);
    let unjudged = timed_out.filter(|_| !notified);
    match unjudged {
        Some(shown) => {
            draft.put_timed_out(&NOTIFIED, "", shown);
        }
        None => {
            draft.conds.check(&NOTIFIED, "", notified);
        }
    }
    let (configured, installed) = (draft.conds.verdict("configured"), draft.conds.verdict("installed"));
    let remediation = notes(&fixes(configured, installed, notified || unjudged.is_some()));
    draft.row("C11", origin).remediation(remediation)
}

/// C11: whether the notification at start (SessionStart) and the assignment of the session name (UserPromptSubmit) are
/// wired and work. The decision table is not launched (in the harness repository the rust-test stage of `check
/// --harness` runs it). The conditions: the settings file is read, each of the two hooks is wired and its body exists, and
/// the hook of the notification names an untracked file of a temporary clone. The stage functions are called in the order
/// written in the description at the head of this module.
pub fn check_c11() -> Vec<Row> {
    let origin = || here!("check_c11");
    let settings = match read_json(&root().join(CLAUDE_SETTINGS)) {
        Ok(settings) => settings,
        Err(error) => return vec![unreadable_row(error, origin())],
    };
    let mut draft = wiring_evidence(&settings);
    if is_harness() {
        add_cases_not_run(&mut draft.evidence);
    } else {
        draft = match broken_install_row(draft, origin()) {
            Ok(row) => return vec![row],
            Err(draft) => draft,
        };
        draft = match package_not_started_row(draft, origin()) {
            Ok(row) => return vec![row],
            Err(draft) => draft,
        };
    }
    let DirtyProbe {
        evidence,
        notified,
        timed_out,
    } = dirty_probe();
    vec![probed_row(draft, evidence, notified, timed_out.as_deref(), origin())]
}

#[cfg(test)]
mod tests {
    use super::{DECLS, HOOK_EXISTS, HOOKS, SETTINGS_READABLE, WIRED, fixes, is_wired, probed_row, unreadable_row};
    use crate::agents::doctor::common::draft::Draft;
    use crate::agents::doctor::row::{FAIL, NOT_CHECKED, PASS, UNCHECKED};
    use crate::here;
    use crate::pyjson::value::Json as J;

    /// The conditions of the first two cells when the settings are read, both hooks are wired and both bodies exist.
    fn sound() -> Draft {
        let mut draft = Draft::new(DECLS);
        draft.conds.check(&SETTINGS_READABLE, "", true);
        for (_, hook) in HOOKS {
            draft.conds.check(&WIRED, hook, true);
            draft.conds.check(&HOOK_EXISTS, hook, true);
        }
        draft
    }

    fn settings(event: &str, command: &str) -> serde_json::Value {
        serde_json::json!({"hooks": {event: [{"hooks": [{"type": "command", "command": command}]}]}})
    }

    #[test]
    fn a_hook_is_wired_when_the_command_of_the_event_contains_its_name() {
        let wired = settings("SessionStart", "bootstrap hook session-start");
        assert!(is_wired(&wired, "SessionStart", "session-start"));
    }

    #[test]
    fn a_hook_is_not_wired_for_another_event_another_name_or_no_hooks() {
        let wired = settings("SessionStart", "bootstrap hook session-start");
        assert!(!is_wired(&wired, "UserPromptSubmit", "session-start"));
        assert!(!is_wired(&wired, "SessionStart", "session-title"));
        assert!(!is_wired(&serde_json::json!({}), "SessionStart", "session-start"));
        assert!(!is_wired(
            &serde_json::json!({"hooks": {"SessionStart": "x"}}),
            "SessionStart",
            "session-start"
        ));
    }

    #[test]
    fn nothing_needs_fixing_when_wired_installed_and_notified() {
        assert!(fixes(PASS, PASS, true).is_empty());
    }

    #[test]
    fn the_wiring_and_the_notice_are_each_a_fix() {
        assert_eq!(fixes(FAIL, PASS, true).len(), 1);
        assert_eq!(fixes(PASS, FAIL, true).len(), 1);
        assert_eq!(fixes(PASS, PASS, false).len(), 1);
        assert_eq!(fixes(FAIL, FAIL, false).len(), 2);
    }

    #[test]
    fn the_third_cell_passes_only_when_the_dirty_clone_was_notified() {
        let notified = probed_row(sound(), J::obj(), true, None, here!("test"));
        assert_eq!(
            (notified.configured, notified.installed, notified.invocation),
            (PASS, PASS, PASS)
        );
        let silent = probed_row(sound(), J::obj(), false, None, here!("test"));
        assert_eq!(silent.invocation, FAIL);
    }

    // An unreadable settings file fails the first cell and leaves the other two unchecked, each with its reason in
    // `notCheckedHere`; the neighbour is a probed row, whose cells are all checked and which has no such reason.
    #[test]
    fn an_unreadable_settings_file_fails_the_first_cell_and_leaves_the_others_unchecked() {
        let row = unreadable_row("broken".to_string(), here!("test"));
        assert_eq!(
            (row.configured, row.installed, row.invocation),
            (FAIL, UNCHECKED, UNCHECKED)
        );
        let reasons = row.evidence.get(NOT_CHECKED).expect("reason");
        assert!(reasons.get("installed").is_some() && reasons.get("invocation").is_some());
        let probed = probed_row(sound(), J::obj(), true, None, here!("test"));
        assert!(probed.evidence.get(NOT_CHECKED).is_none());
    }

    // A hook that did not end in time and did not name the file is not checked (no remediation); the pair is a hook that
    // ended and did not name it, which fails and says what to fix. A hook that named the file passes even if a later
    // process timed out.
    #[test]
    fn a_hook_that_timed_out_is_not_checked_and_one_that_ended_silent_fails() {
        let slow = probed_row(sound(), J::obj(), false, Some("hook session-start"), here!("test"));
        assert_eq!(slow.invocation, UNCHECKED);
        assert!(slow.remediation.is_empty());
        assert_eq!(slow.evidence.get("timedOut"), Some(&J::Bool(true)));
        let silent = probed_row(sound(), J::obj(), false, None, here!("test"));
        assert_eq!(silent.invocation, FAIL);
        assert!(!silent.remediation.is_empty());
        let named = probed_row(sound(), J::obj(), true, Some("git"), here!("test"));
        assert_eq!(named.invocation, PASS);
    }
}
