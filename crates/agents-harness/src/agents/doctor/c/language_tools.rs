//! The conditions of the tools of a language, which C34 (coverage) and C35 (code size) declare in the same shape: the declarations,
//! the exceptions and their sentences, and the code that puts them into a row. What differs between the items is the sentence that
//! names what is measured, and the limit of the version query; the item gives those and nothing else.
//!
//! C32 (the linter) is not built here. Its conditions have other ids (`installed.has_target`, `tool`), another label of the
//! runtime values (`linter`), another argument for the install step, an exception (`tool_missing`) that takes no argument, and a
//! sentence of its own for each exception, so a builder for it would take every field as a parameter and be a `Decl` written out.

use crate::agents::doctor::common::cell::timed_out_reason_after_in;
use crate::agents::doctor::common::draft::Draft;
use crate::agents::doctor::conditions::conds::{Conds, Outcome};
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Exc, Per, Reach};
use crate::agents::doctor::conditions::words::{Arg, Label};
use crate::agents::doctor::row::{self, FAIL, Origin, Row};
use crate::agents::doctor::words::notes;
use crate::i18n::{self, Lang};
use crate::languages::tools::Answer;
use crate::msg_in;

/// The sentence of a condition, or of a reason, for the display language and its one argument.
pub(super) type Sentence = fn(Lang, &str) -> String;

fn not_installed_reason(lang: Lang, hint: &str) -> String {
    msg_in!(
        lang,
        "doctor.c_language.cond.not_installed",
        "ツールが足りない（{hint}）",
        hint = hint
    )
}

fn tool_missing_reason(lang: Lang, hint: &str) -> String {
    msg_in!(
        lang,
        "doctor.c_language.cond.tool_missing",
        "計測に必要なツールが足りないので、すべては動かない（{hint}）",
        hint = hint
    )
}

fn cut_off_elsewhere_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.c_language.cond.cut_off_elsewhere",
        "別の言語のツールのバージョンを表示するコマンドが制限時間内に終わらなかったので、確認していない"
    )
}

fn probe_timed_out_reason<const SECONDS: u64>(lang: Lang, tool: &str) -> String {
    timed_out_reason_after_in(lang, tool, SECONDS)
}

/// The exception of the `tools` condition: something the language needs is not there. The argument is the install command.
const NOT_INSTALLED: Exc = Exc {
    name: "not_installed",
    outcome: Outcome::Missing,
    arg: Arg::InstallCommand,
    reason: not_installed_reason,
};

/// The exceptions of the `works` condition, in the order they are shown: something the language needs is not there (the tool itself
/// may have started), and the version query of another language was cut off.
const TOOL_MISSING: Exc = Exc {
    name: "tool_missing",
    outcome: Outcome::Missing,
    arg: Arg::InstallCommand,
    reason: tool_missing_reason,
};

const CUT_OFF_ELSEWHERE: Exc = Exc {
    name: "cut_off_elsewhere",
    outcome: Outcome::NotChecked,
    arg: Arg::None,
    reason: cut_off_elsewhere_reason,
};

/// The exception of the installed and invocation conditions that look at the languages: there is no language, so there is nothing
/// to look up. It is only reached when the settings cell is already `fail` (otherwise the item is `skipped` and has no
/// conditions). `reason` is the sentence of the item, which says what makes a language present.
pub(super) const fn no_language(reason: Sentence) -> Exc {
    Exc {
        name: "no_language",
        outcome: Outcome::NotChecked,
        arg: Arg::None,
        reason,
    }
}

/// The condition of the installed cell that a language is present. `exceptions` is `[no_language(..)]` of the item.
pub(super) const fn has_language_installed(text: Sentence, exceptions: &'static [Exc]) -> Decl {
    Decl {
        id: "installed.has_language",
        cell: CellOf::One("installed"),
        per: Per::One,
        text,
        exceptions,
        reach: Reach::Always,
    }
}

/// The condition of the invocation cell that a language is present. `exceptions` is `[no_language(..)]` of the item.
pub(super) const fn has_language_invocation(text: Sentence, exceptions: &'static [Exc]) -> Decl {
    Decl {
        id: "invocation.has_language",
        cell: CellOf::One("invocation"),
        per: Per::One,
        text,
        exceptions,
        reach: Reach::Always,
    }
}

/// The condition of the installed cell that every tool a language needs is there: one for each language.
pub(super) const fn language_tools(text: Sentence) -> Decl {
    Decl {
        id: "tools",
        cell: CellOf::One("installed"),
        per: Per::Runtime(Label::Language),
        text,
        exceptions: &[NOT_INSTALLED],
        reach: Reach::Always,
    }
}

/// The condition of the invocation cell that the measuring tool of a language starts when asked its version: one for each language.
/// It is also `missing` when anything the language needs is not there, even if the tool itself started; when a version query of
/// another language was cut off, it is not checked instead, because a cut-off query leaves the cell not checked also when tools
/// are missing. `SECONDS` is the limit of the item's version query.
pub(super) const fn language_works<const SECONDS: u64>(text: Sentence) -> Decl {
    Decl {
        id: "works",
        cell: CellOf::One("invocation"),
        per: Per::Runtime(Label::Language),
        text,
        exceptions: &[
            TOOL_MISSING,
            CUT_OFF_ELSEWHERE,
            Exc {
                name: "timed_out",
                outcome: Outcome::NotChecked,
                arg: Arg::Tool,
                reason: probe_timed_out_reason::<SECONDS>,
            },
        ],
        reach: Reach::Always,
    }
}

/// One language as looked at: its name, the tool as the reader would type it (for the reason of a cut-off), the install command of
/// what is missing (empty when nothing is), and the answer of its version query (none when the tool did not resolve).
pub(super) struct Seen<'a> {
    pub name: &'a str,
    pub tool: &'a str,
    pub hint: &'a str,
    pub answer: Option<&'a Answer>,
}

/// Puts the conditions of the languages (`tools` and `works` are the item's declarations) and returns whether a cut-off query leaves
/// the invocation cell not checked. A fault of a version query counts, so a cut-off one of another language does not hide it. With
/// no fault, a cut-off query leaves the cell not checked, also when tools are missing, so a language with something missing is not
/// checked either.
pub(super) fn put_languages(conds: &mut Conds, tools: &'static Decl, works: &'static Decl, seen: &[Seen]) -> bool {
    let answers = || seen.iter().filter_map(|one| one.answer);
    let fails = answers().any(|answer| matches!(answer, Answer::Fails(_)));
    let cut = answers().any(|answer| matches!(answer, Answer::CutOff));
    let all_cut_off = !fails && cut;
    for one in seen {
        if one.hint.is_empty() {
            conds.put(tools, one.name, Outcome::Pass, "");
        } else {
            conds.put_exc(tools, one.name, "not_installed", one.hint);
        }
        match one.answer {
            Some(Answer::Fails(note)) => conds.put(works, one.name, Outcome::Fail, note.as_str()),
            Some(Answer::CutOff) => conds.put_exc(works, one.name, "timed_out", one.tool),
            _ if !one.hint.is_empty() => conds.put_exc(
                works,
                one.name,
                if all_cut_off {
                    "cut_off_elsewhere"
                } else {
                    "tool_missing"
                },
                one.hint,
            ),
            _ => conds.put(works, one.name, Outcome::Pass, ""),
        }
    }
    all_cut_off
}

/// Why the tools are not looked up: the item is switched off in the settings (`Off`: the item is `disabled`), or no language is
/// present (`NoLanguage`: the item is `skipped`, or a defect when the settings are broken).
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Stop {
    Off(String),
    NoLanguage(String),
}

/// Why the tools are not looked up. `None` if they are to be looked up. Turning off comes first. `off` is the sentence of the item
/// for being switched off, and `no_language` its reason for having no language.
pub(super) fn stop_reason(
    enabled: bool,
    has_language: bool,
    off: fn() -> String,
    no_language: Sentence,
) -> Option<Stop> {
    if !enabled {
        return Some(Stop::Off(off()));
    }
    if !has_language {
        return Some(Stop::NoLanguage(no_language(i18n::language::current(), "")));
    }
    None
}

/// The row when the tools are not looked up (`id` is the item). Off in the settings is `disabled`. With no language the item is
/// `skipped`, unless the settings are already a defect (`configured` is fail): then it is a defect that leaves the installed and
/// invocation cells unchecked with the reason (nothing to look up). `installed` and `invocation` are the conditions that a language
/// is present.
pub(super) fn stopped_row(
    id: &str,
    (installed, invocation): (&'static Decl, &'static Decl),
    origin: Origin,
    mut draft: Draft,
    stop: Stop,
) -> Row {
    match stop {
        Stop::Off(reason) => row::disabled(id, &reason, Some(draft.evidence), origin),
        Stop::NoLanguage(reason) if draft.conds.verdict("configured") == FAIL => {
            draft.put_not_checked(installed, "", "no_language", "");
            draft.put_not_checked(invocation, "", "no_language", "");
            draft.evidence.set("reason", reason);
            let remediation = notes(&draft.notes);
            draft.row(id, origin).remediation(remediation)
        }
        Stop::NoLanguage(reason) => row::skipped(id, &reason, Some(draft.evidence), origin),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::doctor::conditions::decl::fixed_pass;
    use crate::agents::doctor::row::{MISSING, NOT_CHECKED, PASS, State, UNCHECKED, Verdict, item_state};
    use crate::here;

    fn text(_: Lang, _: &str) -> String {
        "x".to_string()
    }

    static TOOLS: Decl = language_tools(text);
    static WORKS: Decl = language_works::<7>(text);
    const NONE: Exc = no_language(text);
    static HAS_INSTALLED: Decl = has_language_installed(text, &[NONE]);
    static HAS_INVOCATION: Decl = has_language_invocation(text, &[NONE]);
    static SETTINGS: Decl = fixed_pass("settings", "configured", &[]);
    static ALL: &[&Decl] = &[&SETTINGS, &HAS_INSTALLED, &TOOLS, &HAS_INVOCATION, &WORKS];

    fn seen<'a>(name: &'a str, hint: &'a str, answer: Option<&'a Answer>) -> Seen<'a> {
        Seen {
            name,
            tool: "tool",
            hint,
            answer,
        }
    }

    fn cells(rows: &[Seen]) -> (Verdict, Verdict, bool) {
        let mut conds = Conds::new(ALL);
        let cut_off = put_languages(&mut conds, &TOOLS, &WORKS, rows);
        (conds.verdict("installed"), conds.verdict("invocation"), cut_off)
    }

    // The invocation cell follows the answer and what is missing: a tool that started with something else missing is still
    // `missing`, a tool that cannot be asked is `missing`, a cut-off query leaves the cell not checked, and a fault outranks all of
    // them.
    #[test]
    fn the_invocation_cell_follows_the_answer_and_what_is_missing() {
        // Passing example: nothing is missing and the tool started.
        assert_eq!(cells(&[seen("a", "", Some(&Answer::Works))]), (PASS, PASS, false));
        // The tool started and something else is missing.
        assert_eq!(
            cells(&[seen("a", "install x", Some(&Answer::Works))]),
            (MISSING, MISSING, false)
        );
        // The tool cannot be asked.
        assert_eq!(cells(&[seen("a", "install x", None)]), (MISSING, MISSING, false));
        // Cut off, with something missing: not checked.
        assert_eq!(
            cells(&[seen("a", "install x", Some(&Answer::CutOff))]),
            (MISSING, UNCHECKED, true)
        );
        assert_eq!(cells(&[seen("a", "", Some(&Answer::CutOff))]), (PASS, UNCHECKED, true));
        // A fault: fail.
        assert_eq!(
            cells(&[seen("a", "install x", Some(&Answer::Fails("壊れている".to_string())))]),
            (MISSING, FAIL, false)
        );
    }

    // With two languages the cut-off of one makes the missing tool of the other not checked, and a fault of one is not hidden by
    // the cut-off of the other.
    #[test]
    fn a_cut_off_of_one_language_reaches_the_other_unless_there_is_a_fault() {
        let cut = seen("a", "", Some(&Answer::CutOff));
        let absent = seen("b", "install y", None);
        assert_eq!(cells(&[cut, absent]), (MISSING, UNCHECKED, true));
        let cut = seen("a", "", Some(&Answer::CutOff));
        let fault = Answer::Fails("x".to_string());
        let broken = seen("b", "", Some(&fault));
        assert_eq!(cells(&[cut, broken]), (PASS, FAIL, false));
    }

    // The builders give the ids, cells and labels that docs/doctor.md and the ids of the rows are made from, and the exceptions in the
    // order they are shown. They are called here at run time, as the statics of the items call them at compile time.
    #[test]
    fn the_builders_give_the_ids_cells_labels_and_exceptions_the_documents_follow() {
        let shape = |decl: &Decl| {
            let per = match decl.per {
                Per::One => "",
                Per::Runtime(Label::Language) => "言語",
                Per::Runtime(_) => "other label",
                Per::Fixed(_) => "fixed",
            };
            let names: Vec<&str> = decl.exceptions.iter().map(|exc| exc.name).collect();
            (decl.id, decl.cell, per, names)
        };
        let none = no_language(text);
        assert_eq!(none.name, "no_language");
        assert_eq!(none.outcome, Outcome::NotChecked);
        let (installed, invocation) = (has_language_installed(text, &[]), has_language_invocation(text, &[]));
        assert_eq!(
            shape(&installed),
            ("installed.has_language", CellOf::One("installed"), "", vec![])
        );
        assert_eq!(
            shape(&invocation),
            ("invocation.has_language", CellOf::One("invocation"), "", vec![])
        );
        assert_eq!(
            shape(&language_tools(text)),
            ("tools", CellOf::One("installed"), "言語", vec!["not_installed"])
        );
        assert_eq!(
            shape(&language_works::<7>(text)),
            (
                "works",
                CellOf::One("invocation"),
                "言語",
                vec!["tool_missing", "cut_off_elsewhere", "timed_out"]
            )
        );
    }

    // The sentence of each exception comes out in both languages, and the limit of the version query is the item's.
    #[test]
    fn the_exceptions_say_the_hint_and_the_item_limit() {
        let reason = |decl: &Decl, name: &str, arg: &str| {
            let exc = decl.exceptions.iter().find(|exc| exc.name == name).expect("exception");
            (exc.reason)(Lang::Ja, arg)
        };
        assert!(reason(&TOOLS, "not_installed", "mise install x").contains("mise install x"));
        assert!(reason(&WORKS, "tool_missing", "mise install x").contains("mise install x"));
        assert!(reason(&WORKS, "cut_off_elsewhere", "").contains("別の言語"));
        let timed_out = reason(&WORKS, "timed_out", "cargo");
        assert!(timed_out.contains("cargo") && timed_out.contains('7'), "{timed_out}");
    }

    // Switched off in the settings is `disabled`. With no language the item is `skipped` when the settings are sound and a defect
    // (the other cells not checked, with the reason) when they are broken.
    #[test]
    fn a_stopped_row_is_disabled_skipped_or_a_defect_by_the_cause() {
        let origin = here!("tests");
        // The conditions of the settings cell: all pass, or one fails. `notes` are the sentences the item has by then.
        let settings = |ok: bool, notes: &[&str]| {
            let mut draft = Draft::new(ALL);
            draft.conds.check(&SETTINGS, "", ok);
            draft.notes = notes.iter().map(|note| (*note).to_string()).collect();
            draft
        };
        let both = (&HAS_INSTALLED, &HAS_INVOCATION);
        let off = stopped_row("X", both, origin, settings(true, &[]), Stop::Off("off".to_string()));
        assert_eq!(item_state(&off), State::Disabled);
        assert!(off.conditions.is_empty());
        let skipped = stopped_row(
            "X",
            both,
            origin,
            settings(true, &[]),
            Stop::NoLanguage("none".to_string()),
        );
        assert_eq!(item_state(&skipped), State::Skipped);
        let broken = stopped_row(
            "X",
            both,
            origin,
            settings(false, &["x"]),
            Stop::NoLanguage("none".to_string()),
        );
        assert_eq!(item_state(&broken), State::Defect);
        assert_eq!(
            (broken.configured, broken.installed, broken.invocation),
            (FAIL, UNCHECKED, UNCHECKED)
        );
        assert!(broken.remediation.contains('x'));
        assert!(
            broken
                .evidence
                .get(NOT_CHECKED)
                .and_then(|reasons| reasons.get("installed"))
                .is_some()
        );
    }

    #[test]
    fn the_stop_reason_is_off_first_then_no_language() {
        let off = || "off".to_string();
        assert_eq!(stop_reason(false, false, off, text), Some(Stop::Off("off".to_string())));
        assert_eq!(stop_reason(false, true, off, text), Some(Stop::Off("off".to_string())));
        assert_eq!(
            stop_reason(true, false, off, text),
            Some(Stop::NoLanguage("x".to_string()))
        );
        assert_eq!(stop_reason(true, true, off, text), None);
    }
}
