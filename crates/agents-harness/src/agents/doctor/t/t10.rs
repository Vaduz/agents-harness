//! T10: the boundary between the harness and derived repositories.

use crate::agents::doctor::common::cell::{reason_as_given, shown, verdict};
use crate::agents::doctor::common::draft::Draft;
use crate::agents::doctor::common::install::{
    bootstrap_missing, env_remediation, harness_install, previous_bootstrap_fix,
};
use crate::agents::doctor::common::spawn::{Ran, run};
use crate::agents::doctor::common::{is_harness, root};
use crate::agents::doctor::conditions::conds::{Conds, Outcome};
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Exc, Form, Per, Reach, fixed_pass};
use crate::agents::doctor::conditions::reused_decls::{INSTALL_PROBLEM, PROCESS_TIMED_OUT, pin_launchable_text};
use crate::agents::doctor::conditions::words::Arg;
use crate::agents::doctor::row::{PASS, Row, UNCHECKED, Verdict};
use crate::agents::doctor::words::{list, notes};
use crate::delivery::{self, template_ledger};
use crate::here;
use crate::i18n::Lang;
use crate::pin;
use crate::pyjson::value::Json as J;
use crate::{config, msg, msg_in};

// The location (seed) of the repository-specific guard cases. It uses the same values as the TOML decision table that
// guard-cases reads.
use crate::agents::guard_cases::CASES_REL;

/// The sentence for a ledger of the boundary that cannot be read; `why` is what went wrong.
fn ledger_unreadable(why: &str) -> String {
    msg!("doctor.t10.ledger_unreadable", "境界の一覧を読めない: {why}", why = why)
}

fn source_not_compared_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.t10.source_not_compared",
        "ハーネスのリポジトリは配布元なので、配布したファイルとの一致は点検しない"
    )
}

// The harness repository: the ledger of the boundary is the only thing it reads.
static LEDGER_READABLE: Decl = Decl {
    id: "harness.ledger.readable",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t10.cond.ledger_readable",
            "境界の一覧（テンプレートのマニフェスト）があり、読める"
        )
    },
    exceptions: &[],
    reach: Reach::Only(Form::Harness),
};

static HARNESS_INSTALLED: Decl = Decl {
    reach: Reach::Only(Form::Harness),
    ..fixed_pass("harness.installed.fixed", "installed", &[])
};

static SOURCE_COMPARED: Decl = Decl {
    id: "harness.sync.compared",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t10.cond.source_compared",
            "配布したファイルが固定したバージョンと一致する"
        )
    },
    exceptions: &[Exc {
        name: "source",
        outcome: Outcome::NotChecked,
        arg: Arg::None,
        reason: source_not_compared_reason,
    }],
    reach: Reach::Only(Form::Harness),
};

// A clone in the package form: the delivered list, the kinds of delivered files, the pinned version, and `sync --check`.
static DELIVERED_LISTED: Decl = Decl {
    id: "pin.delivered",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t10.cond.delivered",
            "バージョンの固定のファイル（{path}）に、配布したファイルの一覧（{key}）がある",
            path = pin::PATH,
            key = pin::DELIVERED
        )
    },
    exceptions: &[],
    reach: Reach::Only(Form::Package),
};

static REQUIRED_PRESENT: Decl = Decl {
    id: "required.present",
    cell: CellOf::One("installed"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t10.cond.required",
            "配布するファイルに必ず含まれる種類（bootstrap を含む）が clone にある"
        )
    },
    exceptions: &[],
    reach: Reach::Only(Form::Package),
};

static PIN_LAUNCHABLE: Decl = Decl {
    id: "install.launchable",
    cell: CellOf::One("installed"),
    per: Per::One,
    text: pin_launchable_text,
    exceptions: &[],
    reach: Reach::Only(Form::Package),
};

static SYNC_CHECK_PASSES: Decl = Decl {
    id: "sync.check_exit_zero",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t10.cond.sync_check",
            "配布した bootstrap の `sync --check` が終了コード 0 になる"
        )
    },
    exceptions: &[
        INSTALL_PROBLEM,
        Exc {
            name: "no_bootstrap",
            outcome: Outcome::NotChecked,
            arg: Arg::Reason,
            reason: reason_as_given,
        },
        PROCESS_TIMED_OUT,
    ],
    reach: Reach::Only(Form::Package),
};

/// The declarations of T10, in the order they are shown.
pub static DECLS: &[&Decl] = &[
    &LEDGER_READABLE,
    &DELIVERED_LISTED,
    &HARNESS_INSTALLED,
    &REQUIRED_PRESENT,
    &PIN_LAUNCHABLE,
    &SOURCE_COMPARED,
    &SYNC_CHECK_PASSES,
];

/// `pass` or `fail`.
fn outcome(ok: bool) -> Outcome {
    if ok { Outcome::Pass } else { Outcome::Fail }
}

/// The installed cell of T10 in a clone in the package form: it fails when the kinds the delivered files must contain are
/// lacking (the bootstrap is one of them) or the pinned version cannot be launched, and passes otherwise.
fn installed_cell(lacking: &[String], env_problems: &[String]) -> Verdict {
    verdict(lacking.is_empty() && env_problems.is_empty())
}

/// T10 (a clone in the package form): whether the delivered files match the pinned version. The invocation cell is the
/// sync --check of the delivered bootstrap (the binary at the location of the pinned version). When the pinned version
/// cannot be launched or the bootstrap is missing, the installed cell fails (a missing bootstrap is counted here, as one
/// of the lacking kinds) and the invocation cell is not checked, with the reason in `notCheckedHere`.
fn check_t10_package() -> Vec<Row> {
    let origin = here!("check_t10_package");
    let root = root();
    let fixed = pin::files::read(root).unwrap_or_default();
    let delivered = fixed.get(pin::DELIVERED).and_then(toml::Value::as_array);
    let mut draft = Draft::new(DECLS);
    draft
        .evidence
        .set("treeForm", "package")
        .set("pin", pin::PATH)
        .set("delivered", delivered.map(Vec::len))
        .set("repoCases", CASES_REL)
        .set("repoCasesExists", root.join(CASES_REL).is_file());
    let marked = pin::files::record_has_conflict_mark(root);
    if marked {
        draft.notes.push(msg!(
            "doctor.t10.record_conflict",
            "{path} に衝突のマーカー（<<<<<<<）がある。{ways}",
            path = pin::PATH,
            ways = pin::files::conflict_ways(root, pin::files::Marked::Record)
        ));
    } else if delivered.is_none_or(Vec::is_empty) {
        draft.notes.push(msg!(
            "doctor.t10.no_delivered",
            "{path} に配布した一覧（{key}）が無い。harness sync を実行する",
            path = pin::PATH,
            key = pin::DELIVERED
        ));
    }
    let configured = verdict(draft.notes.is_empty());
    draft.conds.put(
        &DELIVERED_LISTED,
        "",
        outcome(draft.notes.is_empty()),
        draft.notes.first().cloned().unwrap_or_default(),
    );
    let lacking = delivery::required::missing(root);
    draft.evidence.set("requiredMissing", lacking.clone());
    if !lacking.is_empty() {
        let head: Vec<String> = lacking.iter().take(4).cloned().collect();
        draft.notes.push(match previous_bootstrap_fix() {
            Some(fix) => msg!(
                "doctor.t10.required_missing_previous",
                "配布するファイルに必ず含まれる種類が clone に無い: {paths}（{fix}）",
                paths = list(&head),
                fix = fix
            ),
            None => msg!(
                "doctor.t10.required_missing",
                "配布するファイルに必ず含まれる種類が clone に無い: {paths}（harness sync で配布する。配布するファイルの一覧にも無ければ、ハーネスの package に欠けがある）",
                paths = list(&head)
            ),
        });
    }
    let install = harness_install();
    draft
        .conds
        .put(&REQUIRED_PRESENT, "", outcome(lacking.is_empty()), list(&lacking));
    draft.conds.put(
        &PIN_LAUNCHABLE,
        "",
        outcome(install.problems.is_empty()),
        list(&install.problems),
    );
    if !install.problems.is_empty() {
        draft.put_not_checked(&SYNC_CHECK_PASSES, "", "install_problem", "");
        draft.notes.push(env_remediation(&install.problems));
    } else if let Some(why) = bootstrap_missing() {
        draft.put_not_checked(&SYNC_CHECK_PASSES, "", "no_bootstrap", &why);
    } else {
        // Launch bootstrap directly (sync --check of the binary at the location of the pinned version).
        let bootstrap = root.join(crate::githooks::ENTRY).to_string_lossy().into_owned();
        let out = run(&[bootstrap.as_str(), "sync", "--check"], root);
        match sync_check_cell(&mut draft, &out, &bootstrap, marked) {
            // It did not end in time: `sync_check_cell` has put the condition.
            UNCHECKED => {}
            PASS => draft.conds.put(&SYNC_CHECK_PASSES, "", Outcome::Pass, ""),
            _ => draft
                .conds
                .put(&SYNC_CHECK_PASSES, "", Outcome::Fail, format!("exit {}", out.code)),
        }
    }
    // The two conditions of the installed cell agree with `installed_cell`, which says the same in one place.
    debug_assert_eq!(
        draft.conds.verdict("installed"),
        installed_cell(&lacking, &install.problems)
    );
    debug_assert_eq!(draft.conds.verdict("configured"), configured);
    let remediation = notes(&draft.notes);
    vec![draft.row("T10", origin).remediation(remediation)]
}

/// The "invocation" cell from `sync --check`: exit 0 passes and any other exit fails (the first lines of the output go to
/// the evidence and the remediation is added to the notes of `draft`). If it did not end in time, the comparison did not finish, so
/// the delivered files are not known to differ: the cell is not checked, and its condition is put here.
fn sync_check_cell(draft: &mut Draft, out: &Ran, bootstrap: &str, marked: bool) -> Verdict {
    if out.timed_out {
        draft.put_timed_out(&SYNC_CHECK_PASSES, "", &format!("{bootstrap} sync --check"));
        return UNCHECKED;
    }
    draft.evidence.set("syncCheckExit", i64::from(out.code));
    if out.code != 0 {
        let both = format!("{}{}", out.stdout, out.stderr);
        let lines: Vec<String> = both.trim().lines().take(8).map(str::to_string).collect();
        draft.evidence.set("syncCheck", lines);
    }
    // A record with conflict markers makes `sync` refuse, and the note on the markers says what to do instead.
    if out.code != 0 && !marked {
        draft.notes.push(msg!(
            "doctor.t10.sync_differs",
            "配布したファイルが固定したバージョンと違う（{bootstrap} sync --check の出力を確認する）。harness sync で一致させる",
            bootstrap = crate::githooks::ENTRY
        ));
    }
    verdict(out.code == 0)
}

/// T10: whether the list of boundaries (the template's ledger that holds the list of seeds. →
/// docs/decisions/template.md#seed-は-seed-の名前で同梱し単位と台帳でバージョンを持つ) can be read. The harness
/// repository is the source of delivery, so it does not look at agreement with the delivered files. Disagreement
/// between the ledger and the bundled files is looked at by the --check of the development subcommand template-ledger
/// and its decision table (crates/agents-harness/tests/template_ledger.rs).
pub fn check_t10() -> Vec<Row> {
    if !is_harness() {
        return check_t10_package();
    }
    let origin = here!("check_t10");
    let ledger = config::repo_root::ledger_path(template_ledger::ledger::LEDGER, root());
    let mut evidence = J::obj();
    evidence
        .set("ledger", shown(&ledger))
        .set("repoCases", CASES_REL)
        .set("repoCasesExists", root().join(CASES_REL).is_file());
    let mut problems = Vec::new();
    // How many units the ledger has and how many paths they name. None if it cannot be read.
    let mut counts = None;
    if ledger.is_file() {
        match std::fs::read_to_string(&ledger) {
            Err(err) => problems.push(ledger_unreadable(&crate::reasons::os_error(&err, &ledger))),
            Ok(text) => match template_ledger::ledger::parse_ledger(&text) {
                Err(why) => problems.push(ledger_unreadable(&why)),
                Ok(data) => {
                    let paths: usize = data.units.iter().map(|unit| unit.paths.len()).sum();
                    counts = Some((data.units.len(), paths));
                }
            },
        }
    } else {
        problems.push(msg!(
            "doctor.t10.no_ledger",
            "境界の一覧が無い（{path}）",
            path = shown(&ledger)
        ));
    }
    // The reason that the delivered files are not compared is in `notCheckedHere`; the remediation is only for the problems.
    let remediation = notes(&problems);
    let mut draft = Draft::of(Conds::new(DECLS), evidence);
    draft.conds.put(
        &LEDGER_READABLE,
        "",
        outcome(problems.is_empty()),
        problems.first().cloned().unwrap_or_default(),
    );
    draft.conds.check(&HARNESS_INSTALLED, "", true);
    draft.put_not_checked(&SOURCE_COMPARED, "", "source", "");
    if let Some((units, paths)) = counts {
        draft.evidence.set("units", units).set("seed", paths);
    }
    vec![draft.row("T10", origin).remediation(remediation)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::doctor::row::FAIL;
    use crate::test_support::strings;

    // The installed cell fails for a lacking kind and for a pinned version that cannot be launched, each on its own; it
    // passes only when neither is present (the bootstrap is one of the kinds, so a missing bootstrap fails it).
    #[test]
    fn installed_fails_for_a_lacking_kind_or_an_unlaunchable_pin_and_passes_otherwise() {
        assert_eq!(installed_cell(&[], &[]), PASS);
        assert_eq!(installed_cell(&strings(&["bootstrap"]), &[]), FAIL);
        assert_eq!(installed_cell(&[], &strings(&["mise が無い"])), FAIL);
        assert_eq!(
            installed_cell(&strings(&["bootstrap"]), &strings(&["mise が無い"])),
            FAIL
        );
    }

    // A `sync --check` that did not end in time is not a difference: the cell is not checked and nothing is added to the
    // remediation. The pair is one that really ended with 127, which fails and says what to do.
    #[test]
    fn a_sync_check_that_timed_out_is_not_checked_and_a_real_127_fails() {
        let ran = |code, timed_out| Ran {
            code,
            stdout: String::new(),
            stderr: String::new(),
            timed_out,
        };
        let mut draft = Draft::new(DECLS);
        let cell = sync_check_cell(&mut draft, &ran(127, true), "bootstrap", false);
        assert_eq!(cell, crate::agents::doctor::row::UNCHECKED);
        assert!(draft.notes.is_empty() && draft.evidence.get("syncCheckExit").is_none());
        assert_eq!(draft.evidence.get("timedOut"), Some(&J::Bool(true)));

        let mut draft = Draft::new(DECLS);
        let cell = sync_check_cell(&mut draft, &ran(127, false), "bootstrap", false);
        assert_eq!(cell, FAIL);
        assert_eq!(draft.notes.len(), 1);
        assert_eq!(draft.evidence.get("syncCheckExit"), Some(&J::from(127_i64)));
        assert!(draft.evidence.get("timedOut").is_none());
        assert_eq!(
            sync_check_cell(&mut Draft::new(DECLS), &ran(0, false), "bootstrap", false),
            PASS
        );
    }

    // With a marked record the failing exit does not add the advice to run `sync`; the pair without the mark is above.
    #[test]
    fn a_marked_record_adds_no_advice_to_sync() {
        let ran = Ran {
            code: 2,
            stdout: String::new(),
            stderr: String::new(),
            timed_out: false,
        };
        let mut draft = Draft::new(DECLS);
        assert_eq!(sync_check_cell(&mut draft, &ran, "bootstrap", true), FAIL);
        assert!(draft.notes.is_empty());
    }
}
