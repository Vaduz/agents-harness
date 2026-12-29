//! C32: the linter decided by extension.

use crate::agents::doctor::common::cell::{timed_out_cell_after, timed_out_reason_after_in};
use crate::agents::doctor::common::draft::Draft;
use crate::agents::doctor::common::root;
use crate::agents::doctor::common::spawn::own_command;
use crate::agents::doctor::conditions::conds::{Conds, Outcome};
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Exc, Per, Reach};
use crate::agents::doctor::conditions::words::{Arg, Label};
use crate::agents::doctor::row::{FAIL, Origin, Row};
use crate::agents::doctor::words::{list, notes};
use crate::i18n::{self, Lang};
use crate::lint::probe::{PROBE_TIMEOUT, Probed, probe};
use crate::pyjson::value::Json as J;
use crate::{here, msg, msg_in};
use std::path::Path;

use super::tools::{
    HARNESS_TOOLS_REL, INSTALL_LAUNCHABLE, TOOL_DECLARED, declared_tools, put_install_launchable, undeclared_problem,
};

fn no_target_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.c32.no_targets",
        "対象の拡張子のファイルを git が 1 件も追跡していない（有効な linter が無い）"
    )
}

fn not_installed_reason(lang: Lang, hint: &str) -> String {
    msg_in!(
        lang,
        "doctor.c32.cond.not_installed",
        "ツールがインストールされていない（{hint}）",
        hint = hint
    )
}

fn tool_missing_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.c32.cond.tool_missing",
        "ツールがインストールされていないので、テスト用のファイルで実行していない"
    )
}

fn cut_off_elsewhere_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.c32.cond.cut_off_elsewhere",
        "別の linter のテスト実行が制限時間内に終わらなかったので、確認していない"
    )
}

fn probe_timed_out_reason(lang: Lang, linter: &str) -> String {
    timed_out_reason_after_in(lang, linter, PROBE_TIMEOUT)
}

fn targets_text(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.c32.cond.targets",
        "対象の拡張子のファイルを git が 1 件以上追跡していて、有効な linter が 1 つ以上ある"
    )
}

/// The exception of the installed and invocation conditions that look at the active linters: there is none (no tracked file has a
/// target extension, or `[linters] skip` took them all), so there is nothing to look up. It is only reached when the settings
/// cell is already `fail` (otherwise the item is `skipped` and has no conditions).
const NO_TARGET: Exc = Exc {
    name: "no_target",
    outcome: Outcome::NotChecked,
    arg: Arg::None,
    reason: no_target_reason,
};

static SKIP_KNOWN: Decl = Decl {
    id: "skip.known",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c32.cond.skip_known",
            "[linters] skip に書いた名前が、すべて linter の一覧にある"
        )
    },
    exceptions: &[],
    reach: Reach::Always,
};

static HAS_TARGET_INSTALLED: Decl = Decl {
    id: "installed.has_target",
    cell: CellOf::One("installed"),
    per: Per::One,
    text: targets_text,
    exceptions: &[NO_TARGET],
    reach: Reach::Always,
};

static LINTER_TOOL: Decl = Decl {
    id: "tool",
    cell: CellOf::One("installed"),
    per: Per::Runtime(Label::Linter),
    text: |lang, linter| {
        msg_in!(
            lang,
            "doctor.c32.cond.tool",
            "{linter} のツールが見つかる",
            linter = linter
        )
    },
    exceptions: &[Exc {
        name: "not_installed",
        outcome: Outcome::Missing,
        arg: Arg::InstallSteps,
        reason: not_installed_reason,
    }],
    reach: Reach::Always,
};

static HAS_TARGET_INVOCATION: Decl = Decl {
    id: "invocation.has_target",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: targets_text,
    exceptions: &[NO_TARGET],
    reach: Reach::Always,
};

/// The condition that a resolved linter starts on a file with no finding and a file with a finding in a temporary directory. A
/// linter whose tool is not installed is `missing` (nothing to start); when the probe of another linter was cut off, it is not
/// checked instead, because a cut-off probe leaves the cell not checked also when tools are missing.
static LINTER_WORKS: Decl = Decl {
    id: "works",
    cell: CellOf::One("invocation"),
    per: Per::Runtime(Label::Linter),
    text: |lang, linter| {
        msg_in!(
            lang,
            "doctor.c32.cond.works",
            "{linter} が、問題の無いテスト用のファイルには指摘を出さず、問題のあるテスト用のファイルには指摘を出す",
            linter = linter
        )
    },
    exceptions: &[
        Exc {
            name: "tool_missing",
            outcome: Outcome::Missing,
            arg: Arg::None,
            reason: tool_missing_reason,
        },
        Exc {
            name: "cut_off_elsewhere",
            outcome: Outcome::NotChecked,
            arg: Arg::None,
            reason: cut_off_elsewhere_reason,
        },
        Exc {
            name: "timed_out",
            outcome: Outcome::NotChecked,
            arg: Arg::Linter,
            reason: probe_timed_out_reason,
        },
    ],
    reach: Reach::Always,
};

/// The declarations of C32, in the order they are shown.
pub static DECLS: &[&Decl] = &[
    &TOOL_DECLARED,
    &SKIP_KNOWN,
    &INSTALL_LAUNCHABLE,
    &HAS_TARGET_INSTALLED,
    &LINTER_TOOL,
    &HAS_TARGET_INVOCATION,
    &LINTER_WORKS,
];

/// The names of the linters in the table, sorted.
fn known_linters() -> Vec<&'static str> {
    let mut known: Vec<&str> = crate::languages::linters::LINTERS
        .iter()
        .map(|linter| linter.name)
        .collect();
    known.sort_unstable();
    known
}

/// The evidence that is fixed before the checks: the runner, the settings, and the linters (enabled, skipped, known).
fn base_evidence(enabled: bool, active: &[&str], skipped: &[String], known: &[&str]) -> J {
    let mut evidence = J::obj();
    evidence
        .set("runner", own_command("lint"))
        .set("enabled", enabled)
        .set("active", J::strings(active))
        .set("skip", skipped.to_vec())
        .set("known", J::strings(known));
    evidence
}

/// The tools in `tools` that `declared` does not have (sorted, without duplicates).
fn undeclared_of<'a>(tools: impl Iterator<Item = &'a str>, declared: &[String]) -> Vec<String> {
    let mut undeclared: Vec<String> = tools
        .filter(|tool| !declared.iter().any(|name| name == tool))
        .map(str::to_string)
        .collect();
    undeclared.sort();
    undeclared.dedup();
    undeclared
}

/// The names in skip that are not in the table (sorted, without duplicates). A misspelling lands here.
fn unknown_skips(skipped: &[String], known: &[&str]) -> Vec<String> {
    let mut unknown: Vec<String> = skipped
        .iter()
        .filter(|name| !known.contains(&name.as_str()))
        .cloned()
        .collect();
    unknown.sort();
    unknown.dedup();
    unknown
}

/// The sentences for the settings that disagree with the table: the tools that are not declared, and the unknown names
/// in skip. Empty if both are empty.
fn config_problems(undeclared: &[String], unknown_skip: &[String]) -> Vec<String> {
    let mut problems = Vec::new();
    if !undeclared.is_empty() {
        problems.push(undeclared_problem(&list(undeclared)));
    }
    if !unknown_skip.is_empty() {
        problems.push(msg!(
            "doctor.c32.unknown_skip",
            "[linters] skip に、linter の一覧に無い名前がある。綴りを直すか、その名前を削除する: {names}",
            names = list(unknown_skip)
        ));
    }
    problems
}

/// Why the tools are not looked up: linters are turned off in the settings (`Off`: the item is `disabled`), or no tracked
/// file has a target extension (`NoTarget`: the item is `skipped`, or a defect when the settings are broken).
#[derive(Debug, PartialEq, Eq)]
enum Stop {
    Off(String),
    NoTarget(String),
}

/// Why the tools are not looked up. `None` if they are to be looked up. Turning off comes first.
fn stop_reason(enabled: bool, active: &[&str]) -> Option<Stop> {
    if !enabled {
        return Some(Stop::Off(msg!(
            "doctor.c32.disabled",
            "[linters] enabled = false（設定で無効）"
        )));
    }
    if active.is_empty() {
        return Some(Stop::NoTarget(no_target_reason(i18n::language::current(), "")));
    }
    None
}

/// Where the tool of each active linter resolves (`resolved`), and the linters whose tool is not installed (`missing`).
/// `resolve` answers for a linter with the path and where it came from; an empty path is not installed. A name that is
/// not in the table is skipped.
fn resolve_tools(
    active: &[&str],
    resolve: impl Fn(&'static crate::languages::linters::Linter) -> (String, &'static str),
) -> (J, Vec<String>) {
    let mut resolved = J::obj();
    let mut missing = Vec::new();
    for name in active {
        let Some(linter) = crate::languages::linters::linter(name) else {
            continue;
        };
        let (binary, source) = resolve(linter);
        if binary.is_empty() {
            missing.push((*name).to_string());
        } else {
            let mut found = J::obj();
            found.set("path", binary).set("from", source);
            resolved.set(name, found);
        }
    }
    (resolved, missing)
}

/// The closing sentence: the tools to install (empty when all the tools are there).
fn tools_sentence(missing: &[String]) -> Option<String> {
    (!missing.is_empty()).then(|| {
        msg!(
            "doctor.c32.missing_tools",
            "有効な linter のツールがインストールされていない。インストールする: {install}",
            install = crate::languages::tools::install_hint(missing)
        )
    })
}

/// What the probe of one linter found wrong, as a sentence (None when it works, and None when a run was cut off at the
/// upper limit and the other run showed no fault: that is not known, and the caller leaves the cell not checked). The
/// linter that does not start or that fails on the file with no finding is told apart from the one that does not report the
/// file with a finding.
fn probe_problem(name: &str, probed: &Probed) -> Option<String> {
    if probed.works() || probed.timed_out() {
        return None;
    }
    Some(if let Some(code) = probed.clean_exit.filter(|code| *code != 0) {
        msg!(
            "doctor.c32.probe_clean_failed",
            "{name} が、問題の無いテスト用のファイルで終了コード {code} を返した。ツールを入れ直す。出力: {output}",
            name = name,
            code = code,
            output = probed.clean_output.chars().take(200).collect::<String>()
        )
    } else {
        msg!(
            "doctor.c32.probe_flaw_missed",
            "{name} が、問題のあるテスト用のファイルに指摘を出さず、終了コード 0 で終わった。{name} が呼び出す別のツールがあれば、インストールされているか確認する",
            name = name
        )
    })
}

/// The sentence for a linter that was not started because its probe could not be prepared (`reason` is where it failed
/// and why). Such a linter is not reported as working: the invocation cell fails, so that a skipped probe is not read as
/// a pass.
fn unprepared_problem(name: &str, reason: &str) -> String {
    msg!(
        "doctor.c32.probe_unprepared",
        "{name} を実行していないので、動くかは分からない。テスト用のファイルを一時ディレクトリに作れるようにする（権限と空き容量を確認する）: {reason}",
        name = name,
        reason = reason
    )
}

/// What probing the linters came to: the evidence of what each did (`cleanExit`, `flawedExit`, `works`), the sentences for
/// the ones that do not work or that could not be started (`unprepared_problem`, each with the name of the linter), and the
/// names of the ones whose probe was cut off at the upper limit without showing a fault (`timedOut` goes to their evidence
/// instead of the exit code that the cut-off run does not have, and `works` is not given: it is not known).
struct LinterProbes {
    evidence: J,
    problems: Vec<(String, String)>,
    timed_out: Vec<String>,
}

/// Starts every resolved linter on its probe files in a temporary directory (`crate::lint::probe::probe`). Nothing of the
/// clone is read or written.
fn probe_linters(root: &Path, scratch: &Path, resolved: &J) -> LinterProbes {
    let mut evidence = J::obj();
    let mut problems = Vec::new();
    let mut timed_out = Vec::new();
    let J::Object(pairs) = resolved else {
        return LinterProbes {
            evidence,
            problems,
            timed_out,
        };
    };
    for (name, found) in pairs {
        let probed = match (
            crate::languages::linters::linter(name),
            found.get("path").and_then(J::as_str),
        ) {
            (Some(linter), Some(binary)) => probe(root, scratch, linter.name, binary),
            (None, _) => Err("not in the table".to_string()),
            (_, None) => Err("no resolved path".to_string()),
        };
        match probed {
            Ok(probed) => {
                let mut seen = J::obj();
                if let Some(code) = probed.clean_exit {
                    seen.set("cleanExit", i64::from(code));
                }
                if let Some(code) = probed.flawed_exit {
                    seen.set("flawedExit", i64::from(code));
                }
                if probed.timed_out() {
                    seen.set("timedOut", true);
                    timed_out.push(name.clone());
                } else {
                    seen.set("works", probed.works());
                }
                evidence.set(name, seen);
                problems.extend(probe_problem(name, &probed).map(|sentence| (name.clone(), sentence)));
            }
            Err(reason) => problems.push((name.clone(), unprepared_problem(name, &reason))),
        }
    }
    LinterProbes {
        evidence,
        problems,
        timed_out,
    }
}

/// The result when the temporary directory cannot be made: every resolved linter is told as not started
/// (`unprepared_problem`), and none has evidence of a probe.
fn probe_linters_unprepared(resolved: &J, reason: &str) -> LinterProbes {
    let J::Object(pairs) = resolved else {
        return LinterProbes {
            evidence: J::obj(),
            problems: Vec::new(),
            timed_out: Vec::new(),
        };
    };
    let problems = pairs
        .iter()
        .map(|(name, _)| (name.clone(), unprepared_problem(name, reason)))
        .collect();
    LinterProbes {
        evidence: J::obj(),
        problems,
        timed_out: Vec::new(),
    }
}

/// The row when the tools are not looked up (`stop_reason`). `conds` holds the conditions of the settings cell. Off in the settings is `disabled`. With no target, the item
/// is `skipped`, unless the settings are already a defect (`configured` is fail: the declaration, the spelling of skip, or
/// the binary of the pinned version): then it is a defect that leaves the installed and invocation cells unchecked with
/// the reason (nothing to look up).
fn stopped_row(origin: Origin, mut draft: Draft, stop: Stop) -> Row {
    match stop {
        Stop::Off(reason) => crate::agents::doctor::row::disabled("C32", &reason, Some(draft.evidence), origin),
        Stop::NoTarget(reason) if draft.conds.verdict("configured") == FAIL => {
            draft.put_not_checked(&HAS_TARGET_INSTALLED, "", "no_target", "");
            draft.put_not_checked(&HAS_TARGET_INVOCATION, "", "no_target", "");
            draft.evidence.set("reason", reason);
            let remediation = notes(&draft.notes);
            draft.row("C32", origin).remediation(remediation)
        }
        Stop::NoTarget(reason) => crate::agents::doctor::row::skipped("C32", &reason, Some(draft.evidence), origin),
    }
}

/// Puts the conditions of the tools and of the probes, linter by linter, and returns whether a cut-off probe leaves the invocation
/// cell not checked. A fault the probes showed counts, so a cut-off probe of another linter does not hide it. With no fault, a
/// cut-off probe leaves the cell not checked, also when tools are missing (the installed cell is already missing; the cut-off is
/// not an install step, so it is not told as a remediation): a linter whose tool is missing is then not checked either.
fn put_linter_conditions(
    conds: &mut Conds,
    active: &[&str],
    missing: &[String],
    probe_problems: &[(String, String)],
    probe_timed_out: &[String],
) -> bool {
    let cut_off = probe_problems.is_empty() && !probe_timed_out.is_empty();
    for name in active {
        if crate::languages::linters::linter(name).is_none() {
            continue;
        }
        if missing.iter().any(|gone| gone == name) {
            conds.put_exc(
                &LINTER_TOOL,
                name,
                "not_installed",
                &crate::languages::tools::install_hint(&[(*name).to_string()]),
            );
            conds.put_exc(
                &LINTER_WORKS,
                name,
                if cut_off { "cut_off_elsewhere" } else { "tool_missing" },
                "",
            );
            continue;
        }
        conds.put(&LINTER_TOOL, name, Outcome::Pass, "");
        if let Some((_, sentence)) = probe_problems.iter().find(|(linter, _)| linter == name) {
            conds.put(&LINTER_WORKS, name, Outcome::Fail, sentence.as_str());
        } else if probe_timed_out.iter().any(|linter| linter == name) {
            conds.put_exc(&LINTER_WORKS, name, "timed_out", name);
        } else {
            conds.put(&LINTER_WORKS, name, Outcome::Pass, "");
        }
    }
    cut_off
}

/// C32: from the extensions of tracked files, which linters are enabled, whether their tools exist, and whether each tool
/// starts and reports. The tool that runs linters is lint of this executable. A declared tool that is not installed makes
/// the installed cell `missing` with the install hint. The invocation cell starts each resolved tool on a file with no
/// finding and a file with a finding in a temporary directory (`probe_linters`; the clone's files are not checked).
///
/// The stages are in order: the evidence that is fixed first (`base_evidence`), the settings against the table
/// (`undeclared_of`, `unknown_skips`, `config_problems`) and the package form's binary (`put_install_launchable`) for the
/// configured cell, the reason to stop before looking up the tools (`stop_reason`, `stopped_row`), where the tools
/// resolve (`resolve_tools`, `tools_sentence`) for the installed cell, and the probe (`probe_linters`,
/// `probe_problem`, `unprepared_problem`) for the invocation cell.
pub fn check_c32() -> Vec<Row> {
    use crate::languages;
    let origin = here!("check_c32");
    let root = root();
    let enabled = languages::linters::enabled();
    let active = languages::linters::active(root);
    let skipped = languages::linters::skipped();
    let known = known_linters();
    let mut draft = Draft::of(Conds::new(DECLS), base_evidence(enabled, &active, &skipped, &known));
    let (declared, _) = declared_tools(&root.join(HARNESS_TOOLS_REL));
    let undeclared = undeclared_of(languages::linters::LINTERS.iter().map(|linter| linter.tool), &declared);
    draft.evidence.set("undeclared", undeclared.clone());
    let unknown_skip = unknown_skips(&skipped, &known);
    draft.evidence.set("unknownSkip", unknown_skip.clone());
    draft.notes = config_problems(&undeclared, &unknown_skip);
    let mut table_tools: Vec<&str> = languages::linters::LINTERS.iter().map(|linter| linter.tool).collect();
    table_tools.sort_unstable();
    table_tools.dedup();
    for tool in table_tools {
        draft
            .conds
            .check(&TOOL_DECLARED, tool, !undeclared.iter().any(|name| name == tool));
    }
    draft.conds.put(
        &SKIP_KNOWN,
        "",
        if unknown_skip.is_empty() {
            Outcome::Pass
        } else {
            Outcome::Fail
        },
        if unknown_skip.is_empty() {
            String::new()
        } else {
            list(&unknown_skip)
        },
    );
    put_install_launchable(&mut draft);
    if let Some(stop) = stop_reason(enabled, &active) {
        return vec![stopped_row(origin, draft, stop)];
    }
    draft.conds.put(&HAS_TARGET_INSTALLED, "", Outcome::Pass, "");
    draft.conds.put(&HAS_TARGET_INVOCATION, "", Outcome::Pass, "");
    let (resolved, missing) = resolve_tools(&active, |linter| languages::tools::resolve(root, linter.tool));
    let LinterProbes {
        evidence: probes,
        problems: probe_problems,
        timed_out: probe_timed_out,
    } = match crate::tempdir::TempDir::new("agents-harness-doctor-c32-") {
        Ok(mut scratch) => {
            let _ = scratch.resolve();
            probe_linters(root, &scratch.path, &resolved)
        }
        // The temporary directory itself cannot be made: no linter is started, and each is told as not started.
        Err(err) => probe_linters_unprepared(&resolved, &err.to_string()),
    };
    draft
        .evidence
        .set("resolved", resolved)
        .set("missingTools", missing.clone())
        .set("probe", probes);
    draft
        .notes
        .extend(probe_problems.iter().map(|(_, sentence)| sentence.clone()));
    draft.notes.extend(tools_sentence(&missing));
    let cut_off = put_linter_conditions(&mut draft.conds, &active, &missing, &probe_problems, &probe_timed_out);
    if cut_off {
        timed_out_cell_after(
            &mut draft.evidence,
            "invocation",
            &probe_timed_out.join(", "),
            PROBE_TIMEOUT,
        );
    }
    let remediation = notes(&draft.notes);
    vec![draft.row("C32", origin).remediation(remediation)]
}

#[cfg(test)]
mod tests {
    use super::{
        Conds, DECLS, FAIL, J, Probed, SKIP_KNOWN, Stop, config_problems, here, probe_problem, resolve_tools,
        stop_reason, stopped_row, tools_sentence, undeclared_of, unknown_skips,
    };
    use super::{LinterProbes, probe_linters, probe_linters_unprepared, put_linter_conditions};
    use crate::agents::doctor::common::draft::Draft;
    use crate::agents::doctor::row::{NOT_CHECKED, State, UNCHECKED, item_state};

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_string()).collect()
    }

    #[test]
    fn a_tool_that_is_not_declared_is_listed_once_in_order() {
        let declared = strings(&["ruff"]);
        let tools = ["shellcheck", "ruff", "actionlint", "shellcheck"];
        assert_eq!(
            undeclared_of(tools.into_iter(), &declared),
            strings(&["actionlint", "shellcheck"])
        );
    }

    #[test]
    fn nothing_is_listed_when_every_tool_is_declared() {
        let declared = strings(&["ruff", "shellcheck"]);
        assert!(undeclared_of(["shellcheck", "ruff"].into_iter(), &declared).is_empty());
    }

    #[test]
    fn a_name_in_skip_that_is_not_in_the_table_is_listed_once_in_order() {
        let skipped = strings(&["zz", "ruff", "aa", "zz"]);
        assert_eq!(unknown_skips(&skipped, &["ruff"]), strings(&["aa", "zz"]));
    }

    #[test]
    fn names_in_the_table_and_an_empty_skip_are_not_listed() {
        assert!(unknown_skips(&strings(&["ruff"]), &["ruff", "shellcheck"]).is_empty());
        assert!(unknown_skips(&[], &["ruff"]).is_empty());
    }

    #[test]
    fn one_sentence_is_written_for_each_group_that_is_not_empty() {
        let none: Vec<String> = Vec::new();
        let one = strings(&["x"]);
        assert!(config_problems(&none, &none).is_empty());
        assert_eq!(config_problems(&one, &none).len(), 1);
        assert_eq!(config_problems(&none, &one).len(), 1);
        assert_eq!(config_problems(&one, &one).len(), 2);
    }

    #[test]
    fn the_tools_are_not_looked_up_when_linters_are_off_or_have_no_target() {
        // Failing example: off in the settings, even with targets. Off comes before no target.
        let Some(Stop::Off(off)) = stop_reason(false, &["ruff"]) else {
            panic!("off");
        };
        assert!(matches!(stop_reason(false, &[]), Some(Stop::Off(reason)) if reason == off));
        assert!(matches!(stop_reason(true, &[]), Some(Stop::NoTarget(_))));
        // Passing example: on, with a target.
        assert_eq!(stop_reason(true, &["ruff"]), None);
    }

    // Off in the settings is `disabled`. With no target, the item is `skipped` when the settings are fine and a defect
    // (the settings cell fails, the other cells are not checked with the reason) when they are not. A set of 3 on the same
    // stop.
    #[test]
    fn a_stopped_row_is_disabled_skipped_or_a_defect_by_the_cause() {
        let origin = here!("tests");
        // The conditions of the settings cell: all pass, or one fails. `notes` are the sentences the item has by then.
        let settings = |ok: bool, notes: &[&str]| {
            let mut draft = Draft::new(DECLS);
            draft.conds.check(&SKIP_KNOWN, "", ok);
            draft.notes = strings(notes);
            draft
        };
        let off = stopped_row(origin, settings(true, &[]), Stop::Off("off".to_string()));
        assert_eq!(item_state(&off), State::Disabled);
        assert!(off.conditions.is_empty());
        let skipped = stopped_row(origin, settings(true, &[]), Stop::NoTarget("none".to_string()));
        assert_eq!(item_state(&skipped), State::Skipped);
        assert_eq!(skipped.evidence.get("reason"), Some(&J::from("none")));
        let broken = stopped_row(origin, settings(false, &["x"]), Stop::NoTarget("none".to_string()));
        assert_eq!(item_state(&broken), State::Defect);
        assert_eq!(
            (broken.configured, broken.installed, broken.invocation),
            (FAIL, UNCHECKED, UNCHECKED)
        );
        assert!(broken.remediation.contains('x'));
        let reasons = broken.evidence.get(NOT_CHECKED).expect("reason");
        assert!(reasons.get("installed").is_some());
    }

    #[test]
    fn a_tool_with_an_empty_path_is_missing_and_the_others_are_resolved() {
        let (resolved, missing) = resolve_tools(&["ruff", "shellcheck"], |linter| {
            if linter.name == "ruff" {
                (String::new(), "")
            } else {
                ("/bin/x".to_string(), "mise")
            }
        });
        assert_eq!(missing, strings(&["ruff"]));
        assert!(resolved.get("ruff").is_none());
        let found = resolved.get("shellcheck").expect("resolved");
        assert_eq!(found.get("path").and_then(|path| path.as_str()), Some("/bin/x"));
        assert_eq!(found.get("from").and_then(|from| from.as_str()), Some("mise"));
    }

    #[test]
    fn a_name_that_is_not_in_the_table_is_skipped_when_resolving() {
        let (resolved, missing) = resolve_tools(&["no-such-linter"], |_| ("/bin/x".to_string(), "mise"));
        assert!(missing.is_empty());
        assert!(resolved.get("no-such-linter").is_none());
    }

    #[test]
    fn the_closing_sentence_exists_only_when_a_tool_is_missing() {
        let missing = strings(&["shellcheck"]);
        assert_eq!(tools_sentence(&[]), None);
        assert!(tools_sentence(&missing).is_some_and(|sentence| sentence.contains("shellcheck")));
    }

    fn probed(clean_exit: i32, flawed_exit: i32) -> Probed {
        Probed {
            clean_exit: Some(clean_exit),
            flawed_exit: Some(flawed_exit),
            clean_output: "boom".to_string(),
        }
    }

    // A linter works only if it passes the file with no finding and reports the file with a finding. One example per way
    // of not working (a tool that fails to start or to accept a clean file, and one that reports nothing), and the pair
    // that works, which has no sentence.
    #[test]
    fn a_probe_is_a_problem_unless_the_linter_passes_clean_and_reports_flawed() {
        assert_eq!(probe_problem("ruff", &probed(0, 1)), None);
        let broken = probe_problem("ruff", &probed(127, 127)).expect("the case that cannot start");
        assert!(broken.contains("ruff") && broken.contains("127") && broken.contains("boom"));
        let silent = probe_problem("ruff", &probed(0, 0)).expect("the case that reports nothing");
        assert!(silent.contains("ruff") && !silent.contains("boom") && silent != broken);
    }

    fn probed_cut_off(clean_exit: Option<i32>, flawed_exit: Option<i32>) -> Probed {
        Probed {
            clean_exit,
            flawed_exit,
            clean_output: String::new(),
        }
    }

    // A probe that was cut off at the upper limit is not a problem of the linter: no sentence (the cell is left not checked),
    // while the pair with a real exit 1 keeps its sentence. Failing example: the clean file ended with exit 1 (the sentence
    // says so, and it does not mention a timeout). Passing example: the clean run was cut off (no sentence). A fault in the
    // other run still counts when one run was cut off (the clean run failed).
    #[test]
    fn a_cut_off_probe_has_no_sentence_and_a_real_exit_1_does() {
        let real = probe_problem("taplo", &probed(1, 1)).expect("the exit code 1 case");
        assert!(real.contains("taplo") && real.contains("終了コード 1") && !real.contains("終わらなかった"));
        assert_eq!(probe_problem("taplo", &probed_cut_off(None, Some(1))), None);
        assert_eq!(probe_problem("taplo", &probed_cut_off(Some(0), None)), None);
        assert_eq!(probe_problem("taplo", &probed_cut_off(None, None)), None);
        let failed_clean = probe_problem("taplo", &probed_cut_off(Some(2), None)).expect("a failed run counts");
        assert!(failed_clean.contains("終了コード 2"));
    }

    // A linter whose probe files cannot be prepared is not started, and it is not passed over: the invocation cell has a
    // sentence that names it and the place that failed. The pair is a linter that works in the same scratch directory.
    // Failing example: a file stands where the linter's directory has to be, so that it cannot be made. Passing example: the
    // directory can be made, and the tool passes the clean file and reports the flawed one (no sentence, `works` in the
    // evidence).
    #[test]
    fn a_linter_whose_probe_cannot_be_prepared_is_told_and_not_passed() {
        let scratch = crate::tempdir::TempDir::new("agents-harness-test-c32-").expect("scratch directory");
        let tool = scratch.path.join("tool");
        // The fake tool is written by a child process (`process::test_exec`): writing it in this process lets a child that another
        // test thread starts inherit the write fd, and the start of the tool fails with ETXTBSY (→ docs/decisions/devtools.md#判定表が置く実行ファイルは子プロセスに書かせる).
        crate::process::test_exec::write_exec(
            &tool,
            "#!/bin/sh\nfor f; do :; done\nread -r line < \"$f\"\ncase \"$line\" in 'import os') exit 1;; esac\nexit 0\n",
        );
        let mut resolved = J::obj();
        for name in ["ruff", "taplo"] {
            let mut found = J::obj();
            found.set("path", tool.display().to_string()).set("from", "test");
            resolved.set(name, found);
        }
        let work = scratch.path.join("work");
        std::fs::create_dir_all(&work).expect("directory");
        std::fs::write(work.join("taplo"), "").expect("blocking file");
        let LinterProbes { evidence, problems, .. } = probe_linters(&scratch.path, &work, &resolved);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert_eq!(problems[0].0, "taplo");
        assert!(problems[0].1.contains("taplo") && problems[0].1.contains(&work.display().to_string()));
        assert!(evidence.get("taplo").is_none());
        assert_eq!(
            evidence.get("ruff").and_then(|seen| seen.get("works")),
            Some(&J::from(true))
        );
    }

    // When the temporary directory itself cannot be made, every resolved linter is told as not started, and none has
    // evidence of a probe. The pair is an empty set of linters, which has nothing to tell.
    #[test]
    fn every_linter_is_told_when_the_scratch_directory_cannot_be_made() {
        let mut resolved = J::obj();
        for name in ["ruff", "taplo"] {
            resolved.set(name, J::obj());
        }
        let LinterProbes { evidence, problems, .. } = probe_linters_unprepared(&resolved, "denied");
        assert_eq!(problems.len(), 2);
        assert!(
            problems[0].0 == "ruff"
                && problems[1].0 == "taplo"
                && problems[0].1.contains("ruff")
                && problems[1].1.contains("taplo")
                && problems[0].1.contains("denied")
        );
        assert!(matches!(evidence, J::Object(ref pairs) if pairs.is_empty()));
        assert!(probe_linters_unprepared(&J::obj(), "denied").problems.is_empty());
    }

    // Every linter of the table has probe files that are its own targets (the path is matched by its extension and place).
    #[test]
    fn every_linter_has_probe_files_that_it_would_lint() {
        for linter in crate::languages::linters::LINTERS {
            assert!(
                crate::languages::linters::matches(linter.name, linter.probe.path),
                "the probe path of {} is not a target",
                linter.name
            );
            assert_ne!(linter.probe.clean, linter.probe.flawed, "{}", linter.name);
        }
    }

    // A cut-off probe outranks a missing tool for the invocation cell, and a fault outranks both. A pair on the same linters:
    // `ruff` was cut off and `shellcheck` is not installed. The cell is not checked (also for the linter that is missing); without
    // the cut-off it is `missing`; with a fault of the probe of `ruff` it is `fail`. The installed cell is `missing` in all three.
    #[test]
    fn a_cut_off_probe_outranks_a_missing_tool_and_a_fault_outranks_both() {
        use crate::agents::doctor::row::{FAIL, MISSING, UNCHECKED};
        let active = ["ruff", "shellcheck"];
        let missing = strings(&["shellcheck"]);
        let cells = |problems: &[(String, String)], timed_out: &[String]| {
            let mut conds = Conds::new(DECLS);
            let cut_off = put_linter_conditions(&mut conds, &active, &missing, problems, timed_out);
            (conds.verdict("installed"), conds.verdict("invocation"), cut_off)
        };
        assert_eq!(cells(&[], &strings(&["ruff"])), (MISSING, UNCHECKED, true));
        assert_eq!(cells(&[], &[]), (MISSING, MISSING, false));
        let fault = [("ruff".to_string(), "壊れている".to_string())];
        assert_eq!(cells(&fault, &strings(&["ruff"])), (MISSING, FAIL, false));
        assert_eq!(cells(&fault, &[]), (MISSING, FAIL, false));
    }
}
