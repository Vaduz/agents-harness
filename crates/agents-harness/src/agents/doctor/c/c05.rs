//! C05: the verdicts of the guard on generic probes.

use crate::agents::doctor::common::cell::{timed_out_cell, verdict};
use crate::agents::doctor::common::install::{bootstrap_missing, harness_install};
use crate::agents::doctor::common::spawn::own_command;
use crate::agents::doctor::common::{is_harness, root};
use crate::agents::doctor::conditions::conds::{Conds, Outcome};
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Per, Reach, fixed_pass};
use crate::agents::doctor::conditions::reused_decls::{BOOTSTRAP_MISSING, CASCADE_ENV, PROCESS_TIMED_OUT};
use crate::agents::doctor::row::{MISSING, PASS, Row, Verdict};
use crate::agents::doctor::words::notes;
use crate::i18n::Lang;
use crate::pyjson::value::Json as J;
use crate::{here, msg, msg_in};

use super::launch::{TIMED_OUT, clean_tree, env_problem_row, guard_decision, hook_exists, not_started_row};

/// The "invocation" cell from the probes: pass with no wrong verdict, fail with one. A probe that did not end in time is
/// not a wrong verdict; if the others agree, the cell is not checked.
fn invocation_cell(failures: usize, timeouts: usize, evidence: &mut J) -> Verdict {
    if failures == 0 && timeouts > 0 {
        timed_out_cell(evidence, "invocation", &own_command("hook guard"))
    } else {
        verdict(failures == 0)
    }
}

/// A generic rule (applies even when config is empty). The name that the condition goes by, the expected verdict and the command
/// actually run.
const GENERIC_PROBES: [(&str, &str, &str); 11] = [
    ("add_all", "deny", "git add -A"),
    ("add_dot", "deny", "git add ."),
    ("commit_without_paths", "deny", "git commit -m \"x\""),
    (
        "commit_temporary_index",
        "deny",
        "GIT_INDEX_FILE=/tmp/idx git commit -m x",
    ),
    ("merge_in_other_tree", "deny", "cd ../other && git merge main"),
    ("pkill_chained", "deny", "pkill -f server; echo done"),
    ("memory_path", "deny", "mkdir -p ~/.claude/projects/x/memory"),
    ("force_push", "ask", "git push --force origin main"),
    ("add_with_paths", "allow", "git add README.md AGENTS.md"),
    ("commit_with_paths", "allow", "git commit -m \"x\" -- README.md"),
    ("status", "allow", "git status --porcelain"),
];

fn probe_text(lang: Lang, name: &str) -> String {
    let (_, expected, command) = GENERIC_PROBES
        .iter()
        .find(|(probe, _, _)| *probe == name)
        .copied()
        .unwrap_or((name, "", ""));
    msg_in!(
        lang,
        "doctor.c05.cond.probe",
        "guard に `{command}` を渡すと {expected} になる",
        command = command,
        expected = expected
    )
}

static HOOK_EXISTS: Decl = Decl {
    id: "hook.exists",
    cell: CellOf::One("installed"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c05.cond.hook",
            "フックを起動する実行ファイルがある（ハーネスを入れたリポジトリでは、固定したバージョンのディレクトリにあるもの）"
        )
    },
    exceptions: &[],
    reach: Reach::Always,
};

static PROBE: Decl = Decl {
    id: "probe",
    cell: CellOf::One("invocation"),
    per: Per::Fixed(&[
        "add_all",
        "add_dot",
        "commit_without_paths",
        "commit_temporary_index",
        "merge_in_other_tree",
        "pkill_chained",
        "memory_path",
        "force_push",
        "add_with_paths",
        "commit_with_paths",
        "status",
    ]),
    text: probe_text,
    exceptions: &[PROCESS_TIMED_OUT, CASCADE_ENV, BOOTSTRAP_MISSING],
    reach: Reach::Always,
};

/// The declarations of C05, in the order they are shown.
///
/// The configured cell has nothing to check and is always `pass`.
static CONFIGURED: Decl = fixed_pass("configured.fixed", "configured", &[]);

pub static DECLS: &[&Decl] = &[&CONFIGURED, &HOOK_EXISTS, &PROBE];

/// C05: whether the generic rules of the guard judge as expected even when the settings are empty. Has the judgment
/// made in a temporary clone that copies only this clone's settings (→
/// docs/decisions/guard.md#guard-の判定表と-doctor-の-c05-は作業ツリーの途中の状態に依らない仮の-clone-で回す).
pub fn check_c05() -> Vec<Row> {
    let origin = || here!("check_c05");
    let mut conds = Conds::new(DECLS);
    conds.check(&CONFIGURED, "", true);
    if !is_harness() {
        let problems = &harness_install().problems;
        if !problems.is_empty() {
            conds.put(&HOOK_EXISTS, "", Outcome::Fail, notes(problems));
            for (name, _, _) in GENERIC_PROBES {
                conds.put_exc(&PROBE, name, "cascade_env", "");
            }
            let base = env_problem_row("C05", problems, origin());
            return vec![from_base(conds, base, origin())];
        }
        if let Some(why) = bootstrap_missing() {
            conds.check(&HOOK_EXISTS, "", hook_exists());
            for (name, _, _) in GENERIC_PROBES {
                conds.put_exc(&PROBE, name, "bootstrap_missing", &why);
            }
            let cells = [PASS, verdict(hook_exists()), MISSING];
            let base = not_started_row("C05", cells, &why, J::obj(), origin());
            return vec![from_base(conds, base, origin())];
        }
    }
    let clean = clean_tree(root());
    conds.check(&HOOK_EXISTS, "", hook_exists());
    let mut probes = Vec::new();
    let mut failures = 0usize;
    let mut timeouts = 0usize;
    for (name, expected, command) in GENERIC_PROBES {
        let (actual, _) = guard_decision(command, &[], &clean.path, true);
        let timed_out = actual == TIMED_OUT;
        let ok = actual == expected;
        failures += usize::from(!ok && !timed_out);
        timeouts += usize::from(timed_out);
        if timed_out {
            conds.put_exc(&PROBE, name, "timed_out", &own_command("hook guard"));
        } else {
            conds.put(
                &PROBE,
                name,
                if ok { Outcome::Pass } else { Outcome::Fail },
                if ok { "" } else { actual.as_str() },
            );
        }
        let mut probe = J::obj();
        probe
            .set("command", command)
            .set("expected", expected)
            .set("actual", actual.as_str())
            .set("ok", ok);
        if timed_out {
            probe.set("timedOut", true);
        }
        probes.push(probe);
    }
    let mut evidence = J::obj();
    evidence.set("probes", J::Array(probes)).set("failures", failures);
    let invocation = invocation_cell(failures, timeouts, &mut evidence);
    debug_assert_eq!(conds.verdict("invocation"), invocation);
    let remediation = if failures == 0 {
        // Not a defect: the setting is on and this machine has nothing to compare with, which the probes do not show.
        crate::publish_check::unprotected(root()).unwrap_or_default()
    } else {
        msg!(
            "doctor.c05.fix",
            "guard の共通の規則の判定が、期待と違う。`harness doctor -v` で期待と違うコマンドを確認し、.config/agent-harness.toml の [guard] の設定を見直す。ハーネスを入れたリポジトリでは、まず harness sync --check を実行し、差があれば harness sync を実行する。どちらも原因でなければハーネスの不具合なので、ハーネスのリポジトリに報告する"
        )
    };
    vec![
        Row::new("C05", origin())
            .judged(conds)
            .evidence(evidence)
            .remediation(remediation),
    ]
}

/// The row of the early returns (the pinned version cannot be launched, no bootstrap): the evidence and the remediation come
/// from the shared row (`env_problem_row`, `not_started_row`) as they are, and the cells from the conditions.
fn from_base(conds: Conds, base: Row, origin: crate::agents::doctor::row::Origin) -> Row {
    Row::new("C05", origin)
        .judged(conds)
        .evidence(base.evidence)
        .remediation(base.remediation)
}

#[cfg(test)]
mod tests {
    use super::{GENERIC_PROBES, Lang, PROBE, Per, invocation_cell, probe_text};
    use crate::agents::doctor::row::{FAIL, PASS, UNCHECKED};
    use crate::pyjson::value::Json as J;

    // Probes that all agree pass; a probe that did not end in time, with the others agreeing, is not checked and is said to
    // be a timeout; a wrong verdict fails even when another probe timed out.
    #[test]
    fn the_cell_follows_wrong_verdicts_and_not_timeouts() {
        assert_eq!(invocation_cell(0, 0, &mut J::obj()), PASS);
        let mut evidence = J::obj();
        assert_eq!(invocation_cell(0, 2, &mut evidence), UNCHECKED);
        assert_eq!(evidence.get("timedOut"), Some(&J::Bool(true)));
        let mut evidence = J::obj();
        assert_eq!(invocation_cell(1, 2, &mut evidence), FAIL);
        assert!(evidence.get("timedOut").is_none());
    }

    // The names that the declaration lists are the probes that are run, in order (a probe that is run without a condition, or a
    // condition without a probe, would leave the cell out of step with the table). Failing example: any name that differs.
    #[test]
    fn the_declared_probe_names_are_the_probes_that_are_run() {
        let Per::Fixed(names) = PROBE.per else {
            panic!("the probe is a fixed set of values");
        };
        let run: Vec<&str> = GENERIC_PROBES.iter().map(|(name, _, _)| *name).collect();
        assert_eq!(names, run.as_slice());
        for (name, expected, command) in GENERIC_PROBES {
            let ja = probe_text(Lang::Ja, name);
            assert!(ja.contains(command) && ja.contains(expected), "{name}: {ja}");
        }
    }
}
