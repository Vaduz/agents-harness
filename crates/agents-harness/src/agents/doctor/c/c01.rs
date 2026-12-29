//! C01: the entry point of the common instructions.

use crate::agents::doctor::common::draft::Draft;
use crate::agents::doctor::common::root;
use crate::agents::doctor::common::seed::{absent_template_files, seed_fetch_hint, seed_placer};
use crate::agents::doctor::common::spawn::{record_root, tracked};
use crate::agents::doctor::conditions::conds::{Conds, Outcome};
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Exc, Per, Reach};
use crate::agents::doctor::conditions::reused_decls::{PROCESS_TIMED_OUT, SEED_ABSENT};
use crate::agents::doctor::conditions::words::Arg;
use crate::agents::doctor::row::{FAIL, MISSING, NOT_CHECKED, PASS, Row, UNCHECKED, Verdict};
use crate::agents::doctor::words::{list, sentences};
use crate::delivery::required::CLAUDE_SETTINGS;
use crate::i18n::{self, Lang};
use crate::pyjson::value::Json as J;
use crate::{here, msg, msg_in};
use std::path::Path;

use super::c01_record::{Seen, Why, decide, read_sessions};
use super::files::{is_wired, read_json};

/// The remediation for a clone where AGENTS.md is missing from the seed (`absent` lists the missing files): the item is not set
/// up (all 3 cells are `missing`), and the remediation says how to place it.
fn absent_seed_remediation(absent: &[String]) -> String {
    msg!(
        "doctor.c01.absent_seed",
        "共通指示のファイル AGENTS.md は{placer}（この clone には無い）。エージェントに指示を読ませるには、AGENTS.md を置いて git add し、CLAUDE.md には `@AGENTS.md` の 1 行を書く{hint}",
        placer = seed_placer(""),
        hint = seed_fetch_hint(absent)
    )
}

/// Whether `text` imports `AGENTS.md` the way the host does: `@AGENTS.md` (or `@./AGENTS.md`) outside Markdown code
/// spans and fenced code blocks, at the start of a line or after a space. Claude Code skips code spans and fenced code
/// blocks when it parses imports, and a path in quotes is not an import (its memory documentation), so a CLAUDE.md that
/// only mentions `` `@AGENTS.md` `` in code does not load the file.
fn imports_agents(text: &str) -> bool {
    let mut fence: Option<&str> = None;
    for line in text.lines() {
        let trimmed = line.trim_start();
        let marker = ["```", "~~~"].into_iter().find(|marker| trimmed.starts_with(marker));
        match (fence, marker) {
            (Some(open), Some(close)) if open == close => fence = None,
            (None, Some(open)) => fence = Some(open),
            _ => {}
        }
        if fence.is_some() || marker.is_some() {
            continue;
        }
        let outside_spans: String = line
            .split('`')
            .enumerate()
            .filter(|(index, _)| index % 2 == 0)
            .map(|(_, part)| part)
            .collect::<Vec<_>>()
            .join(" ");
        if outside_spans
            .split_whitespace()
            .any(|word| word == "@AGENTS.md" || word == "@./AGENTS.md")
        {
            return true;
        }
    }
    false
}

/// Whether CLAUDE.md exists and imports `AGENTS.md` (`imports_agents`; false if it does not exist or cannot be read).
fn claude_imports_agents(claude: &Path) -> bool {
    claude.exists() && std::fs::read_to_string(claude).is_ok_and(|text| imports_agents(&text))
}

/// What was found about CLAUDE.md. Whether it imports AGENTS.md is known only when the file exists, so the two are one value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ClaudeMd {
    /// There is no CLAUDE.md.
    Absent,
    /// It exists and does not import AGENTS.md (or cannot be read).
    Apart,
    /// It exists and imports AGENTS.md.
    Imports,
}

/// The state of CLAUDE.md at `claude`.
fn claude_md(claude: &Path) -> ClaudeMd {
    if !claude.exists() {
        ClaudeMd::Absent
    } else if claude_imports_agents(claude) {
        ClaudeMd::Imports
    } else {
        ClaudeMd::Apart
    }
}

/// What was found about the entry point: whether AGENTS.md and CLAUDE.local.md exist, the state of CLAUDE.md, and whether git
/// tracks AGENTS.md (`Err` with the process as the reader would type it when git did not end in time: not known).
struct EntryState {
    agents_exists: bool,
    claude: ClaudeMd,
    claude_local_exists: bool,
    agents_tracked: Result<bool, String>,
}

/// The evidence of one row: the state found, the record of the host that was read (`record`, which has the reason in
/// `notCheckedHere` when the invocation cell is not checked), and the host that cannot be observed.
fn evidence_of(state: &EntryState, record: &Observation) -> J {
    let mut evidence = J::obj();
    evidence
        .set("agentsTracked", state.agents_tracked.as_ref().ok().copied())
        .set("agentsExists", state.agents_exists)
        .set("claudeMd", state.claude != ClaudeMd::Absent)
        .set("claudeLocalMd", state.claude_local_exists)
        .set(
            "claudeImportsAgents",
            (state.claude != ClaudeMd::Absent).then_some(state.claude == ClaudeMd::Imports),
        )
        .set("record", record.evidence.clone())
        .set("hostsNotObserved", J::strings(&["codex"]))
        .set("codexObservedBy", "H03");
    if let Some(why) = &record.why {
        let mut reasons = J::obj();
        reasons.set("invocation", why.as_str());
        evidence.set(NOT_CHECKED, reasons);
    }
    evidence
}

/// What the host's record says (→ `observe`): the invocation cell, the exception that made it not checked (its name and the
/// argument of its reason) and that reason, the sentence when it fails, and the evidence.
struct Observation {
    cell: Verdict,
    exc: Option<(&'static str, String)>,
    why: Option<String>,
    fix: Option<String>,
    evidence: J,
}

impl Observation {
    /// A record that says nothing, for the exception `name` of `RECORD_LOADED` (`arg` is the argument of its reason).
    fn unchecked(name: &'static str, arg: &str, evidence: J) -> Observation {
        let why = RECORD_LOADED
            .exceptions
            .iter()
            .find(|exc| exc.name == name)
            .map(|exc| (exc.reason)(i18n::language::current(), arg));
        debug_assert!(why.is_some(), "{name}");
        Observation {
            cell: UNCHECKED,
            exc: Some((name, arg.to_string())),
            why,
            fix: None,
            evidence,
        }
    }
}

/// The invocation cell from the record that the host's InstructionsLoaded hook leaves (→ `super::c01_record`; the hook
/// is `crate::hooks::instructions_loaded`). Not checked when: the "installed" cell fails (nothing to read), there is no
/// CLAUDE.md (Claude Code reads AGENTS.md directly and the event does not fire), the hook is not wired in
/// `.claude/settings.json`, or the record says nothing (`Why`). Pass when the latest session that loaded CLAUDE.md also
/// loaded AGENTS.md, fail when it did not. Codex has no event that records loading, so it is never observed.
fn observe(state: &EntryState, installed: Verdict) -> Observation {
    let root = root();
    let mut evidence = J::obj();
    if installed == FAIL {
        return Observation::unchecked("cascade", "", evidence);
    }
    let direct = || Observation::unchecked("direct_read", "", J::obj());
    if state.claude == ClaudeMd::Absent {
        return direct();
    }
    let wired = read_json(&root.join(CLAUDE_SETTINGS))
        .is_ok_and(|settings| is_wired(&settings, "InstructionsLoaded", "instructions-loaded"));
    evidence.set("hookWired", wired);
    if !wired {
        return Observation::unchecked("not_wired", "", evidence);
    }
    let dir = crate::hooks::util::Advisory::load().ledger_dir();
    let sessions = read_sessions(&record_root().join(&dir), 20);
    evidence
        .set("sessions", sessions.len())
        .set("dir", dir.display().to_string());
    let changed = ["CLAUDE.md", "AGENTS.md"]
        .iter()
        .filter_map(|name| std::fs::metadata(root.join(name)).ok()?.modified().ok())
        .filter_map(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|since| since.as_secs() as i64)
        .max()
        .unwrap_or(0);
    match decide(&sessions, changed) {
        Seen::Loaded => Observation {
            cell: PASS,
            exc: None,
            why: None,
            fix: None,
            evidence,
        },
        Seen::NotLoaded => Observation {
            cell: FAIL,
            exc: None,
            why: None,
            fix: Some(msg!(
                "doctor.c01.not_loaded",
                "最新のセッションは CLAUDE.md を読んだが、AGENTS.md を読んでいない。CLAUDE.md の `@AGENTS.md` を、コードスパンとコードブロックの外に書く"
            )),
            evidence,
        },
        Seen::Unchecked(Why::NoRecord) => Observation::unchecked("no_record", &dir.display().to_string(), evidence),
        Seen::Unchecked(Why::NoClaudeMd) => {
            let mut observed = direct();
            observed.evidence = evidence;
            observed
        }
        Seen::Unchecked(Why::Unreadable) => Observation::unchecked("unreadable", "", evidence),
        Seen::Unchecked(Why::Stale) => Observation::unchecked("stale", "", evidence),
    }
}

/// The "installed" cell and its remediation, by the first case that holds: AGENTS.md is missing (fail), CLAUDE.md does
/// not import it (fail), CLAUDE.local.md exists while CLAUDE.md does not import it (missing: the user has not yet
/// written the import that makes the host read AGENTS.md), otherwise pass.
fn installed_cell(state: &EntryState) -> (Verdict, String) {
    let EntryState {
        agents_exists,
        claude,
        claude_local_exists,
        ..
    } = *state;
    if !agents_exists {
        (FAIL, msg!("doctor.c01.place", "AGENTS.md を作り、git add する"))
    } else if claude == ClaudeMd::Apart {
        (
            FAIL,
            msg!(
                "doctor.c01.import",
                "CLAUDE.md を消すか、CLAUDE.md のコードスパンとコードブロックの外に `@AGENTS.md` を書く（今のままでは AGENTS.md が読まれない）"
            ),
        )
    } else if claude_local_exists && claude != ClaudeMd::Imports {
        (
            MISSING,
            msg!(
                "doctor.c01.local",
                "CLAUDE.local.md があると、AGENTS.md が読まれないことがある。Claude Code の設定 Project instructions を claude-md-and-agents-md にするか、CLAUDE.md に `@AGENTS.md` を書く"
            ),
        )
    } else {
        (PASS, String::new())
    }
}

/// The remediation of the row: the one from `installed_cell` if AGENTS.md is tracked, otherwise to track it (which comes
/// first). When git did not end in time, whether it is tracked is not known, so "track it" is not said.
fn remediation_of(agents_tracked: &Result<bool, String>, installed_remediation: String) -> String {
    if *agents_tracked == Ok(false) {
        msg!("doctor.c01.track", "AGENTS.md を git add する")
    } else {
        installed_remediation
    }
}

fn local_alone_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.c01.cond.local_alone",
        "CLAUDE.local.md があり、CLAUDE.md が AGENTS.md を読み込んでいない（ホストが AGENTS.md を読まないことがある）"
    )
}

fn cascade_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.c01.cascade",
        "「実体」が fail なので、読み込みの記録は確認していない"
    )
}

fn direct_read_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.c01.direct_read",
        "CLAUDE.md を使わずに Claude Code が AGENTS.md を直接読む場合は、InstructionsLoaded のイベントが起きず、読み込みの記録が残らない"
    )
}

fn not_wired_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.c01.not_wired",
        "InstructionsLoaded のフック（hook instructions-loaded）が設定されていないので、読み込みの記録が残らない（固定したバージョンにこのフックが無い。バージョンアップで追加される）"
    )
}

fn no_record_reason(lang: Lang, dir: &str) -> String {
    msg_in!(
        lang,
        "doctor.c01.no_record",
        "読み込みの記録がまだ無い（InstructionsLoaded のフックを設定すると、Claude Code のセッションの開始時に {dir} に記録される）",
        dir = dir
    )
}

fn unreadable_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.c01.unreadable",
        "最新のセッションの記録に読めない行があるので、AGENTS.md が読まれたかを判定しない（次のセッションの開始時の記録で判定する）"
    )
}

fn stale_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.c01.stale",
        "最新の記録は、CLAUDE.md か AGENTS.md を最後に変更する前のもの（次のセッションの開始時の記録で判定する）"
    )
}

static AGENTS_TRACKED: Decl = Decl {
    id: "agents.tracked",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| msg_in!(lang, "doctor.c01.cond.tracked", "git が AGENTS.md を追跡している"),
    exceptions: &[SEED_ABSENT, PROCESS_TIMED_OUT],
    reach: Reach::Always,
};

static AGENTS_EXISTS: Decl = Decl {
    id: "agents.exists",
    cell: CellOf::One("installed"),
    per: Per::One,
    text: |lang, _| msg_in!(lang, "doctor.c01.cond.exists", "AGENTS.md がある"),
    exceptions: &[SEED_ABSENT],
    reach: Reach::Always,
};

static CLAUDE_IMPORTS: Decl = Decl {
    id: "claude.imports_agents",
    cell: CellOf::One("installed"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c01.cond.imports",
            "CLAUDE.md が無いか、コードスパンとコードブロックの外の `@AGENTS.md` で AGENTS.md を読み込んでいる"
        )
    },
    exceptions: &[SEED_ABSENT],
    reach: Reach::Always,
};

static CLAUDE_LOCAL: Decl = Decl {
    id: "claude_local.not_alone",
    cell: CellOf::One("installed"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c01.cond.local",
            "CLAUDE.local.md が無いか、CLAUDE.md が AGENTS.md を読み込んでいる"
        )
    },
    exceptions: &[Exc {
        name: "local_alone",
        outcome: Outcome::Missing,
        arg: Arg::None,
        reason: local_alone_reason,
    }],
    reach: Reach::Always,
};

static RECORD_LOADED: Decl = Decl {
    id: "record.loaded",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c01.cond.loaded",
            "InstructionsLoaded の記録で、CLAUDE.md を読んだ最新のセッションが AGENTS.md も読んでいる"
        )
    },
    exceptions: &[
        SEED_ABSENT,
        Exc {
            name: "cascade",
            outcome: Outcome::NotChecked,
            arg: Arg::None,
            reason: cascade_reason,
        },
        Exc {
            name: "direct_read",
            outcome: Outcome::NotChecked,
            arg: Arg::None,
            reason: direct_read_reason,
        },
        Exc {
            name: "not_wired",
            outcome: Outcome::NotChecked,
            arg: Arg::None,
            reason: not_wired_reason,
        },
        Exc {
            name: "no_record",
            outcome: Outcome::NotChecked,
            arg: Arg::Location,
            reason: no_record_reason,
        },
        Exc {
            name: "unreadable",
            outcome: Outcome::NotChecked,
            arg: Arg::None,
            reason: unreadable_reason,
        },
        Exc {
            name: "stale",
            outcome: Outcome::NotChecked,
            arg: Arg::None,
            reason: stale_reason,
        },
    ],
    reach: Reach::Always,
};

/// The declarations of C01, in the order they are shown.
pub static DECLS: &[&Decl] = &[
    &AGENTS_TRACKED,
    &AGENTS_EXISTS,
    &CLAUDE_IMPORTS,
    &CLAUDE_LOCAL,
    &RECORD_LOADED,
];

/// The conditions of the configured cell: git tracks AGENTS.md. When the template's AGENTS.md is not in this clone
/// (`absent` lists it) the condition is `missing`, whatever git says; when git did not end in time (`Err` with the process as
/// the reader would type it) it is not checked, so it is not read as "untracked", and the reason goes to the evidence of `draft` as well.
fn put_configured(draft: &mut Draft, agents_tracked: &Result<bool, String>, absent: &[String]) {
    if !absent.is_empty() {
        draft.conds.put_exc(&AGENTS_TRACKED, "", "seed_absent", &list(absent));
        return;
    }
    match agents_tracked {
        Ok(yes) => {
            draft.conds.check(&AGENTS_TRACKED, "", *yes);
        }
        Err(shown) => {
            draft.put_timed_out(&AGENTS_TRACKED, "", shown);
        }
    }
}

/// The conditions of the installed cell. AGENTS.md exists; CLAUDE.md, when there is one, imports it; CLAUDE.local.md, when there
/// is one, is not alone (`missing` when it is, the user has not yet written the import that makes the host read AGENTS.md).
/// When the template's AGENTS.md is not in this clone (`absent` lists it), what that file settles is `missing` (no file, and a
/// CLAUDE.md that does not import it), so the cell is `missing` and not `fail`.
fn put_installed(conds: &mut Conds, state: &EntryState, absent: &[String]) {
    let seed = list(absent);
    if state.agents_exists {
        conds.put(&AGENTS_EXISTS, "", Outcome::Pass, "");
    } else if !absent.is_empty() {
        conds.put_exc(&AGENTS_EXISTS, "", "seed_absent", &seed);
    } else {
        conds.put(&AGENTS_EXISTS, "", Outcome::Fail, "");
    }
    if state.claude != ClaudeMd::Apart {
        conds.put(&CLAUDE_IMPORTS, "", Outcome::Pass, "");
    } else if !absent.is_empty() {
        conds.put_exc(&CLAUDE_IMPORTS, "", "seed_absent", &seed);
    } else {
        conds.put(&CLAUDE_IMPORTS, "", Outcome::Fail, "");
    }
    if state.claude_local_exists && state.claude != ClaudeMd::Imports {
        conds.put_exc(&CLAUDE_LOCAL, "", "local_alone", "");
    } else {
        conds.put(&CLAUDE_LOCAL, "", Outcome::Pass, "");
    }
}

/// The condition of the invocation cell from what the host's record says (`observe`).
fn put_record(conds: &mut Conds, record: &Observation) {
    if record.cell == PASS {
        conds.put(&RECORD_LOADED, "", Outcome::Pass, "");
    } else if record.cell == FAIL {
        conds.put(&RECORD_LOADED, "", Outcome::Fail, "");
    } else if let Some((name, arg)) = &record.exc {
        conds.put_exc(&RECORD_LOADED, "", name, arg);
    } else {
        debug_assert!(false, "a record that is not checked has no exception");
        conds.put_exc(&RECORD_LOADED, "", "unreadable", "");
    }
}

/// C01: whether the entry point of the common instructions is a single file (AGENTS.md). The steps, in order: what is found
/// (`EntryState`, with `claude_imports_agents`; git is asked only when the template's AGENTS.md is in this clone), the conditions
/// of the configured and installed cells (`put_configured`, `put_installed`), the host's record (`observe`, not read when the
/// template's AGENTS.md is missing), the evidence (`evidence_of`), then the remediation (`installed_cell`, `remediation_of`) and
/// the one row. The cells follow from the conditions.
pub fn check_c01() -> Vec<Row> {
    let origin = here!("check_c01");
    let absent = absent_template_files(&["AGENTS.md"]);
    let root = root();
    let (agents, claude) = (root.join("AGENTS.md"), root.join("CLAUDE.md"));
    let mut draft = Draft::new(DECLS);
    if !absent.is_empty() {
        // The seed that the repository should have is gone, so nothing is read (git is not asked, and the host's record is not
        // looked at): the item is `missing` in all 3 cells, with the conditions that do not depend on the file kept as they are.
        let state = EntryState {
            agents_exists: agents.exists(),
            claude: claude_md(&claude),
            claude_local_exists: root.join("CLAUDE.local.md").exists(),
            agents_tracked: Ok(false),
        };
        draft.evidence.set("absentSeed", absent.clone());
        put_configured(&mut draft, &state.agents_tracked, &absent);
        put_installed(&mut draft.conds, &state, &absent);
        draft.conds.put_exc(&RECORD_LOADED, "", "seed_absent", &list(&absent));
        return vec![draft.row("C01", origin).remediation(absent_seed_remediation(&absent))];
    }
    let state = EntryState {
        agents_exists: agents.exists(),
        claude: claude_md(&claude),
        claude_local_exists: root.join("CLAUDE.local.md").exists(),
        agents_tracked: tracked("AGENTS.md"),
    };
    let (installed, remediation) = installed_cell(&state);
    let record = observe(&state, installed);
    let mut remediation = remediation_of(&state.agents_tracked, remediation);
    if let Some(fix) = &record.fix {
        remediation = sentences(
            &[remediation, fix.clone()]
                .into_iter()
                .filter(|text| !text.is_empty())
                .collect::<Vec<_>>(),
        );
    }
    draft.evidence = evidence_of(&state, &record);
    // git did not end in time: whether AGENTS.md is tracked is not known (not "untracked"); the other cells do not read git.
    put_configured(&mut draft, &state.agents_tracked, &absent);
    put_installed(&mut draft.conds, &state, &absent);
    put_record(&mut draft.conds, &record);
    vec![draft.row("C01", origin).remediation(remediation)]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(agents: bool, claude: bool, local: bool, imports: bool, tracked: bool) -> EntryState {
        EntryState {
            agents_exists: agents,
            claude: match (claude, imports) {
                (false, _) => ClaudeMd::Absent,
                (true, false) => ClaudeMd::Apart,
                (true, true) => ClaudeMd::Imports,
            },
            claude_local_exists: local,
            agents_tracked: Ok(tracked),
        }
    }

    // CLAUDE.md imports AGENTS.md only if it exists and writes `@AGENTS.md` (surrounding blank space does not matter).
    // A pair of examples per way of not importing: no file, a file without the line, and the file with it.
    #[test]
    fn claude_imports_agents_only_when_the_line_is_written() {
        let dir = crate::tempdir::TempDir::new("c01-import").expect("temp directory");
        let root = &dir.path;
        std::fs::write(root.join("without"), "# rules\n").expect("write");
        std::fs::write(root.join("with"), "\n@AGENTS.md\n\n").expect("write");
        assert!(!claude_imports_agents(&root.join("absent")));
        assert!(!claude_imports_agents(&root.join("without")));
        assert!(claude_imports_agents(&root.join("with")));
    }

    // The import is read the way the host reads it. Failing examples, one per way the host does not import: only in an
    // inline code span, only in a fenced code block (``` and ~~~), in quotes, as another path, and glued to a word. The
    // passing examples next to them: at the start of a line, after a space in a sentence, `./AGENTS.md`, and after a
    // code block that has ended.
    #[test]
    fn the_import_is_read_the_way_the_host_reads_it() {
        for failing in [
            "use `@AGENTS.md` here\n",
            "```\n@AGENTS.md\n```\n",
            "~~~md\n@AGENTS.md\n~~~\n",
            "@\"AGENTS.md\"\n",
            "@docs/AGENTS.md\n",
            "mail@AGENTS.md\n",
            "# rules\n",
        ] {
            assert!(!imports_agents(failing), "{failing:?}");
        }
        for passing in [
            "@AGENTS.md\n",
            "see @AGENTS.md for the rules\n",
            "@./AGENTS.md\n",
            "```\ncode\n```\n@AGENTS.md\n",
            "`code` and @AGENTS.md\n",
        ] {
            assert!(imports_agents(passing), "{passing:?}");
        }
    }

    // The "installed" cell takes the first case that holds. One example per case, and the neighbour that does not fall
    // in it: no AGENTS.md fails even when CLAUDE.md imports it; a CLAUDE.md that does not import fails, but without
    // CLAUDE.md alone it passes; CLAUDE.local.md is missing unless CLAUDE.md imports AGENTS.md.
    #[test]
    fn installed_cell_takes_the_first_case_that_holds() {
        let cell = |s: EntryState| installed_cell(&s).0;
        assert_eq!(cell(state(false, true, false, true, true)), FAIL);
        assert_eq!(cell(state(true, true, false, false, true)), FAIL);
        assert_eq!(cell(state(true, true, true, false, true)), FAIL);
        assert_eq!(cell(state(true, false, false, false, true)), PASS);
        assert_eq!(cell(state(true, false, true, false, true)), MISSING);
        assert_eq!(cell(state(true, true, true, true, true)), PASS);
        assert_eq!(cell(state(true, true, false, true, true)), PASS);
        let sentences: Vec<String> = [
            state(false, false, false, false, true),
            state(true, true, false, false, true),
            state(true, false, true, false, true),
            state(true, true, false, true, true),
        ]
        .iter()
        .map(|s| installed_cell(s).1)
        .collect();
        for (i, a) in sentences.iter().enumerate() {
            assert!(sentences[i + 1..].iter().all(|b| a != b));
        }
    }

    // `claudeImportsAgents` is in the evidence only when CLAUDE.md exists; the other fields follow the state.
    #[test]
    fn evidence_names_the_import_only_when_claude_md_exists() {
        let record = Observation::unchecked("stale", "", J::obj());
        let with = evidence_of(&state(true, true, false, true, true), &record);
        assert_eq!(with.get("claudeImportsAgents"), Some(&J::from(true)));
        assert_eq!(with.get("agentsTracked"), Some(&J::from(true)));
        let without = evidence_of(&state(true, false, true, false, false), &record);
        assert_ne!(without.get("claudeImportsAgents"), Some(&J::from(false)));
        assert_eq!(without.get("claudeLocalMd"), Some(&J::from(true)));
        assert_eq!(without.get("agentsTracked"), Some(&J::from(false)));
        // The reason for a cell that is not checked is in `notCheckedHere`; Codex is named as not observed.
        assert!(
            with.get(NOT_CHECKED)
                .and_then(|reasons| reasons.get("invocation"))
                .is_some()
        );
        assert_eq!(with.get("hostsNotObserved"), Some(&J::strings(&["codex"])));
    }

    // An untracked AGENTS.md replaces whatever the "installed" cell said with the request to track it; a tracked one
    // keeps it.
    #[test]
    fn untracked_agents_md_asks_to_track_first() {
        assert_eq!(remediation_of(&Ok(true), "install".to_string()), "install");
        let track = remediation_of(&Ok(false), "install".to_string());
        assert_ne!(track, "install");
        assert!(track.contains("AGENTS.md"));
    }

    // Whether AGENTS.md is tracked is not known when git did not end in time: the configured cell is not checked with the
    // reason (and the other reason of the row stays), and the remediation does not say to track it. Failing example: git
    // answered that it is not tracked (fail, and the fix says to track it). Passing example: git did not answer.
    #[test]
    fn a_timeout_of_git_leaves_the_configured_cell_not_checked() {
        let mut draft = Draft::new(DECLS);
        draft.evidence.entry(NOT_CHECKED).set("invocation", "other reason");
        assert_eq!(configured_of(&mut draft, &Ok(false), &[]), FAIL);
        assert_eq!(draft.evidence.get("timedOut"), None);
        let timed_out = Err("git ls-files --error-unmatch -- AGENTS.md".to_string());
        assert_eq!(configured_of(&mut draft, &timed_out, &[]), UNCHECKED);
        assert_eq!(draft.evidence.get("timedOut"), Some(&J::from(true)));
        let reasons = draft.evidence.get(NOT_CHECKED).expect("reasons");
        assert!(reasons.get("configured").is_some() && reasons.get("invocation").is_some());
        assert_eq!(remediation_of(&timed_out, "install".to_string()), "install");
        assert_eq!(
            evidence_of(&state_timed_out(), &Observation::unchecked("stale", "", J::obj())).get("agentsTracked"),
            Some(&J::Null)
        );
    }

    /// The value of the configured cell from the condition, and what it leaves in `evidence`.
    fn configured_of(draft: &mut Draft, tracked: &Result<bool, String>, absent: &[String]) -> Verdict {
        draft.conds = Conds::new(DECLS);
        put_configured(draft, tracked, absent);
        draft.conds.verdict("configured")
    }

    /// The 3 cells from the conditions, for the state `s` and the seed files that are missing (`absent`), with the record that
    /// says `record` for the invocation cell.
    fn cells_of(s: &EntryState, absent: &[String], record: &Observation) -> [Verdict; 3] {
        let mut draft = Draft::new(DECLS);
        put_configured(&mut draft, &s.agents_tracked, absent);
        put_installed(&mut draft.conds, s, absent);
        if absent.is_empty() {
            put_record(&mut draft.conds, record);
        } else {
            draft.conds.put_exc(&RECORD_LOADED, "", "seed_absent", &list(absent));
        }
        [
            draft.conds.verdict("configured"),
            draft.conds.verdict("installed"),
            draft.conds.verdict("invocation"),
        ]
    }

    // The conditions give the same "installed" cell as the cases of `installed_cell` for every state of the files (the fix and
    // the cell come from two places, so they are held together by this table). Failing example: any state whose conditions
    // disagree with the case.
    #[test]
    fn the_installed_conditions_agree_with_the_cases() {
        let none = Observation::unchecked("stale", "", J::obj());
        for bits in 0..8u8 {
            for claude in [ClaudeMd::Absent, ClaudeMd::Apart, ClaudeMd::Imports] {
                let s = EntryState {
                    agents_exists: bits & 1 != 0,
                    claude,
                    claude_local_exists: bits & 2 != 0,
                    agents_tracked: Ok(bits & 4 != 0),
                };
                assert_eq!(
                    cells_of(&s, &[], &none)[1],
                    installed_cell(&s).0,
                    "{bits:03b} {claude:?}"
                );
            }
        }
    }

    // A template whose AGENTS.md is not in this clone makes the 3 cells `missing` whatever else is found, and keeps the
    // conditions that do not depend on the file: a CLAUDE.md that imports AGENTS.md passes its own condition. Failing example: a
    // CLAUDE.md that does not import it is `fail` when the file is there and only `missing` when the file is not (before, the
    // whole item was `missing`). Passing example: the same clone with the file is `fail`.
    #[test]
    fn a_missing_seed_file_makes_the_three_cells_missing() {
        let absent = vec!["AGENTS.md".to_string()];
        let none = Observation::unchecked("stale", "", J::obj());
        for s in [
            state(false, false, false, false, false),
            state(false, true, false, false, false),
            state(false, true, true, true, false),
            state(false, false, true, false, false),
        ] {
            assert_eq!(cells_of(&s, &absent, &none), [MISSING, MISSING, MISSING]);
        }
        let importing = state(false, true, false, true, false);
        let mut conds = Conds::new(DECLS);
        put_installed(&mut conds, &importing, &absent);
        let list = conds.into_vec();
        let outcome = |id: &str| list.iter().find(|c| c.id == id).map(|c| c.outcome);
        assert_eq!(outcome("claude.imports_agents"), Some(Outcome::Pass));
        assert_eq!(outcome("agents.exists"), Some(Outcome::Missing));
        assert!(
            list.iter()
                .find(|c| c.id == "agents.exists")
                .unwrap()
                .reason
                .contains("AGENTS.md")
        );
        assert_eq!(cells_of(&state(true, true, false, false, true), &[], &none)[1], FAIL);
    }

    // The record gives the condition of the invocation cell: a record that is read passes or fails it, and each way it says nothing
    // is a different exception with its own reason, which is also what `notCheckedHere` holds. Failing example: an exception
    // that is not declared. Passing example: every `Why` of the record has an exception.
    #[test]
    fn the_record_gives_the_condition_of_the_invocation_cell() {
        for name in [
            "cascade",
            "direct_read",
            "not_wired",
            "no_record",
            "unreadable",
            "stale",
        ] {
            let record = Observation::unchecked(name, "log/x", J::obj());
            assert_eq!(
                cells_of(&state(true, true, false, true, true), &[], &record)[2],
                UNCHECKED,
                "{name}"
            );
            let mut conds = Conds::new(DECLS);
            put_record(&mut conds, &record);
            let list = conds.into_vec();
            assert_eq!(list.len(), 1);
            assert_eq!(list[0].outcome, Outcome::NotChecked, "{name}");
            assert_eq!(Some(list[0].reason.clone()), record.why, "{name}");
        }
        let read = |cell| Observation {
            cell,
            exc: None,
            why: None,
            fix: None,
            evidence: J::obj(),
        };
        let (loaded, not_loaded) = (read(PASS), read(FAIL));
        let s = state(true, true, false, true, true);
        assert_eq!(cells_of(&s, &[], &loaded), [PASS, PASS, PASS]);
        assert_eq!(cells_of(&s, &[], &not_loaded), [PASS, PASS, FAIL]);
    }

    fn state_timed_out() -> EntryState {
        EntryState {
            agents_tracked: Err("git".to_string()),
            ..state(true, false, false, false, true)
        }
    }
}
