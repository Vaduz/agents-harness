//! C35: the code size check (`harness size`).
//!
//! What it looks at is the same three things as C34 (the settings, the tools, whether the tool starts), plus the step of
//! `[git.pre_commit] steps` that runs the check in a derived repository. The limits are not looked at: a value of the wrong type
//! falls back to its default and T02 reports it. A tool that is missing is `missing` (the machine is not to blame), and a step
//! that is missing is `missing` too (the repository chose it), so a clone with a language and no step is `partial`.
//!
//! - `decls` — the declarations of the conditions and the sentences of their exceptions.
//! - `step` — finding the step that runs `size`.

mod decls;
mod step;
#[cfg(test)]
mod tests;

use crate::agents::doctor::common::cell::timed_out_cell_after;
use crate::agents::doctor::common::draft::Draft;
use crate::agents::doctor::common::{is_harness, root};
use crate::agents::doctor::conditions::conds::{Conds, Outcome};
use crate::agents::doctor::row::{Origin, Row};
use crate::agents::doctor::words::{list, notes};
use crate::languages::size::{self as sizes, Size};
use crate::languages::tools::Answer;
use crate::pyjson::value::Json as J;
use crate::size::tools::{self, Inspection, PROBE_TIMEOUT};
use crate::{here, msg};

use super::language_tools::{self, Stop, put_languages, stopped_row};
use super::pre_commit::{PreCommitSettings, pre_commit_settings};
use super::tools::put_install_launchable;
pub use decls::DECLS;
use decls::{
    ARGS_VALID, EXEMPT_VALID, HAS_LANGUAGE_INSTALLED, HAS_LANGUAGE_INVOCATION, LANGUAGE_TOOLS, LANGUAGE_WORKS,
    NO_LANGUAGE, STEP_PRESENT,
};

/// Why the tools are not looked up. `None` if they are to be looked up. Turning off comes first.
fn stop_reason(enabled: bool, active: &[&Size]) -> Option<Stop> {
    language_tools::stop_reason(
        enabled,
        !active.is_empty(),
        || msg!("doctor.c35.disabled", "[size] enabled = false（設定で無効）"),
        NO_LANGUAGE.reason,
    )
}

/// The paths of the rows of `[size.exempt]` that have no reason (empty, or not a string).
fn exempt_without_reason() -> Vec<String> {
    sizes::exempt()
        .into_iter()
        .filter(|(_, reason)| reason.trim().is_empty())
        .map(|(path, _)| path)
        .collect()
}

/// Puts the conditions of the settings cell (`exempt.valid`, `args.valid`) and the sentences for what is wrong.
fn put_config(draft: &mut Draft) {
    let bad_exempt = exempt_without_reason();
    if bad_exempt.is_empty() {
        draft.conds.put(&EXEMPT_VALID, "", Outcome::Pass, "");
    } else {
        let why = msg!(
            "doctor.c35.bad_exempt",
            "[size.exempt] に理由の無い行がある。空でない文字列で理由を書く: {paths}",
            paths = list(&bad_exempt)
        );
        draft.conds.put(&EXEMPT_VALID, "", Outcome::Fail, why.as_str());
        draft.notes.push(why);
    }
    let bad_args = sizes::languages_with_bad_args();
    if bad_args.is_empty() {
        draft.conds.put(&ARGS_VALID, "", Outcome::Pass, "");
    } else {
        let why = msg!(
            "doctor.c35.bad_args",
            "[size.<言語>] の args に文字列でない要素がある。文字列だけを書く: {languages}",
            languages = list(&bad_args)
        );
        draft.conds.put(&ARGS_VALID, "", Outcome::Fail, why.as_str());
        draft.notes.push(why);
    }
}

/// Puts the condition of the step in a derived repository. A clone that does not run the steps (switched off, or no step is
/// written) leaves it not checked: C13 says that `steps` is empty, and this item does not say it twice.
fn put_step(draft: &mut Draft) {
    if is_harness() {
        return;
    }
    let PreCommitSettings { enabled, steps, .. } = pre_commit_settings();
    draft
        .evidence
        .set("steps", J::Array(super::pre_commit::step_ids(&steps)));
    if !enabled {
        draft.put_not_checked(&STEP_PRESENT, "", "pre_commit_off", "");
    } else if steps.is_empty() {
        draft.put_not_checked(&STEP_PRESENT, "", "no_steps", "");
    } else if step::has_size_step(&steps) {
        draft.conds.put(&STEP_PRESENT, "", Outcome::Pass, "");
    } else {
        draft.conds.put_exc(&STEP_PRESENT, "", "no_step", step::STEP_TO_ADD);
        draft.notes.push(msg!(
            "doctor.c35.no_step",
            "commit 前に上限を超えるコードを止めるには、[git.pre_commit] steps に size の step を追加する: {step}",
            step = step::STEP_TO_ADD
        ));
    }
}

/// One language as looked at: the table row, the install command of what is missing (empty when nothing is), and what was found.
struct Seen {
    spec: &'static Size,
    hint: String,
    found: Inspection,
}

/// Puts the conditions of the languages and returns whether a cut-off query leaves the invocation cell not checked. A language that
/// needs no tool has no condition of its own (nothing is asked of it).
fn put_language_conditions(draft: &mut Draft, seen: &[Seen]) -> bool {
    let needed: Vec<language_tools::Seen> = seen
        .iter()
        .filter(|one| one.found.needed)
        .map(|one| language_tools::Seen {
            name: one.spec.name,
            tool: tools::tool_name(one.spec),
            hint: &one.hint,
            answer: one.found.answer.as_ref(),
        })
        .collect();
    put_languages(&mut draft.conds, &LANGUAGE_TOOLS, &LANGUAGE_WORKS, &needed)
}

/// Looks at the tools of every active language and puts what was found: the conditions, the evidence and the sentences.
fn put_tools(draft: &mut Draft, active: &[&'static Size]) {
    draft.conds.put(&HAS_LANGUAGE_INSTALLED, "", Outcome::Pass, "");
    draft.conds.put(&HAS_LANGUAGE_INVOCATION, "", Outcome::Pass, "");
    let seen: Vec<Seen> = active
        .iter()
        .map(|spec| {
            let found = tools::inspect(root(), spec);
            Seen {
                spec,
                hint: tools::install_hint(&found.missing),
                found,
            }
        })
        .collect();
    let mut works = Vec::new();
    let mut cut_off = Vec::new();
    for one in &seen {
        match &one.found.answer {
            Some(Answer::Works) => works.push(one.spec.name),
            Some(Answer::Fails(note)) => draft.notes.push(note.clone()),
            Some(Answer::CutOff) => cut_off.push(tools::tool_name(one.spec)),
            None => {}
        }
    }
    let hints: Vec<&str> = seen
        .iter()
        .filter(|one| !one.hint.is_empty())
        .map(|one| one.hint.as_str())
        .collect();
    let mut missing = J::obj();
    for one in seen.iter().filter(|one| !one.hint.is_empty()) {
        missing.set(one.spec.name, J::strings(&tools::missing_names(&one.found.missing)));
    }
    draft.evidence.set("missing", missing).set("works", J::strings(&works));
    if !hints.is_empty() {
        draft.notes.push(msg!(
            "doctor.c35.missing_tools",
            "コードの大きさの計測に必要なツールが足りない。インストールする: {install}",
            install = hints.join(" && ")
        ));
    }
    if put_language_conditions(draft, &seen) {
        timed_out_cell_after(&mut draft.evidence, "invocation", &cut_off.join(", "), PROBE_TIMEOUT);
    }
}

/// The evidence that does not depend on what the tools answered: the runner, the settings, and the languages.
fn base_evidence(enabled: bool, active: &[&Size]) -> J {
    let mut limits = J::obj();
    for spec in sizes::SIZES {
        let one = sizes::limits(spec.name);
        let number = |limit: Option<usize>| limit.map_or(J::Null, |limit| J::from(limit as i64));
        let mut row = J::obj();
        row.set("fileLines", number(one.file_lines))
            .set("functionLines", number(one.function_lines))
            .set("arguments", number(one.arguments));
        limits.set(spec.name, row);
    }
    let mut evidence = J::obj();
    evidence
        .set("runner", crate::agents::doctor::common::spawn::own_command("size"))
        .set("enabled", enabled)
        .set(
            "active",
            J::strings(&active.iter().map(|spec| spec.name).collect::<Vec<_>>()),
        )
        .set(
            "known",
            J::strings(&sizes::SIZES.iter().map(|spec| spec.name).collect::<Vec<_>>()),
        )
        .set("limits", limits)
        .set(
            "exempt",
            J::strings(&sizes::exempt().into_iter().map(|(path, _)| path).collect::<Vec<_>>()),
        );
    evidence
}

/// C35: which languages' code size is measured here, whether their tools exist and start, and whether a derived repository runs
/// the check before a commit. Written as a defect when the settings are broken, `missing` for a tool that is not installed (with
/// the install command) and for a step that is not there, and `skipped` when no language is present.
pub fn check_c35() -> Vec<Row> {
    let origin: Origin = here!("check_c35");
    let enabled = sizes::enabled();
    let active = sizes::active(root());
    let mut draft = Draft::of(Conds::new(DECLS), base_evidence(enabled, &active));
    put_config(&mut draft);
    put_install_launchable(&mut draft);
    if let Some(stop) = stop_reason(enabled, &active) {
        return vec![stopped_row(
            "C35",
            (&HAS_LANGUAGE_INSTALLED, &HAS_LANGUAGE_INVOCATION),
            origin,
            draft,
            stop,
        )];
    }
    put_step(&mut draft);
    put_tools(&mut draft, &active);
    let remediation = notes(&draft.notes);
    vec![draft.row("C35", origin).remediation(remediation)]
}
