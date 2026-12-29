//! C34: the test coverage guard (`harness coverage`).
//!
//! - `step` — finding a `coverage` step that stands for the tests and lacks `--always`. It is a note, not a condition: doctor
//!   cannot know whether something else runs the tests.

mod step;

use std::path::Path;

use crate::agents::doctor::common::cell::timed_out_cell_after;
use crate::agents::doctor::common::draft::Draft;
use crate::agents::doctor::common::{is_harness, root};
use crate::agents::doctor::conditions::conds::{Conds, Outcome};
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Exc, Per, Reach};
use crate::agents::doctor::row::{Origin, Row};
use crate::agents::doctor::words::{list, notes};
use crate::config::value::Value;
use crate::coverage::{measure, scope};
use crate::i18n::Lang;
use crate::languages::tools::{Answer, ask_version};
use crate::languages::{self, coverage::Coverage};
use crate::pyjson::value::Json as J;
use crate::{here, msg, msg_in};

use super::language_tools::{
    self, Seen, Stop, has_language_installed, has_language_invocation, language_tools, language_works, no_language,
    put_languages, stopped_row,
};
use super::pre_commit::{PreCommitSettings, pre_commit_settings};
use super::tools::{
    HARNESS_TOOLS_REL, INSTALL_LAUNCHABLE, TOOL_DECLARED, declared_tools, put_install_launchable, undeclared_problem,
};

/// How long starting the measuring tool to ask its version may take (seconds).
const PROBE_TIMEOUT: u64 = 20;

fn no_language_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.c34.no_language",
        "カバレッジを計測する言語のマーカーのファイル（Rust は Cargo.toml）を、git が 1 件も追跡していない"
    )
}

fn has_language_text(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.c34.cond.has_language",
        "カバレッジを計測する言語のマーカーのファイルを git が追跡している"
    )
}

/// The exception of the installed and invocation conditions that look at the languages: no language marker is tracked, so there
/// is nothing to look up.
const NO_LANGUAGE: Exc = no_language(no_language_reason);

static EXCLUDE_READABLE: Decl = Decl {
    id: "exclude.readable",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c34.cond.exclude",
            "[coverage] exclude の正規表現が、すべて正しい"
        )
    },
    exceptions: &[],
    reach: Reach::Always,
};

static MIN_CHANGED_VALID: Decl = Decl {
    id: "min_changed.valid",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c34.cond.min_changed",
            "[coverage] min_changed が 0 から 100 までの整数"
        )
    },
    exceptions: &[],
    reach: Reach::Always,
};

static MIN_LINES_VALID: Decl = Decl {
    id: "min_lines.valid",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c34.cond.min_lines",
            "[coverage] min_lines が 0 以上の整数"
        )
    },
    exceptions: &[],
    reach: Reach::Always,
};

static HAS_LANGUAGE_INSTALLED: Decl = has_language_installed(has_language_text, &[NO_LANGUAGE]);

static LANGUAGE_TOOLS: Decl = language_tools(|lang, language| {
    msg_in!(
        lang,
        "doctor.c34.cond.tools",
        "{language} のカバレッジの計測に必要なツールがすべてある",
        language = language
    )
});

static HAS_LANGUAGE_INVOCATION: Decl = has_language_invocation(has_language_text, &[NO_LANGUAGE]);

static LANGUAGE_WORKS: Decl = language_works::<PROBE_TIMEOUT>(|lang, language| {
    msg_in!(
        lang,
        "doctor.c34.cond.works",
        "{language} のカバレッジを計測するツールが、バージョンの表示を求めると起動する",
        language = language
    )
});

/// The declarations of C34, in the order they are shown.
pub static DECLS: &[&Decl] = &[
    &TOOL_DECLARED,
    &EXCLUDE_READABLE,
    &MIN_CHANGED_VALID,
    &MIN_LINES_VALID,
    &INSTALL_LAUNCHABLE,
    &HAS_LANGUAGE_INSTALLED,
    &LANGUAGE_TOOLS,
    &HAS_LANGUAGE_INVOCATION,
    &LANGUAGE_WORKS,
];

/// What is wrong with the settings: the tools of the table that are not declared, why the regular expression of `exclude` cannot
/// be read, and whether each number is in its range.
struct ConfigChecks<'a> {
    undeclared: Vec<&'a str>,
    bad_exclude: Option<String>,
    min_changed_ok: bool,
    min_lines_ok: bool,
}

fn config_checks<'a>(
    declared: &[String],
    exclude: &[String],
    min_changed: Option<i64>,
    min_lines: Option<i64>,
) -> ConfigChecks<'a> {
    ConfigChecks {
        undeclared: languages::coverage::COVERAGES
            .iter()
            .map(|spec| spec.mise_tool)
            .filter(|tool| !declared.iter().any(|name| name == tool))
            .collect(),
        bad_exclude: scope::Scope::new(exclude).err(),
        min_changed_ok: min_changed.is_some_and(|value| (0..=100).contains(&value)),
        min_lines_ok: min_lines.is_some_and(|value| value >= 0),
    }
}

/// The sentences for the settings that are broken: tools not declared, an unreadable regular expression, and a number
/// outside its range. Empty when the settings are sound.
fn config_problems(
    declared: &[String],
    exclude: &[String],
    min_changed: Option<i64>,
    min_lines: Option<i64>,
) -> Vec<String> {
    let checks = config_checks(declared, exclude, min_changed, min_lines);
    let mut problems = Vec::new();
    if !checks.undeclared.is_empty() {
        problems.push(undeclared_problem(&list(&checks.undeclared)));
    }
    if let Some(why) = &checks.bad_exclude {
        problems.push(msg!(
            "doctor.c34.bad_exclude",
            "[coverage] exclude の正規表現が正しくないので、直す: {why}",
            why = why
        ));
    }
    if !checks.min_changed_ok {
        problems.push(msg!(
            "doctor.c34.bad_min_changed",
            "[coverage] min_changed には 0 から 100 までの整数を書く"
        ));
    }
    if !checks.min_lines_ok {
        problems.push(msg!(
            "doctor.c34.bad_min_lines",
            "[coverage] min_lines には 0 以上の整数を書く"
        ));
    }
    problems
}

/// Puts the conditions of the settings cell into `conds` (the ones `config_problems` tells in sentences).
fn put_config_conditions(
    conds: &mut Conds,
    declared: &[String],
    exclude: &[String],
    min_changed: Option<i64>,
    min_lines: Option<i64>,
) {
    let checks = config_checks(declared, exclude, min_changed, min_lines);
    let mut tools: Vec<&str> = languages::coverage::COVERAGES
        .iter()
        .map(|spec| spec.mise_tool)
        .collect();
    tools.sort_unstable();
    tools.dedup();
    for tool in tools {
        conds.check(&TOOL_DECLARED, tool, !checks.undeclared.contains(&tool));
    }
    match &checks.bad_exclude {
        Some(why) => conds.put(&EXCLUDE_READABLE, "", Outcome::Fail, why.as_str()),
        None => conds.put(&EXCLUDE_READABLE, "", Outcome::Pass, ""),
    }
    conds.check(&MIN_CHANGED_VALID, "", checks.min_changed_ok);
    conds.check(&MIN_LINES_VALID, "", checks.min_lines_ok);
}

/// The sentence for a measuring tool that cannot be started.
fn cannot_start(tool: &str, err: &std::io::Error) -> String {
    msg!(
        "doctor.c34.probe_spawn",
        "{tool} を起動できない。ツールを入れ直す: {err}",
        tool = tool,
        err = err
    )
}

/// Why the tools are not looked up. `None` if they are to be looked up. Turning off comes first.
fn stop_reason(enabled: bool, active: &[&Coverage]) -> Option<Stop> {
    language_tools::stop_reason(
        enabled,
        !active.is_empty(),
        || msg!("doctor.c34.disabled", "[coverage] enabled = false（設定で無効）"),
        no_language_reason,
    )
}

/// Puts the conditions of the languages and returns whether a cut-off query leaves the invocation cell not checked. Each language
/// has the install command when something is missing (empty otherwise) and the answer of its version query (none when the tool did
/// not resolve).
fn put_language_conditions(conds: &mut Conds, per_language: &[(&str, String, Option<Answer>)]) -> bool {
    let seen: Vec<Seen> = per_language
        .iter()
        .map(|(name, hint, answer)| Seen {
            name,
            tool: languages::coverage::COVERAGES
                .iter()
                .find(|spec| spec.name == *name)
                .map_or("", |spec| spec.tool),
            hint,
            answer: answer.as_ref(),
        })
        .collect();
    put_languages(conds, &LANGUAGE_TOOLS, &LANGUAGE_WORKS, &seen)
}

/// The note for a derived repository whose checks before a commit run `coverage` without `--always` and nothing else that
/// runs the tests. The harness repository, and a clone that does not run the steps, have none.
fn step_note(harness: bool, enabled: bool, steps: &[Value]) -> Option<String> {
    (!harness && enabled && step::lacks_always(steps)).then(|| {
        msg!(
            "doctor.c34.no_always",
            "[git.pre_commit] steps の coverage の step に --always が無いので、.rs の行を足さない commit と CI ではテストを実行しない。この step がテストの実行を兼ねるなら、コマンドに --always を足す。ほかの step がテストを実行するなら、何もしなくてよい"
        )
    })
}

/// C34: which languages' coverage is measured here, whether their tools exist, and whether the measuring tool starts.
/// Written as a defect when the settings are broken, `missing` for the installed cell when a tool is not installed
/// (with the install command: the machine is not to blame, so it does not fail a commit), and `skipped` when no
/// language is present.
pub fn check_c34() -> Vec<Row> {
    let origin: Origin = here!("check_c34");
    let root = root();
    let enabled = languages::coverage::enabled();
    let active = languages::coverage::active(root);
    let exclude = languages::coverage::exclude();
    let (declared, _) = declared_tools(&root.join(HARNESS_TOOLS_REL));
    let mut draft = Draft::new(DECLS);
    draft
        .evidence
        .set("runner", crate::agents::doctor::common::spawn::own_command("coverage"))
        .set("enabled", enabled)
        .set(
            "active",
            J::strings(&active.iter().map(|spec| spec.name).collect::<Vec<_>>()),
        )
        .set(
            "known",
            J::strings(
                &languages::coverage::COVERAGES
                    .iter()
                    .map(|spec| spec.name)
                    .collect::<Vec<_>>(),
            ),
        )
        .set("minChanged", languages::coverage::min_changed())
        .set("minLines", languages::coverage::min_lines() as i64)
        .set("exclude", exclude.clone());
    let min_changed = languages::coverage::written_number("MIN_CHANGED");
    let min_lines = languages::coverage::written_number("MIN_LINES");
    draft.notes = config_problems(&declared, &exclude, min_changed, min_lines);
    put_config_conditions(&mut draft.conds, &declared, &exclude, min_changed, min_lines);
    put_install_launchable(&mut draft);
    if let Some(stop) = stop_reason(enabled, &active) {
        return vec![stopped_row(
            "C34",
            (&HAS_LANGUAGE_INSTALLED, &HAS_LANGUAGE_INVOCATION),
            origin,
            draft,
            stop,
        )];
    }
    draft.conds.put(&HAS_LANGUAGE_INSTALLED, "", Outcome::Pass, "");
    draft.conds.put(&HAS_LANGUAGE_INVOCATION, "", Outcome::Pass, "");
    let mut resolved = J::obj();
    let mut missing_all = J::obj();
    let mut hints = Vec::new();
    let mut probes = Vec::new();
    let mut cut_off = Vec::new();
    let mut probe_problems = Vec::new();
    // What each language got, for its conditions: the install command when something is missing, and the answer of the
    // version query (none when the tool did not resolve).
    let mut per_language: Vec<(&str, String, Option<Answer>)> = Vec::new();
    for spec in &active {
        let missing = measure::missing(root, spec);
        let hint = measure::install_hint(spec, &missing);
        if !missing.is_empty() {
            missing_all.set(spec.name, measure::missing_names(spec, &missing));
            hints.push(hint.clone());
        }
        let (binary, from) = languages::tools::resolve(root, spec.tool);
        if binary.is_empty() {
            per_language.push((spec.name, hint, None));
            continue;
        }
        let mut found = J::obj();
        found.set("path", binary.as_str()).set("from", from);
        resolved.set(spec.name, found);
        let program = Path::new(&binary);
        let answer = ask_version(program, spec.version_args, root, PROBE_TIMEOUT, spec.tool, cannot_start);
        match &answer {
            Answer::Works => probes.push(spec.name),
            Answer::Fails(note) => probe_problems.push(note.clone()),
            Answer::CutOff => cut_off.push(spec.tool),
        }
        per_language.push((spec.name, hint, Some(answer)));
    }
    let installed_all = hints.is_empty();
    draft
        .evidence
        .set("resolved", resolved)
        .set("missing", missing_all)
        .set("works", J::strings(&probes));
    draft.notes.extend(probe_problems.iter().cloned());
    if !installed_all {
        draft.notes.push(msg!(
            "doctor.c34.missing_tools",
            "カバレッジの計測に必要なツールがインストールされていない。インストールする: {install}",
            install = hints.join(" && ")
        ));
    }
    let PreCommitSettings { enabled, steps, .. } = pre_commit_settings();
    draft.notes.extend(step_note(is_harness(), enabled, &steps));
    let all_cut_off = put_language_conditions(&mut draft.conds, &per_language);
    if all_cut_off {
        timed_out_cell_after(&mut draft.evidence, "invocation", &cut_off.join(", "), PROBE_TIMEOUT);
    }
    let remediation = notes(&draft.notes);
    vec![draft.row("C34", origin).remediation(remediation)]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn declared() -> Vec<String> {
        languages::coverage::COVERAGES
            .iter()
            .map(|spec| spec.mise_tool.to_string())
            .collect()
    }

    #[test]
    fn sound_settings_have_no_problem() {
        assert!(config_problems(&declared(), &[], Some(80), Some(10)).is_empty());
        assert!(config_problems(&declared(), &["^gen/".to_string()], Some(0), Some(0)).is_empty());
        assert!(config_problems(&declared(), &[], Some(100), Some(10)).is_empty());
    }

    /// The note is for a derived repository that runs its steps. Its absence in a repository without the language comes
    /// from the row stopping before it (`stop_reason`), and the cases of the steps are in `step`.
    #[test]
    fn the_note_on_the_step_is_for_a_derived_repository_that_runs_its_steps() {
        let bare = [Value::Table(vec![(
            "cmd".to_string(),
            Value::Str("harness coverage".to_string()),
        )])];
        assert!(step_note(false, true, &bare).is_some_and(|note| note.contains("--always")));
        assert_eq!(step_note(true, true, &bare), None);
        assert_eq!(step_note(false, false, &bare), None);
        assert_eq!(step_note(false, true, &[]), None);
    }

    // The reason for not looking up the tools is the item's own: coverage switched off, or no marker of a language tracked. What the
    // row is then is in `language_tools`.
    #[test]
    fn the_stop_reason_is_off_first_then_no_language() {
        let rust = &languages::coverage::COVERAGES[0];
        assert!(matches!(stop_reason(false, &[rust]), Some(Stop::Off(_))));
        assert!(matches!(stop_reason(true, &[]), Some(Stop::NoLanguage(_))));
        assert_eq!(stop_reason(true, &[rust]), None);
    }

    #[test]
    fn each_broken_setting_is_told_once() {
        let problems = config_problems(&[], &[], Some(80), Some(10));
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("github:taiki-e/cargo-llvm-cov"), "{problems:?}");
        let problems = config_problems(&declared(), &["(".to_string()], Some(80), Some(10));
        assert!(problems.len() == 1 && problems[0].contains("正規表現"), "{problems:?}");
        assert_eq!(config_problems(&declared(), &[], Some(101), Some(10)).len(), 1);
        assert_eq!(config_problems(&declared(), &[], Some(-1), Some(10)).len(), 1);
        assert_eq!(
            config_problems(&declared(), &[], None, Some(10)).len(),
            1,
            "not an integer"
        );
        assert_eq!(config_problems(&declared(), &[], Some(80), Some(-5)).len(), 1);
        assert_eq!(config_problems(&declared(), &[], Some(80), None).len(), 1);
    }

    // Each answer of the version query reaches the cells as the shared code reads it (the cases of that code are in
    // `language_tools`): started, cut off (the tool is named in the reason), and a fault.
    #[test]
    fn each_answer_of_the_version_query_reaches_the_cells() {
        use crate::agents::doctor::row::{FAIL, MISSING, PASS, UNCHECKED};
        let cells = |hint: &str, answer: Option<Answer>| {
            let mut conds = Conds::new(DECLS);
            let cut_off = put_language_conditions(&mut conds, &[("rust", hint.to_string(), answer)]);
            (conds.verdict("installed"), conds.verdict("invocation"), cut_off)
        };
        assert_eq!(cells("", Some(Answer::Works)), (PASS, PASS, false));
        assert_eq!(cells("mise install x", None), (MISSING, MISSING, false));
        assert_eq!(cells("", Some(Answer::CutOff)), (PASS, UNCHECKED, true));
        assert_eq!(
            cells("mise install x", Some(Answer::Fails("壊れている".to_string()))),
            (MISSING, FAIL, false)
        );
        let mut conds = Conds::new(DECLS);
        put_language_conditions(&mut conds, &[("rust", String::new(), Some(Answer::CutOff))]);
        let timed_out = conds
            .into_vec()
            .into_iter()
            .find(|cond| cond.id == "rust.works")
            .expect("rust.works");
        assert!(timed_out.reason.contains("cargo"), "{timed_out:?}");
    }
}
