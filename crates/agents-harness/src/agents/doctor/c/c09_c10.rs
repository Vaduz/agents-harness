//! C09 and C10: the per-session ledger and the check at the end of a turn.
//!
//! The two items are returned by one function, because they launch hooks in the same temporary repository. This file has the sentence of the
//! condition that both declare, the rows for a clone that cannot start hooks, and the entry. The children are split by what changes together:
//! `c09` is the ledger, `c10` is the Stop, and `repo` is the temporary repository and the reading of the calls that the recording tool wrote.

pub mod c09;
pub mod c10;
mod repo;

use crate::agents::doctor::common::install::{bootstrap_missing, harness_install};
use crate::agents::doctor::common::is_harness;
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Per, Reach, fixed_pass};
use crate::agents::doctor::conditions::reused_decls::NO_BOOTSTRAP;
use crate::agents::doctor::row::{Origin, Row};
use crate::agents::doctor::words::list;
use crate::i18n::Lang;
use crate::{here, msg_in};

use super::launch::probe_dir;
use repo::{Fixture, build_fixture, read_calls, run_hook, split_calls};

/// The sentence of the condition that the executable which launches the hooks is there (`LAUNCHABLE`).
fn launchable_text(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.c09.cond.launchable",
        "フックを起動できる実行ファイルがある（ハーネスのリポジトリでは点検を実行している実行ファイル、ハーネスを入れたリポジトリでは固定したバージョンの実行ファイル）"
    )
}

/// The configured cell that C09 and C10 declare alike: nothing to check, `missing` when there is no bootstrap.
pub(super) static CONFIGURED: Decl = fixed_pass("configured.fixed", "configured", &[NO_BOOTSTRAP]);

/// The condition that the executable which launches the hooks is there, for the installed cell (C09 and C10 declare it alike).
pub(super) static LAUNCHABLE: Decl = Decl {
    id: "hook.launchable",
    cell: CellOf::One("installed"),
    per: Per::One,
    text: launchable_text,
    exceptions: &[NO_BOOTSTRAP],
    reach: Reach::Always,
};

/// The rows when the harness is not launched from a clone that can start hooks. If the pinned version cannot be launched,
/// both C09 and C10 fail the "installed" cell (and the "invocation" cell is not checked); if there is no bootstrap, both
/// are not set up (all 3 cells are missing, and the remediation says that sync delivers bootstrap). `None` when hooks can
/// be started (the harness repository, or a package form whose install and bootstrap are sound).
fn unavailable_rows(origin: Origin) -> Option<Vec<Row>> {
    if is_harness() {
        return None;
    }
    let problems = &harness_install().problems;
    if !problems.is_empty() {
        let reason = list(problems);
        return Some(vec![
            c09::install_problem_row(problems, &reason, origin),
            c10::install_problem_row(problems, &reason, origin),
        ]);
    }
    let why = bootstrap_missing()?;
    Some(vec![
        c09::no_bootstrap_row(&why, origin),
        c10::no_bootstrap_row(&why, origin),
    ])
}

/// C09 and C10: whether the edit ledger is split per session (C09), and whether Stop checks only its own edits (C10).
/// Launches hooks in a temporary repository and observes them with the recording tool that stands in for formatting and
/// checking.
///
/// It calls the stage functions in this order: `unavailable_rows` (1, a clone that cannot start hooks) → `build_fixture`
/// (2, the temporary repository) → `run_hook` `post-format` for two sessions, then `read_calls`, `split_calls`,
/// `formatted_paths`, `ledger_rows` and `c09_row` of `c09` (3, C09) → `run_hook` `session-stop` twice, then `split_calls` and
/// `c10_row` of `c10` (4, C10).
pub fn check_c09_c10() -> Vec<Row> {
    let origin = here!("check_c09_c10");
    if let Some(rows) = unavailable_rows(origin) {
        return rows;
    }
    let scratch = probe_dir("c09");
    let Fixture {
        repo,
        env,
        git_timed_out,
    } = build_fixture(&scratch.path);
    let (session_a, session_b) = ("aaaaaaaa-1111", "bbbbbbbb-2222");
    let cwd = repo.display().to_string();
    // The first process that did not end in time, for each of the two items.
    let fixture = git_timed_out.then(|| "git".to_string());
    let mut format_timed_out = fixture.clone();
    for (session, file) in [(session_a, "a.txt"), (session_b, "b.txt")] {
        let payload = serde_json::json!({"cwd": cwd, "session_id": session, "tool_input": {"file_path": file}});
        let timed_out = run_hook(&repo, &env, "post-format", payload);
        format_timed_out = format_timed_out.or(timed_out);
    }
    let format_log = read_calls(&repo);
    let ledgers = c09::Ledgers {
        a: c09::ledger_rows(&repo, session_a),
        b: c09::ledger_rows(&repo, session_b),
        exist: c09::ledger_path(&repo, session_a).exists() && c09::ledger_path(&repo, session_b).exists(),
        formatted: c09::formatted_paths(&split_calls(&format_log)),
    };
    let ledger = c09::c09_row(ledgers, format_timed_out.as_deref(), origin);
    let stop = serde_json::json!({"cwd": cwd, "session_id": session_a});
    let mut stop_timed_out = fixture.or(format_timed_out);
    stop_timed_out = stop_timed_out.or(run_hook(&repo, &env, "session-stop", stop.clone()));
    let after = read_calls(&repo);
    let new_calls = split_calls(after.get(format_log.len()..).unwrap_or(""));
    stop_timed_out = stop_timed_out.or(run_hook(&repo, &env, "session-stop", stop));
    let skipped_second = read_calls(&repo) == after;
    vec![
        ledger,
        c10::c10_row(&new_calls, skipped_second, stop_timed_out.as_deref(), origin),
    ]
}
