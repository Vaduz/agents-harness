//! C06: the verdicts of the guard that depend on the settings.
//!
//! `check_c06` calls the stage functions in this order: `filled_keys` and `base_evidence` (1, which rules are filled) →
//! `empty_row` (2, nothing is filled) → `unreadable_patterns` and `unreadable_note` (3, the regular expressions the Rust
//! regex cannot read) → `irreversible_scripts` (4, the scripts to probe) → `unlaunchable_row` (5, a clone in the package
//! form that cannot launch hooks) → `run_probes` (6, asks the guard) → `unprobed_row` (7, no script is written) or
//! `probed_row` (8, the verdict of the probes).

use crate::agents::doctor::common::cell::timed_out_cell;
use crate::agents::doctor::common::draft::Draft;
use crate::agents::doctor::common::install::{bootstrap_missing, env_remediation, harness_install};
use crate::agents::doctor::common::settings::{config_section, section};
use crate::agents::doctor::common::spawn::own_command;
use crate::agents::doctor::common::{is_harness, root};
use crate::agents::doctor::conditions::conds::{Conds, Outcome};
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Exc, Form, Per, Reach, fixed_pass};
use crate::agents::doctor::conditions::reused_decls::{BOOTSTRAP_MISSING, CASCADE_ENV, PROCESS_TIMED_OUT};
use crate::agents::doctor::conditions::words::{Arg, Label};
use crate::agents::doctor::row::{MISSING, Origin, PASS, Row};
use crate::agents::doctor::words::{list, notes};
use crate::config::typed;
use crate::config::{self, value::Value};
use crate::i18n::{self, Lang};
use crate::pyjson::value::Json as J;
use crate::{here, msg, msg_in};

use super::launch::{TIMED_OUT, guard_decision, not_started_row};

/// Rules that depend on config values. If every key is empty, the item is "not set up" (`missing`).
const CONFIG_KEYS: [&str; 5] = [
    "REQUIRED_LIMITS",
    "MAX_ITEMS",
    "GRADES_COMMANDS",
    "IRREVERSIBLE_SCRIPTS",
    "BARE_RUNNERS",
];

/// Regular expressions the user writes in `[guard]` (the settings key, the form the guard reads). The name form is
/// joined at the head and read.
const GUARD_PATTERNS: [(&str, &str, bool); 2] = [
    ("PIPELINE_NAME_PATTERN", "pipeline_name_pattern", true),
    ("PIPELINE_PATH_PATTERN", "pipeline_path_pattern", false),
];

fn nothing_written_reason(lang: Lang, path: &str) -> String {
    msg_in!(
        lang,
        "doctor.c06.write",
        "AI を呼ぶなど費用がかかるコマンド、取り消せないコマンド、件数の上限のフラグを {path} の [guard] に書くと、この項目を点検する",
        path = path
    )
}

fn no_script_reason(lang: Lang, path: &str) -> String {
    msg_in!(
        lang,
        "doctor.c06.write_irreversible",
        "{path} の [guard] irreversible_scripts を書くと、動作（Claude で ask・Codex で deny）も確認する",
        path = path
    )
}

/// The exceptions of the conditions that ask the guard: a guard that did not end in time, a pinned version that cannot be
/// launched (the installed cell failed), and a missing bootstrap.
const ASKED: [Exc; 3] = [PROCESS_TIMED_OUT, CASCADE_ENV, BOOTSTRAP_MISSING];

/// The exception of the cells that are `missing` when no rule is written (the item is not used yet): where to write the rules.
const NOT_WRITTEN: Exc = Exc {
    name: "none",
    outcome: Outcome::Missing,
    arg: Arg::Path,
    reason: nothing_written_reason,
};

/// The configured cell has nothing to check and is `pass` once a rule is written.
static CONFIGURED: Decl = fixed_pass("configured.fixed", "configured", &[NOT_WRITTEN]);

/// The installed cell is `pass` once a rule is written, unless the pinned version cannot be launched (`LAUNCHABLE`), and then it is `fail`.
static INSTALLED: Decl = fixed_pass("installed.fixed", "installed", &[NOT_WRITTEN]);

static LAUNCHABLE: Decl = Decl {
    id: "pin.launchable",
    cell: CellOf::One("installed"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c06.cond.pin",
            "取り消せないスクリプトを書いている場合、固定したバージョンを起動できる"
        )
    },
    exceptions: &[],
    reach: Reach::Only(Form::Package),
};

static SCRIPTS_WRITTEN: Decl = Decl {
    id: "scripts.written",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c06.cond.scripts",
            "[guard] の irreversible_scripts に、実行の前に確認するスクリプトが 1 つ以上書かれている"
        )
    },
    exceptions: &[
        NOT_WRITTEN,
        Exc {
            name: "no_script",
            outcome: Outcome::Missing,
            arg: Arg::Path,
            reason: no_script_reason,
        },
    ],
    reach: Reach::Always,
};

static PATTERN: Decl = Decl {
    id: "readable",
    cell: CellOf::One("invocation"),
    per: Per::Fixed(&["pipeline_name_pattern", "pipeline_path_pattern"]),
    text: |lang, key| {
        msg_in!(
            lang,
            "doctor.c06.cond.pattern",
            "[guard] の {key} を書いた場合、Rust の regex で読める（後読み・先読み・後方参照を使わない）",
            key = key
        )
    },
    exceptions: &[CASCADE_ENV],
    reach: Reach::Always,
};

static SCRIPT: Decl = Decl {
    id: "irreversible",
    cell: CellOf::One("invocation"),
    per: Per::Runtime(Label::Script),
    text: |lang, script| {
        msg_in!(
            lang,
            "doctor.c06.cond.script",
            "取り消せないスクリプト {script} を guard に渡すと、Claude の形式では ask、Codex の形式では deny になる",
            script = script
        )
    },
    exceptions: &ASKED,
    reach: Reach::Always,
};

/// The declarations of C06, in the order they are shown.
pub static DECLS: &[&Decl] = &[
    &CONFIGURED,
    &INSTALLED,
    &LAUNCHABLE,
    &SCRIPTS_WRITTEN,
    &PATTERN,
    &SCRIPT,
];

/// The conditions every row after the check that some rule is written starts from: the configured and installed cells pass, and, in a
/// clone in the package form, the pinned version can be launched (`cannot_launch` is the reason when it cannot, which only
/// `unlaunchable_row` says).
fn written_conds(cannot_launch: Option<String>) -> Conds {
    let mut conds = Conds::new(DECLS);
    conds.put(&CONFIGURED, "", Outcome::Pass, "");
    conds.put(&INSTALLED, "", Outcome::Pass, "");
    if !is_harness() {
        match cannot_launch {
            Some(reason) => conds.put(&LAUNCHABLE, "", Outcome::Fail, reason),
            None => conds.put(&LAUNCHABLE, "", Outcome::Pass, ""),
        }
    }
    conds
}

/// The conditions of the regular expressions of `[guard]`: each is readable, or is not checked (`cascade` is the name of the
/// exception, for a row that does not look at them).
fn put_patterns(conds: &mut Conds, unreadable: &[(String, String)], cascade: bool) {
    for (_, name, _) in GUARD_PATTERNS {
        if cascade {
            conds.put_exc(&PATTERN, name, "cascade_env", "");
        } else if let Some((_, pattern)) = unreadable.iter().find(|(key, _)| key == name) {
            conds.put(&PATTERN, name, Outcome::Fail, pattern.as_str());
        } else {
            conds.put(&PATTERN, name, Outcome::Pass, "");
        }
    }
}

/// Among the regular expressions in `[guard]`, those the Rust regex cannot read (TOML key -> value). A rule in an
/// unreadable form (lookbehind, lookahead, backreference) never matches (does not block), so C06's behavior column
/// reports it.
fn unreadable_patterns(guard: &[(String, Value)]) -> Vec<(String, String)> {
    GUARD_PATTERNS
        .iter()
        .filter_map(|(key, name, anchored)| {
            let pattern = typed::python_text(guard, key);
            let shaped = if *anchored {
                format!("^(?:{pattern})")
            } else {
                pattern.clone()
            };
            (!pattern.is_empty() && regex::Regex::new(&shaped).is_err()).then(|| ((*name).to_string(), pattern))
        })
        .collect()
}

/// Which of the rule keys are filled (key -> filled or not), and whether any of them is.
fn filled_keys(guard: &[(String, Value)]) -> (J, bool) {
    let mut filled = J::obj();
    let mut any = false;
    for key in CONFIG_KEYS {
        let yes = typed::truthy(guard, key);
        any |= yes;
        filled.set(key, yes);
    }
    (filled, any)
}

/// The evidence every row of C06 starts from: the name, which keys are filled, and where the settings are.
fn base_evidence(guard: &[(String, Value)], filled: &J) -> J {
    let mut evidence = J::obj();
    evidence
        .set("name", typed::python_text(guard, "NAME"))
        .set("filled", filled.clone())
        .set("configPath", config_section("guard"));
    evidence
}

/// The row when none of the rules is filled (not set up: all three cells are missing, each by the condition it has for that).
fn empty_row(mut evidence: J, origin: Origin) -> Row {
    evidence.set(
        "note",
        msg!(
            "doctor.c06.empty",
            "[guard] に何も書かれていないので、件数の上限と公開の規則は適用されない"
        ),
    );
    let mut conds = Conds::new(DECLS);
    for decl in [&CONFIGURED, &INSTALLED, &SCRIPTS_WRITTEN] {
        conds.put_exc(decl, "", "none", config::load::CONFIG_REL);
    }
    Row::new("C06", origin)
        .judged(conds)
        .evidence(evidence)
        .remediation(nothing_written_reason(
            i18n::language::current(),
            config::load::CONFIG_REL,
        ))
}

/// The sentence that tells the regular expressions the Rust regex cannot read (None if there is none).
fn unreadable_note(unreadable: &[(String, String)]) -> Option<String> {
    (!unreadable.is_empty()).then(|| {
        let names: Vec<&str> = unreadable.iter().map(|(name, _)| name.as_str()).collect();
        msg!(
            "doctor.c06.unreadable_patterns",
            "[guard] の {keys} が Rust の regex で読めない（後読み・先読み・後方参照）。読めない規則は適用されない（コマンドを止めない）ので、読める形に直す",
            keys = list(&names)
        )
    })
}

/// The scripts written in `irreversible_scripts` (a list or a set as it is, any other value as one script).
fn scripts_of(value: Option<&Value>) -> Vec<String> {
    value.map_or_default(|value| match value {
        Value::List(items) => items.iter().map(Value::python_str).collect(),
        Value::Set(items) => items.iter().cloned().collect(),
        other => vec![other.python_str()],
    })
}

/// The scripts to ask the guard about.
fn irreversible_scripts(guard: &[(String, Value)]) -> Vec<String> {
    scripts_of(typed::get(guard, "IRREVERSIBLE_SCRIPTS"))
}

/// Adds the regular expressions the Rust regex cannot read (name -> pattern) to the evidence (nothing if there is none).
fn add_unreadable(evidence: &mut J, unreadable: &[(String, String)]) {
    if !unreadable.is_empty() {
        let mut found = J::obj();
        for (name, pattern) in unreadable {
            found.set(name, pattern.as_str());
        }
        evidence.set("unreadablePatterns", found);
    }
}

/// The row for a clone in the package form that cannot launch hooks (None if it can, or if no script is written). The
/// verdicts for irreversible scripts are not run there
/// (→ docs/decisions/doctor.md#bootstrap-が無い-clone-では-hook-を起動せず-t10-の-1-件に数える). The evidence is changed
/// only when a row is returned. When the pinned version cannot be launched the asking conditions (and the regular expressions,
/// which are then not looked at) are not checked; when only the bootstrap is missing the scripts are `missing` and the regular
/// expressions are still read.
fn unlaunchable_row(
    evidence: &mut J,
    scripts: &[String],
    unreadable: &[(String, String)],
    note: Option<&str>,
    origin: Origin,
) -> Option<Row> {
    if is_harness() || scripts.is_empty() {
        return None;
    }
    let problems = &harness_install().problems;
    let mut conds = written_conds((!problems.is_empty()).then(|| notes(problems)));
    conds.put(&SCRIPTS_WRITTEN, "", Outcome::Pass, "");
    if !problems.is_empty() {
        add_unreadable(evidence, unreadable);
        evidence.set("treeForm", "package").set("env", problems.clone());
        let mut fixes = vec![env_remediation(problems)];
        fixes.extend(note.map(str::to_string));
        let mut draft = Draft::of(conds, evidence.clone());
        put_patterns(&mut draft.conds, unreadable, true);
        for script in scripts.iter().take(3) {
            draft.put_not_checked(&SCRIPT, script, "cascade_env", "");
        }
        return Some(draft.row("C06", origin).remediation(notes(&fixes)));
    }
    let why = bootstrap_missing()?;
    add_unreadable(evidence, unreadable);
    put_patterns(&mut conds, unreadable, false);
    for script in scripts.iter().take(3) {
        conds.put_exc(&SCRIPT, script, "bootstrap_missing", &why);
    }
    // The evidence and the remediation of the shared row for a missing bootstrap; the cells are the ones the conditions give.
    let cells = [PASS, PASS, MISSING];
    let base = not_started_row("C06", cells, &why, evidence.clone(), origin);
    let remediation = match note {
        Some(note) => notes(&[note.to_string(), why]),
        None => base.remediation.clone(),
    };
    Some(
        Row::new("C06", origin)
            .judged(conds)
            .evidence(base.evidence)
            .remediation(remediation),
    )
}

/// Whether the decisions are what the rule intends: ask in Claude and deny in Codex. A guard that did not end in time
/// (`TIMED_OUT`) is not a wrong decision, so it is not judged (`run_probes` reports it apart).
fn probe_ok(claude: &str, codex: &str) -> bool {
    (claude == "ask" || claude == TIMED_OUT) && (codex == "deny" || codex == TIMED_OUT)
}

/// What the guard said about one script, in the Claude form and in the Codex form.
struct Probe {
    script: String,
    claude: String,
    codex: String,
}

impl Probe {
    fn ok(&self) -> bool {
        probe_ok(&self.claude, &self.codex)
    }

    fn timed_out(&self) -> bool {
        self.claude == TIMED_OUT || self.codex == TIMED_OUT
    }

    fn to_json(&self) -> J {
        let mut probe = J::obj();
        probe
            .set("script", self.script.as_str())
            .set("claude", self.claude.as_str())
            .set("codex", self.codex.as_str())
            .set("ok", self.ok());
        probe
    }
}

/// Asks the guard about the first three scripts in Claude and in Codex (an answer that did not come in time is not judged).
fn run_probes(scripts: &[String]) -> Vec<Probe> {
    scripts
        .iter()
        .take(3)
        .map(|script| {
            let command = format!("mise exec -- npm run {script}");
            let (claude, _) = guard_decision(&command, &[], root(), false);
            let (codex, _) = guard_decision(&command, &["agent=codex"], root(), false);
            Probe {
                script: script.clone(),
                claude,
                codex,
            }
        })
        .collect()
}

/// The keys that are filled (in the order of `filled`).
fn filled_names(filled: &J) -> Vec<&str> {
    match filled {
        J::Object(pairs) => pairs
            .iter()
            .filter(|(_, value)| value.truthy())
            .map(|(key, _)| key.as_str())
            .collect(),
        _ => Vec::new(),
    }
}

/// The row when rules are filled but no irreversible script is written, so the behavior is not asked (the behavior cell
/// is missing: the user has not written the scripts to ask about, and the remediation says where). An unreadable regular
/// expression still fails it.
fn unprobed_row(
    mut evidence: J,
    filled: &J,
    unreadable: &[(String, String)],
    note: Option<&str>,
    origin: Origin,
) -> Row {
    evidence.set(
        "note",
        msg!(
            "doctor.c06.filled",
            "書かれているキー: {keys}",
            keys = list(&filled_names(filled))
        ),
    );
    add_unreadable(&mut evidence, unreadable);
    let hint = no_script_reason(i18n::language::current(), config::load::CONFIG_REL);
    let remediation = match note {
        Some(note) => notes(&[note, hint.as_str()]),
        None => hint,
    };
    let mut conds = written_conds(None);
    conds.put_exc(&SCRIPTS_WRITTEN, "", "no_script", config::load::CONFIG_REL);
    put_patterns(&mut conds, unreadable, false);
    Row::new("C06", origin)
        .judged(conds)
        .evidence(evidence)
        .remediation(remediation)
}

/// The row after the guard was asked: the behavior cell is pass only when every probe is as intended and every regular
/// expression is readable. A probe that did not end in time is not a wrong decision: it is not checked, and the cell is not
/// checked when nothing else fails.
fn probed_row(
    mut evidence: J,
    probes: &[Probe],
    unreadable: &[(String, String)],
    note: Option<String>,
    origin: Origin,
) -> Row {
    evidence.set("probes", J::Array(probes.iter().map(Probe::to_json).collect()));
    add_unreadable(&mut evidence, unreadable);
    let mut problems = Vec::new();
    if !probes.iter().all(Probe::ok) {
        problems.push(msg!(
            "doctor.c06.not_asked",
            "取り消せないスクリプトが、Claude で ask、Codex で deny にならない。`harness doctor -v` で該当するスクリプトを確認し、.config/agent-harness.toml の [guard] irreversible_scripts の書き方を直す"
        ));
    }
    problems.extend(note);
    let mut conds = written_conds(None);
    conds.put(&SCRIPTS_WRITTEN, "", Outcome::Pass, "");
    put_patterns(&mut conds, unreadable, false);
    for probe in probes {
        if !probe.ok() {
            let said = format!("Claude: {}, Codex: {}", probe.claude, probe.codex);
            conds.put(&SCRIPT, &probe.script, Outcome::Fail, said);
        } else if probe.timed_out() {
            conds.put_exc(&SCRIPT, &probe.script, "timed_out", &own_command("hook guard"));
        } else {
            conds.put(&SCRIPT, &probe.script, Outcome::Pass, "");
        }
    }
    // Only the evidence of a timeout is left to say so when nothing else fails.
    if problems.is_empty() && probes.iter().any(Probe::timed_out) {
        timed_out_cell(&mut evidence, "invocation", &own_command("hook guard"));
    }
    Row::new("C06", origin)
        .judged(conds)
        .evidence(evidence)
        .remediation(notes(&problems))
}

/// C06: whether repository-specific blocking rules are written in `[guard]` and take effect. The stage functions are
/// called in the order written in the description at the head of this module.
pub fn check_c06() -> Vec<Row> {
    let origin = || here!("check_c06");
    let guard = section("guard");
    let (filled, any) = filled_keys(&guard);
    let mut evidence = base_evidence(&guard, &filled);
    if !any {
        return vec![empty_row(evidence, origin())];
    }
    let unreadable = unreadable_patterns(&guard);
    let note = unreadable_note(&unreadable);
    let scripts = irreversible_scripts(&guard);
    if let Some(row) = unlaunchable_row(&mut evidence, &scripts, &unreadable, note.as_deref(), origin()) {
        return vec![row];
    }
    let probes = run_probes(&scripts);
    if probes.is_empty() {
        return vec![unprobed_row(evidence, &filled, &unreadable, note.as_deref(), origin())];
    }
    vec![probed_row(evidence, &probes, &unreadable, note, origin())]
}

#[cfg(test)]
mod tests {
    use super::{
        Probe, add_unreadable, empty_row, filled_keys, filled_names, probe_ok, probed_row, scripts_of, unprobed_row,
        unreadable_note, unreadable_patterns,
    };
    use crate::agents::doctor::row::{FAIL, MISSING, PASS};
    use crate::config::value::Value;
    use crate::here;
    use crate::pyjson::value::Json as J;

    fn pair(name: &str, pattern: &str) -> (String, String) {
        (name.to_string(), pattern.to_string())
    }

    #[test]
    fn a_list_a_set_and_a_single_value_are_each_read_as_scripts() {
        assert_eq!(scripts_of(Some(&Value::strs(&["a", "b"]))), vec!["a", "b"]);
        let set = Value::Set(["b".to_string(), "a".to_string()].into_iter().collect());
        assert_eq!(scripts_of(Some(&set)), vec!["a", "b"]);
        assert_eq!(scripts_of(Some(&Value::str("deploy"))), vec!["deploy"]);
    }

    #[test]
    fn a_key_that_is_not_written_has_no_script() {
        assert!(scripts_of(None).is_empty());
    }

    #[test]
    fn only_a_pair_of_ask_in_claude_and_deny_in_codex_is_as_intended() {
        assert!(probe_ok("ask", "deny"));
        assert!(!probe_ok("allow", "deny"));
        assert!(!probe_ok("ask", "allow"));
        assert!(!probe_ok("deny", "ask"));
    }

    #[test]
    fn the_filled_keys_are_those_with_a_truthy_value() {
        let guard = crate::test_support::values_of(
            "guard",
            &[("MAX_ITEMS", Value::Int(3)), ("BARE_RUNNERS", Value::strs(&[]))],
        );
        let (filled, any) = filled_keys(&guard);
        assert!(any);
        assert_eq!(filled_names(&filled), vec!["MAX_ITEMS"]);
    }

    #[test]
    fn nothing_is_filled_when_no_key_is_written() {
        let (filled, any) = filled_keys(&crate::test_support::values_of("guard", &[]));
        assert!(!any);
        assert!(filled_names(&filled).is_empty());
    }

    #[test]
    fn a_regular_expression_with_a_lookahead_is_unreadable_and_a_plain_one_is_not() {
        let guard = crate::test_support::values_of(
            "guard",
            &[
                ("PIPELINE_NAME_PATTERN", Value::str("(?=x)y")),
                ("PIPELINE_PATH_PATTERN", Value::str("^scripts/")),
            ],
        );
        assert_eq!(
            unreadable_patterns(&guard),
            vec![pair("pipeline_name_pattern", "(?=x)y")]
        );
        assert!(unreadable_patterns(&crate::test_support::values_of("guard", &[])).is_empty());
    }

    // C06 keeps the two keys and the way the name pattern is wrapped (`^(?:…)`) beside the guard's: the guard builds those
    // in private functions of `hooks/guard/pipeline.rs`, so doctor cannot read them. This test ties the two: for each case,
    // the guard applies the pipeline rule exactly when `unreadable_patterns` does not report the pattern. Failing example: a
    // change of the wrapping on either side (the case `a)(b` reads only when it is wrapped), or a key renamed on one side.
    // Passing examples: a pattern that reads, in both keys, and a pattern with a lookahead, in both keys.
    #[test]
    fn the_unreadable_patterns_are_the_ones_the_guard_does_not_apply() {
        use crate::hooks::guard::common::Guard;
        use crate::hooks::guard::pipeline::check_pipeline_flags;
        let seg = |text: &str| text.split(' ').map(str::to_string).collect::<Vec<_>>();
        let cases: [(&str, &str, &str, bool); 5] = [
            ("PIPELINE_NAME_PATTERN", "pipe-[a-z]+", "npm run pipe-x --force", true),
            (
                "PIPELINE_NAME_PATTERN",
                "(?=pipe)pipe-[a-z]+",
                "npm run pipe-x --force",
                false,
            ),
            ("PIPELINE_NAME_PATTERN", "a)(b", "npm run ab --force", true),
            (
                "PIPELINE_PATH_PATTERN",
                r"scripts/([a-z]+)/([a-z]+)\.ts",
                "npx tsx scripts/pipe/scan.ts --force",
                true,
            ),
            (
                "PIPELINE_PATH_PATTERN",
                "scripts/(?=x)([a-z]+)/([a-z]+)",
                "npx tsx scripts/xpipe/scan.ts --force",
                false,
            ),
        ];
        for (key, pattern, command, readable) in cases {
            let rest = [
                ("PIPELINE_PARENT_SCRIPT", Value::str("index")),
                ("FORCE_FLAGS", Value::strs(&["--force"])),
            ];
            let mut values = vec![(key, Value::str(pattern))];
            values.extend(rest);
            let guard = Guard::for_test(&values);
            let applied = check_pipeline_flags(&guard, &seg(command)).is_err();
            let reported = crate::test_support::values_of("guard", &values);
            assert_eq!(applied, readable, "the guard, {key} = {pattern}");
            assert_eq!(
                unreadable_patterns(&reported).is_empty(),
                readable,
                "C06, {key} = {pattern}"
            );
        }
        let guard_defaults = crate::config::defaults::defaults("guard");
        for (key, name, _) in super::GUARD_PATTERNS {
            assert!(crate::config::defaults::find(&guard_defaults, key).is_some(), "{key}");
            assert_eq!(name, key.to_lowercase());
        }
    }

    #[test]
    fn the_unreadable_patterns_are_added_to_the_evidence_only_when_there_are_some() {
        let mut evidence = J::obj();
        add_unreadable(&mut evidence, &[]);
        assert!(evidence.get("unreadablePatterns").is_none());
        add_unreadable(&mut evidence, &[pair("pipeline_name_pattern", "(?=x)y")]);
        assert!(evidence.get("unreadablePatterns").is_some());
    }

    #[test]
    fn the_note_exists_only_when_there_is_an_unreadable_pattern() {
        assert!(unreadable_note(&[]).is_none());
        assert!(unreadable_note(&[pair("pipeline_name_pattern", "(?=x)y")]).is_some());
    }

    #[test]
    fn without_scripts_the_behavior_is_missing_and_an_unreadable_pattern_makes_it_fail() {
        let filled = J::obj();
        let row = unprobed_row(J::obj(), &filled, &[], None, here!("test"));
        assert_eq!((row.configured, row.installed, row.invocation), (PASS, PASS, MISSING));
        let note = Some("note".to_string());
        let unreadable = [pair("pipeline_name_pattern", "(?=x)y")];
        let row = unprobed_row(J::obj(), &filled, &unreadable, note.as_deref(), here!("test"));
        assert_eq!(row.invocation, FAIL);
    }

    // With no rule filled the item is not set up: all three cells are missing and the remediation says where to write
    // the rules. The neighbour (rules filled, no script) has pass cells and so is not this row.
    #[test]
    fn with_no_rule_filled_all_cells_are_missing_and_the_remediation_says_where_to_write() {
        let row = empty_row(J::obj(), here!("test"));
        assert_eq!(
            (row.configured, row.installed, row.invocation),
            (MISSING, MISSING, MISSING)
        );
        assert!(row.remediation.contains("[guard]"));
        let filled = unprobed_row(J::obj(), &J::obj(), &[], None, here!("test"));
        assert_ne!(filled.installed, MISSING);
    }

    fn probe(claude: &str, codex: &str) -> Probe {
        Probe {
            script: "deploy".to_string(),
            claude: claude.to_string(),
            codex: codex.to_string(),
        }
    }

    #[test]
    fn the_probed_behavior_passes_only_when_every_probe_is_as_intended_and_every_pattern_is_readable() {
        let pass = probed_row(J::obj(), &[probe("ask", "deny")], &[], None, here!("test"));
        assert_eq!(pass.invocation, PASS);
        let wrong = probed_row(J::obj(), &[probe("allow", "deny")], &[], None, here!("test"));
        assert_eq!(wrong.invocation, FAIL);
        let unreadable = probed_row(
            J::obj(),
            &[probe("ask", "deny")],
            &[pair("pipeline_name_pattern", "(?=x)y")],
            Some("note".into()),
            here!("test"),
        );
        assert_eq!(unreadable.invocation, FAIL);
    }

    // A guard that did not end in time is not a wrong decision (`probe_ok` does not judge it) and the cell is not checked;
    // a wrong decision on the other side, or an unreadable pattern, still fails, and a probe that ended is judged as before.
    #[test]
    fn a_guard_that_timed_out_is_not_a_wrong_decision() {
        use super::TIMED_OUT;
        use crate::agents::doctor::row::UNCHECKED;
        assert!(probe_ok(TIMED_OUT, "deny") && probe_ok("ask", TIMED_OUT) && probe_ok(TIMED_OUT, TIMED_OUT));
        assert!(!probe_ok(TIMED_OUT, "allow") && !probe_ok("allow", TIMED_OUT));
        let slow = probed_row(J::obj(), &[probe(TIMED_OUT, "deny")], &[], None, here!("test"));
        assert_eq!(slow.invocation, UNCHECKED);
        assert!(slow.remediation.is_empty());
        assert_eq!(slow.evidence.get("timedOut"), Some(&J::Bool(true)));
        let wrong = probed_row(J::obj(), &[probe(TIMED_OUT, "allow")], &[], None, here!("test"));
        assert_eq!(wrong.invocation, FAIL);
        let unreadable = probed_row(
            J::obj(),
            &[probe(TIMED_OUT, "deny")],
            &[pair("pipeline_name_pattern", "(?=x)y")],
            Some("note".into()),
            here!("test"),
        );
        assert_eq!(unreadable.invocation, FAIL);
    }

    // The conditions of the regular expressions: an unreadable one fails (with the pattern as the reason) and the other still
    // passes; a row that does not look at them (`cascade`) leaves both not checked. Failing example: both fail for one unreadable.
    #[test]
    fn an_unreadable_pattern_fails_only_its_own_condition() {
        use super::{Conds, DECLS, Outcome, put_patterns};
        let result = |unreadable: &[(String, String)], cascade: bool| {
            let mut conds = Conds::new(DECLS);
            put_patterns(&mut conds, unreadable, cascade);
            conds
                .into_vec()
                .into_iter()
                .map(|c| (c.id, c.outcome, c.reason))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            result(&[pair("pipeline_name_pattern", "(?=x)y")], false),
            [
                (
                    "pipeline_name_pattern.readable".to_string(),
                    Outcome::Fail,
                    "(?=x)y".to_string()
                ),
                (
                    "pipeline_path_pattern.readable".to_string(),
                    Outcome::Pass,
                    String::new()
                ),
            ]
        );
        assert!(
            result(&[], true)
                .iter()
                .all(|(_, outcome, _)| *outcome == Outcome::NotChecked)
        );
        assert!(
            result(&[], false)
                .iter()
                .all(|(_, outcome, _)| *outcome == Outcome::Pass)
        );
    }
}
