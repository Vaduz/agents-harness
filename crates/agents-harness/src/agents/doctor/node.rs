//! C16 to C19 and the Node checkers of T04 (one function returns the five ids; T05 reads the same table).
//!
//! This file has the table of the checkers, the language guard of Node (C25 reads it too) and the entry that returns the five ids. The children
//! are split by what changes together. `decls` is the conditions of C16 to C19, `run` is running one listed check, `rows` is the row of a
//! checker judged from what running it came to, and `t04` is the T04 row of the names that are not a checker with its conditions.

pub mod decls;
mod rows;
mod run;
pub mod t04;

use super::common::cell::shown;
use super::common::{is_harness, root};
use super::row::{Origin, Row};
use crate::data::{PACKAGE_PREFIX, package_dir};
use crate::here;
use crate::msg;
use crate::pyjson::value::Json as J;

use rows::{Checker, Setup, guard_off_checker_row, install_command, listed_row, not_set_up_row, unlisted_row};
use run::{How, Outcome, execute};
use t04::{bad_command_names, unknown_names, unknown_names_row};

/// The name in `[node] checks` → (the doctor item, the repository-relative path of the checker).
pub const NODE_CHECKS: [(&str, &str, &str); 4] = [
    ("exports", "C16", concat!(package_dir!(), "/code/check-exports.ts")),
    ("cycles", "C17", concat!(package_dir!(), "/code/check-cycles.ts")),
    ("mocks", "C18", concat!(package_dir!(), "/code/check-mocks.ts")),
    ("deps", "C19", concat!(package_dir!(), "/deps/check-deps.ts")),
];

/// How a file in the package (`rel` is the location in the harness repository) is written in this clone, and whether it
/// exists. In the harness repository it is `rel` in the clone. In a clone in the package form, the executable bundles
/// the files of the package into the executable, so it is written as a package-relative path with the bundled mark, and
/// whether it exists is judged by the bundling.
fn package_file(rel: &str) -> (String, bool) {
    match rel.strip_prefix(PACKAGE_PREFIX) {
        Some(inner) if !is_harness() => (
            format!("{inner}{}", super::refs::bundled_in()),
            crate::data::get(inner).is_some(),
        ),
        _ => (shown(&root().join(rel)), root().join(rel).exists()),
    }
}

/// What the language guard says about Node in this clone: whether it is enabled, the reason when it is not, and the
/// runner (`npm`, `pnpm`, ...).
pub struct NodeGuard {
    /// Whether the checks of Node run. Also false when the guard cannot be read.
    pub enabled: bool,
    /// Why they do not run (the reason the guard gives, or that it cannot be read). Not read when `enabled`.
    pub reason: String,
    /// Whether `[node] enabled = false` is the cause of `enabled == false` (a setting turned it off: `disabled`). False
    /// when `auto` found no `package.json`, and when the guard cannot be read (the language is out of the scope:
    /// `skipped`).
    pub by_setting: bool,
    /// The runner of Node. `languages::node::DEFAULT_NODE_RUNNER` when it cannot be read.
    pub runner: String,
}

/// Reads the language guard of Node once for C25 and the checkers of Node, so that both turn off and fall back to the
/// default runner in the same way.
pub fn node_guard() -> NodeGuard {
    let (enabled, reason) = match crate::languages::node::enabled("node", root()) {
        Ok(found) => found,
        Err(why) => (
            false,
            msg!("doctor.node.guard_unreadable", "言語ガードを読めない: {why}", why = why),
        ),
    };
    let by_setting = !enabled && crate::languages::node::switch("node") == Ok(crate::languages::node::Switch::Off);
    let runner = crate::languages::node::runner("node", root())
        .unwrap_or_else(|_| crate::languages::node::DEFAULT_NODE_RUNNER.to_string());
    NodeGuard {
        enabled,
        reason,
        by_setting,
        runner,
    }
}

/// The row of an item that the Node guard turns off: `disabled` when `[node] enabled = false` is the cause, `skipped`
/// when the language is simply absent (or the guard cannot be read). The reason of the guard is left in evidence.
pub fn guard_off_row(id: &str, guard: &NodeGuard, extra: Option<J>, origin: Origin) -> Row {
    if guard.by_setting {
        super::row::disabled(id, &guard.reason, extra, origin)
    } else {
        super::row::skipped(id, &guard.reason, extra, origin)
    }
}

/// Whether the checkers that `[node] checks` and `[node.commands]` list exist and, if they are inside the language guard, run. An unknown
/// name (a spelling mistake) is shown in a separate line as T04.
///
/// The steps, in order: read the guard (`node_guard`), the list (`wanted_checks`) and the registered commands; find the unknown names
/// (`unknown_names`, `bad_command_names`); one row per checker of `NODE_CHECKS`, which is the first of `guard_off_row` (the guard is off:
/// `skipped`, or `disabled` when `[node] enabled = false`), `not_set_up_row` (nothing is listed or registered: `missing`),
/// `unlisted_row` (something is listed but not this one: `disabled`) and `listed_row` that applies; the T04 row
/// (`unknown_names_row`) last, only when there is an unknown name. The listed checkers run side by side (`execute`), because each reads every tracked
/// file; a registered name counts as listed without being in `[node] checks`.
pub fn check_node_checks() -> Vec<Row> {
    let origin = here!("check_node_checks");
    let guard = node_guard();
    let wanted = wanted_checks();
    let entries = command_entries();
    let unknown = unknown_names(&wanted);
    let bad_commands = bad_command_names(&entries);
    let setup = Setup {
        install: install_command(&guard.runner),
    };
    let nothing = wanted.is_empty() && entries.is_empty();
    let steps: Vec<(&str, &str, String, bool, Option<How>)> = NODE_CHECKS
        .iter()
        .map(|(name, ident, rel)| {
            let (script, exists) = package_file(rel);
            let how = if !guard.enabled || nothing {
                None
            } else if let Some(command) = crate::languages::node::command("node", name) {
                Some(How::Registered(command))
            } else if wanted.iter().any(|item| item == name) {
                Some(How::Bundled)
            } else {
                None
            };
            (*name, *ident, script, exists, how)
        })
        .collect();
    let outcomes: Vec<Option<Outcome>> = std::thread::scope(|scope| {
        let handles: Vec<_> = steps
            .iter()
            .map(|(name, _, _, exists, how)| how.as_ref().map(|how| scope.spawn(move || execute(name, how, *exists))))
            .collect();
        handles
            .into_iter()
            .map(|handle| {
                handle.map(|handle| {
                    handle.join().unwrap_or(Outcome::Ran {
                        code: 1,
                        elapsed_ms: 0,
                        output: String::new(),
                    })
                })
            })
            .collect()
    });
    let mut rows = Vec::new();
    for ((name, ident, script, exists, how), outcome) in steps.iter().zip(outcomes) {
        let checker = Checker {
            ident,
            name,
            script,
            exists: *exists,
        };
        rows.push(match (how, outcome) {
            _ if !guard.enabled => guard_off_checker_row(ident, name, script, &guard, origin),
            _ if nothing => not_set_up_row(ident, name, script, origin),
            (Some(how), Some(outcome)) => listed_row(&checker, how, outcome, &setup, origin),
            _ => unlisted_row(ident, name, script, origin),
        });
    }
    if !unknown.is_empty() || !bad_commands.is_empty() {
        rows.push(unknown_names_row(&unknown, &bad_commands, origin));
    }
    rows
}

/// The names listed in `[node] checks`; empty when the setting cannot be read.
fn wanted_checks() -> Vec<String> {
    crate::languages::node::checks("node")
        .map_or_default(|items| items.iter().map(crate::config::value::Value::python_str).collect())
}

/// The entries of `[node.commands]` as written; empty when the setting cannot be read.
fn command_entries() -> Vec<(String, crate::config::value::Value)> {
    crate::languages::node::command_entries("node").unwrap_or_default()
}
