//! Mechanically blocks, at PreToolUse, the forms that led to accidents in the past (→
//! src/agents_harness/docs/hooks.md#操作を止めるフックは-pretooluse-の-guard-だけ).
//!
//! It is called as a PreToolUse hook and reads tool_name and tool_input from the JSON on stdin. For Bash it looks at
//! tool_input.command, for the file editing tools (Write / Edit / MultiEdit / NotebookEdit) it looks at the path of
//! the write target, and for Codex's apply_patch it looks at the header of the patch. If only Bash were looked at, the
//! same forbidden forms would pass through the tools (a write to memory actually went through a tool). When a
//! forbidden form is hit, it returns permissionDecision: "deny" and shows in the reason what to run instead. Operations
//! that are irreversible but legitimate (posting, deploying, force push) are not denied for Claude but made "ask" and
//! the decision is returned to the person. Codex does not handle ask in PreToolUse, so when called with the argument
//! `agent=codex`, the same decision is changed to deny. When nothing is hit, it outputs nothing and ends with 0 (the
//! flow goes on to the normal permission decision). Only when the settings could not be read, it returns one line of
//! `systemMessage` that contains no decision (`permissionDecision` is not included, so it does not affect the
//! decision).
//!
//! What this file holds is only the order of the decisions, and the decisions themselves are in the modules for each
//! area of meaning. Which rule is at which stage (whether the override applies, and whether it is ask or deny) is
//! authoritative in the call positions in `evaluate()` and
//! `evaluate_command()` below. When adding a decision, read the module of that area of
//! meaning directly rather than a document (the code is authoritative for the setting values).
//!
//! The rules fall into two groups.
//!
//! - Generic (they apply even if `[guard]` of `.config/agent-harness.toml` is empty): staging everything, a temporary
//!   index, a commit without a pathspec, a compound with `cd`, `pkill` in the same command, `tmux kill-server` /
//!   `kill-session` that can reach the user's tmux server, a write to the agent's memory location, a write to the
//!   version pin, and force push. They are the same form of accident in every
//!   repository, so they take effect as they are. A push to the default branch from a Worker's clone or a cloud session is stopped too, but only in
//!   the PR flow (`[tasks] flow = "pr"` committed in that clone, or nothing written about the flow, which is the default; where `flow = "push"` is written it never applies).
//! - Repository-specific (they apply only for the values written in `[guard]`): paid or irreversible commands, limit
//!   flags, DB paths, the owner of the dev server, and bare runners (`BARE_RUNNERS`). They do not apply while left
//!   empty. The list of keys and the behavior when empty are authoritative in `guard()` of
//!   `crates/agents-harness/src/config/defaults.rs`.
//!
//! The destination added to the deny reason is taken from `[guard.docs]` (it disappears from the text when unset).
//! Where this repository's rules are written appears in the reason text only once it is written there.
//!
//! A refusal of a Bash command with several parts also says that none of them ran (`parts::note`).
//!
//! A Bash command is turned into the form to be read by `command_text::command_text()` before the rules (→
//! docs/decisions/guard.md#guard-は改行を区切りとし-heredoc-の本文を規則から外す). A newline outside quotes becomes a
//! separator, and the body of a heredoc is excluded from the rules when the receiver does not execute the body (the
//! body passed to a shell remains). Edit this file with Edit / Write (not Bash).

pub mod command_text;
pub mod common;
pub mod dev_server;
pub mod git;
pub mod memory;
pub mod mise_pin;
pub mod parts;
pub mod pipeline;
pub mod pipeline_read;
pub mod protected;
pub mod publish;
pub mod push;
pub mod tmux_server;
pub mod worktree;
pub mod wrappers;

use std::io::Read;

use common::{Decision, Guard, Verdict};

use super::truthy;
use crate::github_news;
use crate::pyjson::{self, value::Json};
use crate::{config, msg};

/// Tools that have a write target path (the routes other than Bash).
const FILE_TOOLS: &[&str] = &["Write", "Edit", "MultiEdit", "NotebookEdit"];

/// The paths the agent must not write, in the order they are decided (the memory location, then the version pin). The
/// three routes (Bash, the file tools, apply_patch) are decided by the same methods for both
/// (→ `crates/agents-harness/src/hooks/guard/protected.rs`).
const PROTECTED: &[&dyn protected::Protected] = &[&memory::AgentMemory, &mise_pin::VersionPin];

/// The only override (→ src/agents_harness/docs/hooks.md#agent_guard_ok1-で外せる規則). Only the decisions placed after `if override`
/// in `evaluate_command()` are exempted.
const OVERRIDE_TOKEN: &str = "AGENT_GUARD_OK=1"; // harness:allow-key named-value: the documented override word of the guard, not a key

/// Decides on the payload. Err when something is hit (the first one hit).
pub fn evaluate(guard: &mut Guard, payload: &serde_json::Value) -> Verdict {
    guard.cwd = payload
        .get("cwd")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .to_string();
    let tool = match payload.get("tool_name").filter(|value| truthy(value)) {
        None => "Bash".to_string(),
        Some(serde_json::Value::String(name)) => name.clone(),
        Some(_) => return Ok(()),
    };
    let empty = serde_json::Value::Object(serde_json::Map::new());
    let tool_input = payload
        .get("tool_input")
        .filter(|value| value.is_object())
        .unwrap_or(&empty);
    if tool == "apply_patch" {
        for rule in PROTECTED {
            rule.check_apply_patch(guard, tool_input)?;
        }
        return Ok(());
    }
    if FILE_TOOLS.contains(&tool.as_str()) {
        for rule in PROTECTED {
            rule.check_file_write(guard, &tool, tool_input)?;
        }
        return Ok(());
    }
    if tool != "Bash" {
        return Ok(());
    }
    let command = tool_input
        .get("command")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    if command.trim().is_empty() {
        return Ok(());
    }
    evaluate_command(guard, command).map_err(|decision| parts::note(decision, &command_text::command_text(command)))
}

/// The rules on the command line of a Bash call.
fn evaluate_command(guard: &mut Guard, command: &str) -> Verdict {
    // The rule about published names reads the command as it was typed: it needs the quoting and the bodies of the
    // heredocs.
    let typed = command;
    let plan = if guard.cfg("PRIVATE_NAMES").truthy() {
        publish::plan(typed, &guard.cwd, std::env::var("HOME").ok())
    } else {
        None
    };
    // Turn it into the form the rules read (newlines become separators, and bodies of heredocs that are not executed
    // are removed).
    let command = command_text::command_text(command);
    let raw_segs = common::segments(&command);
    // Each segment is read once (`common::peel`) into two forms. A rule that matches a program by name (git, pkill, cd) reads
    // `segs`; a rule that asks how a command was launched (a bare runner, a launcher's script, a dev server) reads `launched`.
    let peeled: Vec<common::Peeled> = raw_segs.iter().map(|raw| common::peel(raw)).collect();
    let segs: Vec<Vec<String>> = peeled
        .iter()
        .map(|read| read.program.clone())
        .filter(|seg| !seg.is_empty())
        .collect();
    // The memory and version pin rules look at the raw segments (so that paths put in assignments are not dropped).
    for rule in PROTECTED {
        rule.check_command(guard, &command, &raw_segs)?;
    }
    if segs.is_empty() && peeled.iter().all(|read| read.launched.is_empty()) && plan.is_none() {
        return Ok(());
    }
    let override_ok = raw_segs.iter().flatten().any(|token| token == OVERRIDE_TOKEN);
    // The only reading of the working tree. The decisions below take it from `guard.facts` and do no I/O.
    guard.facts = worktree::read(guard, &segs, plan.as_ref(), override_ok);

    // What is published cannot be taken back: the override does not lift it.
    if let Some(plan) = &plan {
        publish::check(guard, typed, plan)?;
    }

    dev_server::check_pkill_mixed(guard, &segs, &command)?;
    // Ending the user's tmux server is not lifted by the override: it is placed before `if override_ok`.
    tmux_server::check_tmux_kill(guard, &command)?;
    if guard.git_on("FORBID_TEMP_INDEX") {
        git::check_git_index_file(guard, &raw_segs)?;
    }
    git::check_cd_git_compound(guard, &segs)?;
    for read in &peeled {
        let (seg, launched) = (&read.program, &read.launched);
        if !seg.is_empty() {
            if guard.git_on("FORBID_ADD_ALL") {
                git::check_git_add_all(guard, seg)?;
            }
            git::check_git_discard_db(guard, seg)?;
        }
        if !launched.is_empty() {
            dev_server::check_bare_npm(guard, launched)?;
            // Irreversible publication is asked about regardless of the override (the prompt itself serves as the
            // confirmation).
            pipeline::check_irreversible(guard, launched)?;
        }
        if !seg.is_empty() && !override_ok {
            // A commit without a pathspec is on the "there are legitimate runs too" side. It is placed at the stage that
            // lets it through once confirmed. A `--no-verify` commit is on the same side.
            //
            // Each rule inside has its own switch.
            git::check_git_commit(guard, seg)?;
            // A push to the default branch from a Worker's clone or a cloud session in the PR flow is on the same side: a person may allow one.
            push::check_push_to_default(guard, seg)?;
        }
        // A force push is asked about after the denials, in every written form: a force push to the default branch from a
        // PR-flow Worker is denied (user decision, 2026-12-05), and the override lifts that deny, so the question comes
        // here for every force push that is let through.
        if !seg.is_empty() {
            push::check_force_push(guard, seg)?;
            // A push that deletes a branch on the remote or mirrors is asked about at the same place, in every written form (user decision, 2026-12-05).
            push::check_delete_push(guard, seg)?;
        }
        if override_ok {
            continue;
        }
        if !launched.is_empty() {
            dev_server::check_dev_owner(guard, launched)?;
            dev_server::check_direct_dev_server(guard, launched)?;
            dev_server::check_db_owner_claim(guard, launched)?;
            pipeline::check_pipeline_flags(guard, launched)?;
        }
    }
    Ok(())
}

/// The JSON when something is hit (if the settings could not be read, one line of `systemMessage` is added separately
/// from the decision).
pub fn respond(decision: &Decision) -> String {
    let (name, reason) = match decision {
        Decision::Deny(reason) => ("deny", reason),
        Decision::Ask(reason) => ("ask", reason),
    };
    let mut entries = vec![(
        "hookSpecificOutput",
        Json::object(vec![
            ("hookEventName", Json::str("PreToolUse")),
            ("permissionDecision", Json::str(name)),
            ("permissionDecisionReason", Json::str(reason)),
        ]),
    )];
    let warning = config::load::warning();
    if !warning.is_empty() {
        entries.push(("systemMessage", Json::Str(warning)));
    }
    pyjson::dump::dumps(&Json::object(entries))
}

/// The output when nothing is hit (only `systemMessage` if the settings could not be read; empty if they could).
fn pass_through() -> String {
    let warning = config::load::warning();
    if warning.is_empty() {
        String::new()
    } else {
        pyjson::dump::dumps(&Json::object(vec![("systemMessage", Json::Str(warning))]))
    }
}

/// Reads the decision from the stdout of guard (no output and JSON that contains no decision are allow; anything
/// that is not JSON is broken output). Used by guard-cases and the decision table.
pub fn decision_of(stdout: &str) -> String {
    if stdout.trim().is_empty() {
        return "allow".to_string();
    }
    let parsed: serde_json::Value = match serde_json::from_str(stdout) {
        Ok(parsed) => parsed,
        Err(err) => return format!("bad-output: {}", crate::reasons::json_error(stdout, &err)),
    };
    let Some(object) = parsed.as_object() else {
        return format!("bad-output: {}", msg!("guard.not_an_object", "JSON の object ではない"));
    };
    match object
        .get("hookSpecificOutput")
        .and_then(|specific| specific.get("permissionDecision"))
    {
        Some(serde_json::Value::String(decision)) => decision.clone(),
        Some(other) => other.to_string(),
        None => "allow".to_string(),
    }
}

/// Leaves the digest of what an allowed `gh` command sends, so that the watch does not tell the Organizer what an agent here wrote. It says nothing and denies nothing, and it is not a decision: the
/// rules above stay free of writing.
fn record_sent(cwd: &str, payload: &serde_json::Value) {
    if payload
        .get("tool_name")
        .is_some_and(|tool| truthy(tool) && tool != "Bash")
    {
        return;
    }
    if let Some(command) = payload
        .get("tool_input")
        .and_then(|input| input.get("command"))
        .and_then(serde_json::Value::as_str)
    {
        github_news::io::written::record_command(command, cwd, std::env::var("HOME").ok());
    }
}

/// `hook guard [agent=<name>]`.
pub fn main(args: &[String]) -> i32 {
    let mut guard = Guard::load(common::agent_from_args(args));
    let mut raw = Vec::new();
    let _ = std::io::stdin().read_to_end(&mut raw);
    // Reads the same range as Python's json.load (a payload containing an unpaired surrogate or NaN is also decided
    // on; →
    // docs/decisions/guard.md#hook-の入力は-serde_json-で読めなければ-pyjson-の読み手で読み直す).
    let payload = String::from_utf8(raw)
        .ok()
        .and_then(|text| pyjson::serde_value::loads_value(&text).ok());
    let out = match payload {
        Some(payload) if payload.is_object() => {
            if let Err(decision) = evaluate(&mut guard, &payload) {
                respond(&decision)
            } else {
                record_sent(&guard.cwd, &payload);
                pass_through()
            }
        }
        Some(_) => {
            // A payload that is not an object is dropped without giving a decision (the exit code is 1, and the command
            // goes through).
            eprintln!(
                "guard: {}",
                msg!("guard.payload_not_an_object", "payload が JSON の object ではない")
            );
            return 1;
        }
        None => pass_through(),
    };
    if !out.is_empty() {
        print!("{out}");
    }
    0
}
