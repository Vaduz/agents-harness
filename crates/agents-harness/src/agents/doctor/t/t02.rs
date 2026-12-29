//! T02: loading the settings.

use crate::agents::doctor::common::cases::{Cases, cases_evidence};
use crate::agents::doctor::common::cell::timed_out_cell;
use crate::agents::doctor::common::root;
use crate::agents::doctor::common::seed::{absent_template_files, seed_fetch_hint, seed_placer};
use crate::agents::doctor::common::spawn::tracked;
use crate::agents::doctor::conditions::conds::{Conds, Outcome};
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Exc, Per, Reach};
use crate::agents::doctor::conditions::reused_decls::{PROCESS_TIMED_OUT, SEED_ABSENT, exists_text, tracked_text};
use crate::agents::doctor::conditions::words::Arg;
use crate::agents::doctor::row::{FAIL, NOT_CHECKED, Row, UNCHECKED, Verdict};
#[cfg(test)]
use crate::agents::doctor::row::{MISSING, PASS};
use crate::agents::doctor::words::list;
use crate::here;
use crate::i18n::{self, Lang};
use crate::pyjson::value::Json as J;
use crate::strings::json_strings_only;
use crate::{config, msg, msg_in};

/// The decision table of T02 (the priority order of the sources of [docs], and the range in which delivered files are
/// excluded).
const T02_CASES: Cases = Cases {
    file: "crates/agents-harness/tests/doc_common.rs",
};

/// What the audit of the settings found: whether the file exists and is tracked, the sections read, the keys that are
/// not known or cannot be written from TOML, and the warning of the loader (empty when there is none). `tracked` is
/// `Err` with the process as the reader would type it when git did not end in time (not known).
struct ConfigReading {
    exists: bool,
    tracked: Result<bool, String>,
    sections: J,
    unknown: Vec<String>,
    unmapped: Vec<String>,
    warning: String,
}

/// The reading of `report` (the result of `config::audit::audit`); `tracked` is whether git tracks the settings file (`Err` when git
/// did not end in time). A key that is missing from `report` reads as not existing, no keys and no warning.
fn read_report(report: &serde_json::Value, tracked: Result<bool, String>) -> ConfigReading {
    ConfigReading {
        exists: report
            .get("exists")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
        tracked,
        sections: report.get("sections").map_or(J::Null, J::from),
        unknown: json_strings_only(report.get("unknown")),
        unmapped: json_strings_only(report.get("unmapped")),
        warning: report
            .get("warning")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_string(),
    }
}

/// The settings file when it is missing from the seed: empty when the file exists, otherwise the files of the seed that
/// this clone lacks.
fn absent_config(exists: bool) -> Vec<String> {
    if exists {
        Vec::new()
    } else {
        absent_template_files(&[config::load::CONFIG_REL])
    }
}

/// The evidence of the row before the note on the decision table: the path, what was found, and where the root was
/// resolved from (`resolved_from`).
fn evidence_of(reading: &ConfigReading, resolved_from: &str) -> J {
    let mut evidence = J::obj();
    evidence
        .set("path", config::load::CONFIG_REL)
        .set("exists", reading.exists)
        .set("tracked", reading.tracked.as_ref().ok().copied())
        .set("sections", reading.sections.clone())
        .set("unknownKeys", reading.unknown.clone())
        .set("unmappedKeys", reading.unmapped.clone())
        .set("warning", reading.warning.as_str())
        .set("resolvedFrom", resolved_from);
    evidence
}

/// The reason sentence of a condition that is not checked because there is no settings file to read (the same sentence as
/// `notCheckedHere`).
fn no_file_reason(lang: Lang, _: &str) -> String {
    msg_in!(lang, "doctor.t02.cond.no_file", "ファイルが無い")
}

fn no_file_to_load_reason(lang: Lang, _: &str) -> String {
    not_checked_installed_in(lang)
}

fn no_file_to_look_up_reason(lang: Lang, _: &str) -> String {
    not_checked_invocation_in(lang)
}

static EXISTS: Decl = Decl {
    id: "settings.exists",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| exists_text(lang, config::load::CONFIG_REL),
    exceptions: &[SEED_ABSENT],
    reach: Reach::Always,
};

static TRACKED: Decl = Decl {
    id: "settings.tracked",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| tracked_text(lang, config::load::CONFIG_REL),
    exceptions: &[
        Exc {
            name: "no_file",
            outcome: Outcome::NotChecked,
            arg: Arg::None,
            reason: no_file_reason,
        },
        PROCESS_TIMED_OUT,
    ],
    reach: Reach::Always,
};

static LOADER_WARNING: Decl = Decl {
    id: "settings.loader_warning",
    cell: CellOf::One("installed"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t02.cond.loader_warning",
            "設定を読み込んだとき、警告が出ない"
        )
    },
    exceptions: &[Exc {
        name: "no_file_to_read",
        outcome: Outcome::NotChecked,
        arg: Arg::None,
        reason: no_file_to_load_reason,
    }],
    reach: Reach::Always,
};

/// The exception of the conditions on the keys of the settings file (the invocation cell): there is no file to look the keys up in.
const NO_FILE_TO_LOOK_UP: Exc = Exc {
    name: "no_file_to_read",
    outcome: Outcome::NotChecked,
    arg: Arg::None,
    reason: no_file_to_look_up_reason,
};

static UNKNOWN_KEYS: Decl = Decl {
    id: "settings.unknown_keys",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| msg_in!(lang, "doctor.t02.cond.unknown_keys", "harness が知らないキーが無い"),
    exceptions: &[NO_FILE_TO_LOOK_UP],
    reach: Reach::Always,
};

static UNMAPPED_KEYS: Decl = Decl {
    id: "settings.unmapped_keys",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t02.cond.unmapped_keys",
            "既定値があるキーは、すべて TOML に書ける"
        )
    },
    exceptions: &[NO_FILE_TO_LOOK_UP],
    reach: Reach::Always,
};

/// The declarations of T02, in the order they are shown.
pub static DECLS: &[&Decl] = &[&EXISTS, &TRACKED, &LOADER_WARNING, &UNKNOWN_KEYS, &UNMAPPED_KEYS];

/// The conditions of the three cells, in the order configured, installed, invocation (the cells follow from them).
/// Configured: the file exists and git tracks it. The file exists and git did not end in time: whether it is tracked is not
/// known, so that condition is not checked (installed and invocation do not read git, so they are judged as below). The file is
/// missing from the seed (`absent` is not empty, which happens only when the file does not exist): the file's existence is
/// `missing`, and the other conditions are not checked (there is no file to read; defaults are in use). A missing file that the seed
/// has is judged as failing, since a timeout does not rescue it. Otherwise installed is that the loader gave no warning, and
/// invocation is that there are no unknown keys and no keys that cannot be written from TOML.
fn conds_of(reading: &ConfigReading, absent: &[String]) -> Conds {
    let mut conds = Conds::new(DECLS);
    let seed_absent = !reading.exists && !absent.is_empty();
    if seed_absent {
        conds.put_exc(&EXISTS, "", "seed_absent", &list(absent));
    } else {
        conds.check(&EXISTS, "", reading.exists);
    }
    match (&reading.tracked, reading.exists) {
        (_, false) => conds.put_exc(&TRACKED, "", "no_file", ""),
        (Ok(yes), true) => {
            conds.check(&TRACKED, "", *yes);
        }
        (Err(shown), true) => conds.put_exc(&TRACKED, "", "timed_out", shown),
    }
    if seed_absent {
        conds.put_exc(&LOADER_WARNING, "", "no_file_to_read", "");
        conds.put_exc(&UNKNOWN_KEYS, "", "no_file_to_read", "");
        conds.put_exc(&UNMAPPED_KEYS, "", "no_file_to_read", "");
        return conds;
    }
    let found = |keys: &[String]| {
        if keys.is_empty() { String::new() } else { list(keys) }
    };
    let outcome = |clean: bool| if clean { Outcome::Pass } else { Outcome::Fail };
    conds.put(
        &LOADER_WARNING,
        "",
        outcome(reading.warning.is_empty()),
        reading.warning.as_str(),
    );
    conds.put(
        &UNKNOWN_KEYS,
        "",
        outcome(reading.unknown.is_empty()),
        found(&reading.unknown),
    );
    conds.put(
        &UNMAPPED_KEYS,
        "",
        outcome(reading.unmapped.is_empty()),
        found(&reading.unmapped),
    );
    conds
}

/// The three cells of `conds_of()` (for the tests that pin the values).
#[cfg(test)]
#[derive(Debug, PartialEq)]
struct Cells {
    configured: Verdict,
    installed: Verdict,
    invocation: Verdict,
}

/// The three cells of `conds_of()`.
#[cfg(test)]
fn cells_of(reading: &ConfigReading, absent: &[String]) -> Cells {
    let conds = conds_of(reading, absent);
    Cells {
        configured: conds.verdict("configured"),
        installed: conds.verdict("installed"),
        invocation: conds.verdict("invocation"),
    }
}

/// The reasons that the cells which are not checked are not checked, for `notCheckedHere`: there is no settings file to
/// read, so the loader has nothing to load and nothing to look up (the defaults are in use).
fn not_checked_reasons() -> J {
    let mut reasons = J::obj();
    reasons
        .set("installed", not_checked_installed())
        .set("invocation", not_checked_invocation());
    reasons
}

/// The reason that `installed` is not checked: no settings file to read, so the loader has nothing to load.
fn not_checked_installed() -> String {
    not_checked_installed_in(i18n::language::current())
}

/// `not_checked_installed()` in a given language.
fn not_checked_installed_in(lang: Lang) -> String {
    msg_in!(
        lang,
        "doctor.t02.not_checked_installed",
        "読み込む設定ファイルが無く、読み込みの警告を確認する対象が無い（既定値で動いている）"
    )
}

/// The reason that `invocation` is not checked: no settings file to read, so there are no keys to look up.
fn not_checked_invocation() -> String {
    not_checked_invocation_in(i18n::language::current())
}

/// `not_checked_invocation()` in a given language.
fn not_checked_invocation_in(lang: Lang) -> String {
    msg_in!(
        lang,
        "doctor.t02.not_checked_invocation",
        "読み込む設定ファイルが無く、知らないキーと書けないキーを確認する対象が無い（既定値で動いている）"
    )
}

/// The remediation of the row, by the first case that holds: unknown keys, unmapped keys, the file missing from the seed,
/// the warning of the loader, the file to place and track (when `configured` fails; not when it is not checked), otherwise
/// empty.
fn remediation_of(reading: &ConfigReading, absent: &[String], configured: Verdict) -> String {
    if !reading.unknown.is_empty() {
        msg!(
            "doctor.t02.unknown_keys",
            ".config/agent-harness.toml に、harness が知らないキーがある: {keys}。綴りを直すか、その行を削除する。使えるキーは、harness init が置く設定ファイルのコメントの行にある（harness config -h）",
            keys = list(&reading.unknown)
        )
    } else if !reading.unmapped.is_empty() {
        msg!(
            "doctor.t02.unmapped_keys",
            "既定値があるのに TOML に書けないキーがある: {keys}。ハーネスの crates/agents-harness/src/config/mod.rs の paths_for() の対応表に追加する",
            keys = list(&reading.unmapped)
        )
    } else if !absent.is_empty() {
        msg!(
            "doctor.t02.absent_seed",
            "{path} は、{placer}（この clone には無い）。既定値で動いている。このリポジトリの値を書くなら、ファイルを置いて git add する{hint}",
            path = config::load::CONFIG_REL,
            placer = seed_placer(config::load::CONFIG_REL),
            hint = seed_fetch_hint(absent)
        )
    } else if !reading.warning.is_empty() {
        reading.warning.clone()
    } else if configured == FAIL {
        msg!(
            "doctor.t02.place",
            "{path} を置いて git add する（無いと既定値だけで動く）",
            path = config::load::CONFIG_REL
        )
    } else {
        String::new()
    }
}

/// T02: `.config/agent-harness.toml` can be read and has no unknown keys.
///
/// The steps, in order: audit the settings and read the report (`read_report`); list the seed files this clone lacks
/// (`absent_config`); build the evidence (`evidence_of`), add the note on the decision table and, when the seed lacks the
/// file, `absentSeed`; judge the three cells (`cells_of`); then the remediation (`remediation_of`) and the one row. Each
/// step reads only its arguments, except the audit, the listing and the note on the decision table.
pub fn check_t02() -> Vec<Row> {
    let origin = here!("check_t02");
    let report = config::audit::audit(&config::defaults::section_defaults());
    let reading = read_report(&report, tracked(config::load::CONFIG_REL));
    let absent = absent_config(reading.exists);
    let mut evidence = evidence_of(&reading, &root().display().to_string());
    cases_evidence(&mut evidence, &T02_CASES);
    if !absent.is_empty() {
        evidence.set("absentSeed", absent.clone());
    }
    let conds = conds_of(&reading, &absent);
    let configured = conds.verdict("configured");
    if conds.verdict("installed") == UNCHECKED {
        evidence.set(NOT_CHECKED, not_checked_reasons());
    }
    // git did not end in time: the file exists, but whether it is tracked is not known (not "untracked").
    if let Err(shown) = &reading.tracked
        && configured == UNCHECKED
    {
        timed_out_cell(&mut evidence, "configured", shown);
    }
    vec![
        Row::new("T02", origin)
            .judged(conds)
            .evidence(evidence)
            .remediation(remediation_of(&reading, &absent, configured)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::strings;

    fn reading(exists: bool, tracked: bool, unknown: &[&str], unmapped: &[&str], warning: &str) -> ConfigReading {
        ConfigReading {
            exists,
            tracked: Ok(tracked),
            sections: J::Null,
            unknown: strings(unknown),
            unmapped: strings(unmapped),
            warning: warning.to_string(),
        }
    }

    // The report is read key by key: a key that is missing, or has the wrong type, reads as not existing, no keys and no
    // warning; strings that are not strings are dropped from the key lists. `tracked` is passed through.
    #[test]
    fn read_report_reads_each_key_and_defaults_the_rest() {
        let report = serde_json::json!({
            "exists": true,
            "sections": ["docs"],
            "unknown": ["typo", 3],
            "unmapped": ["lost"],
            "warning": "careful",
        });
        let full = read_report(&report, Ok(true));
        assert!(full.exists && full.tracked == Ok(true));
        assert_eq!(full.sections, J::from(&serde_json::json!(["docs"])));
        assert_eq!(full.unknown, strings(&["typo"]));
        assert_eq!(full.unmapped, strings(&["lost"]));
        assert_eq!(full.warning, "careful");

        let bare = read_report(&serde_json::json!({ "exists": "yes", "warning": 1 }), Ok(false));
        assert!(!bare.exists && bare.tracked == Ok(false));
        assert_eq!(bare.sections, J::Null);
        assert!(bare.unknown.is_empty() && bare.unmapped.is_empty());
        assert!(bare.warning.is_empty());
    }

    // The evidence carries what was found, in the order of the row, and the place the root was resolved from.
    #[test]
    fn evidence_carries_what_was_found() {
        let evidence = evidence_of(&reading(true, false, &["typo"], &["lost"], "careful"), "/work");
        assert_eq!(evidence.get("path"), Some(&J::from(config::load::CONFIG_REL)));
        assert_eq!(evidence.get("exists"), Some(&J::from(true)));
        assert_eq!(evidence.get("tracked"), Some(&J::from(false)));
        assert_eq!(evidence.get("unknownKeys"), Some(&J::from(strings(&["typo"]))));
        assert_eq!(evidence.get("unmappedKeys"), Some(&J::from(strings(&["lost"]))));
        assert_eq!(evidence.get("warning"), Some(&J::from("careful")));
        assert_eq!(evidence.get("resolvedFrom"), Some(&J::from("/work")));
        assert!(evidence.get("absentSeed").is_none());
    }

    // Configured passes only for an existing, tracked file; a missing file is missing when the seed lacks it (installed and
    // invocation are then not checked) and fails when it does not; an untracked file fails. Installed and invocation each
    // fall on their own cause only: a warning fails installed; an unknown or unmapped key fails invocation.
    #[test]
    fn cells_fall_on_their_own_cause() {
        let seed = strings(&[config::load::CONFIG_REL]);
        let cells = |r: ConfigReading, absent: &[String]| cells_of(&r, absent);
        assert_eq!(
            cells(reading(true, true, &[], &[], ""), &[]),
            Cells {
                configured: PASS,
                installed: PASS,
                invocation: PASS
            }
        );
        assert_eq!(
            cells(reading(true, false, &[], &[], ""), &[]),
            Cells {
                configured: FAIL,
                installed: PASS,
                invocation: PASS
            }
        );
        assert_eq!(
            cells(reading(false, false, &[], &[], ""), &[]),
            Cells {
                configured: FAIL,
                installed: PASS,
                invocation: PASS
            }
        );
        assert_eq!(
            cells(reading(false, false, &[], &[], ""), &seed),
            Cells {
                configured: MISSING,
                installed: UNCHECKED,
                invocation: UNCHECKED
            }
        );
        assert_eq!(
            cells(reading(true, true, &[], &[], "careful"), &[]),
            Cells {
                configured: PASS,
                installed: FAIL,
                invocation: PASS
            }
        );
        assert_eq!(
            cells(reading(false, false, &[], &[], "careful"), &seed),
            Cells {
                configured: MISSING,
                installed: UNCHECKED,
                invocation: UNCHECKED
            }
        );
        assert_eq!(
            cells(reading(true, true, &["typo"], &[], ""), &[]),
            Cells {
                configured: PASS,
                installed: PASS,
                invocation: FAIL
            }
        );
        assert_eq!(
            cells(reading(true, true, &[], &["lost"], ""), &[]),
            Cells {
                configured: PASS,
                installed: PASS,
                invocation: FAIL
            }
        );
    }

    fn reading_timed_out(exists: bool) -> ConfigReading {
        ConfigReading {
            tracked: Err("git ls-files --error-unmatch -- .config/agent-harness.toml".to_string()),
            ..reading(exists, false, &[], &[], "")
        }
    }

    // Whether git tracks the file is not known when git did not end in time: the configured cell is then not checked and the
    // remediation does not say to track the file, while the cells that do not read git are judged as ever. Failing example:
    // git answered that the file is not tracked (fail, and the fix says to place and track it). Passing example: git did not
    // answer (not checked, no fix). A file that does not exist fails whatever git did, since a timeout does not rescue it.
    #[test]
    fn a_timeout_of_git_leaves_the_configured_cell_not_checked_and_untracked_is_a_fail() {
        let untracked = reading(true, false, &[], &[], "");
        assert_eq!(
            cells_of(&untracked, &[]),
            Cells {
                configured: FAIL,
                installed: PASS,
                invocation: PASS
            }
        );
        assert!(remediation_of(&untracked, &[], FAIL).contains(config::load::CONFIG_REL));
        let timed_out = reading_timed_out(true);
        assert_eq!(
            cells_of(&timed_out, &[]),
            Cells {
                configured: UNCHECKED,
                installed: PASS,
                invocation: PASS
            }
        );
        assert!(remediation_of(&timed_out, &[], UNCHECKED).is_empty());
        assert_eq!(
            cells_of(
                &ConfigReading {
                    warning: "careful".to_string(),
                    ..reading_timed_out(true)
                },
                &[]
            ),
            Cells {
                configured: UNCHECKED,
                installed: FAIL,
                invocation: PASS
            }
        );
        assert_eq!(
            cells_of(&reading_timed_out(false), &[]),
            Cells {
                configured: FAIL,
                installed: PASS,
                invocation: PASS
            }
        );
        let seed = strings(&[config::load::CONFIG_REL]);
        assert_eq!(
            cells_of(&reading_timed_out(false), &seed),
            Cells {
                configured: MISSING,
                installed: UNCHECKED,
                invocation: UNCHECKED
            }
        );
        assert_eq!(
            evidence_of(&timed_out, "/work").get("tracked"),
            Some(&J::Null),
            "do not report an unknown value as false"
        );
    }

    fn outcomes(conds: &Conds, cell: &str) -> Vec<(String, Outcome, bool)> {
        conds
            .clone()
            .into_vec()
            .into_iter()
            .filter(|c| c.cell == cell)
            .map(|c| (c.id, c.outcome, !c.reason.is_empty()))
            .collect()
    }

    // Each condition falls on its own: an untracked file fails only `settings.tracked`; a git that did not end in time leaves
    // only that condition not checked, with the process as its reason; a file missing from the seed makes `settings.exists` `missing` with the
    // paths as its reason and leaves the loader and the keys not checked, each with a reason. Failing example: a condition
    // that falls with another cause (the file is tracked and a key is unknown, yet `settings.tracked` fails).
    #[test]
    fn each_condition_falls_on_its_own_cause() {
        let untracked = conds_of(&reading(true, false, &[], &[], ""), &[]);
        assert_eq!(
            outcomes(&untracked, "configured"),
            [
                ("settings.exists".to_string(), Outcome::Pass, false),
                ("settings.tracked".to_string(), Outcome::Fail, false)
            ]
        );
        let unknown_key = conds_of(&reading(true, true, &["typo"], &[], ""), &[]);
        assert!(
            outcomes(&unknown_key, "configured")
                .iter()
                .all(|(_, o, _)| *o == Outcome::Pass)
        );
        assert_eq!(
            outcomes(&unknown_key, "invocation"),
            [
                ("settings.unknown_keys".to_string(), Outcome::Fail, true),
                ("settings.unmapped_keys".to_string(), Outcome::Pass, false)
            ]
        );
        let timed_out = conds_of(&reading_timed_out(true), &[]);
        assert_eq!(
            outcomes(&timed_out, "configured"),
            [
                ("settings.exists".to_string(), Outcome::Pass, false),
                ("settings.tracked".to_string(), Outcome::NotChecked, true)
            ]
        );
        let seed = strings(&[config::load::CONFIG_REL]);
        let absent = conds_of(&reading(false, false, &[], &[], ""), &seed);
        assert_eq!(
            outcomes(&absent, "configured"),
            [
                ("settings.exists".to_string(), Outcome::Missing, true),
                ("settings.tracked".to_string(), Outcome::NotChecked, true)
            ]
        );
        assert!(
            outcomes(&absent, "installed")
                .iter()
                .all(|(_, o, reason)| *o == Outcome::NotChecked && *reason)
        );
        assert!(
            outcomes(&absent, "invocation")
                .iter()
                .all(|(_, o, reason)| *o == Outcome::NotChecked && *reason)
        );
    }

    // The remediation takes the first case that holds. Every case gives a different sentence, none when all is well, and
    // the warning of the loader is returned as it is.
    #[test]
    fn remediation_takes_the_first_case_that_holds() {
        let seed = strings(&[config::load::CONFIG_REL]);
        let all_wrong = reading(false, false, &["typo"], &["lost"], "careful");
        let unknown = remediation_of(&all_wrong, &seed, FAIL);
        assert!(unknown.contains("typo"));
        let unmapped = remediation_of(&reading(false, false, &[], &["lost"], "careful"), &seed, FAIL);
        assert!(unmapped.contains("lost") && !unmapped.contains("typo"));
        let absent = remediation_of(&reading(false, false, &[], &[], "careful"), &seed, MISSING);
        assert!(absent.contains(config::load::CONFIG_REL));
        assert_ne!(absent, "careful");
        assert_eq!(
            remediation_of(&reading(true, true, &[], &[], "careful"), &[], PASS),
            "careful"
        );
        let place = remediation_of(&reading(true, false, &[], &[], ""), &[], FAIL);
        assert!(place.contains(config::load::CONFIG_REL));
        let sentences = [&unknown, &unmapped, &absent, &place];
        for (i, a) in sentences.iter().enumerate() {
            assert!(sentences[i + 1..].iter().all(|b| a != b));
        }
        assert!(remediation_of(&reading(true, true, &[], &[], ""), &[], PASS).is_empty());
    }

    // The cells that are not checked each have a reason, and no other cell does (falsifying: a cell without a reason fails
    // T03; passing: the two cells that `cells_of` leaves unchecked are the two that have a reason).
    #[test]
    fn the_cells_left_unchecked_have_a_reason() {
        let seed = strings(&[config::load::CONFIG_REL]);
        let cells = cells_of(&reading(false, false, &[], &[], ""), &seed);
        assert_eq!(
            cells,
            Cells {
                configured: MISSING,
                installed: UNCHECKED,
                invocation: UNCHECKED
            }
        );
        let reasons = not_checked_reasons();
        assert!(reasons.get("configured").is_none());
        assert!(reasons.get("installed").is_some() && reasons.get("invocation").is_some());
    }
}
