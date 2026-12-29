//! C04: the wiring of PreToolUse.

use crate::agents::doctor::common::cell::verdict;
use crate::agents::doctor::common::draft::Draft;
use crate::agents::doctor::common::install::{env_remediation, harness_install, pinned_before_bootstrap};
use crate::agents::doctor::common::spawn::run_with;
use crate::agents::doctor::common::{is_harness, root};
use crate::agents::doctor::conditions::conds::{Conds, Outcome};
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Exc, Form, Per, Reach};
use crate::agents::doctor::conditions::reused_decls::{CASCADE_ENV, PROCESS_TIMED_OUT};
use crate::agents::doctor::conditions::words::Arg;
use crate::agents::doctor::row::{FAIL, Origin, PASS, Row, Verdict};
use crate::agents::doctor::words::{list, notes};
use crate::delivery::required::CLAUDE_SETTINGS;
use crate::i18n::Lang;
use crate::pyjson::value::Json as J;
use crate::strings::json_strings_only;
use crate::{here, msg, msg_in};

use super::files::read_json;
use super::launch::{TIMED_OUT, decision_of};

/// One inspected hook definition: its line in the evidence, the call target (empty when the form is not known), and the
/// arguments passed to it.
struct HookEntry {
    row: J,
    script: String,
    args: Vec<String>,
}

impl HookEntry {
    /// A definition whose form is not known: it has no call target.
    fn unknown(row: J) -> Self {
        Self {
            row,
            script: String::new(),
            args: Vec::new(),
        }
    }
}

/// From one hook definition, takes out the call target and timeout and checks that it exists. Reads only the known form
/// that calls bootstrap by path, `"<root>/<bootstrap path>" [args]`. The bootstrap path is compared as a whole
/// (`githooks::ENTRY` or `githooks::HARNESS_ENTRY`). In a clone whose pinned version delivers bootstrap under a previous
/// name (`pinned_before_bootstrap`), the previous names (`githooks::PREVIOUS_ENTRIES`) are also read as the bootstrap
/// of that version (→
/// docs/decisions/doctor.md#bootstrap-が無い-clone-では-hook-を起動せず-t10-の-1-件に数える).
fn inspect_hook_entry(entry: &serde_json::Value) -> HookEntry {
    let command = entry
        .get("command")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .to_string();
    let mut row = J::obj();
    row.set("command", command.as_str())
        .set("timeout", entry.get("timeout").map_or(J::Null, J::from))
        .set("script", "")
        .set("known", false);
    let Ok(tokens) = crate::pyshlex::split_plain(&command) else {
        return HookEntry::unknown(row);
    };
    let Some(first) = tokens.first() else {
        return HookEntry::unknown(row);
    };
    let head = ["$CLAUDE_PROJECT_DIR/", "$(git rev-parse --show-toplevel)/"]
        .iter()
        .find_map(|prefix| first.strip_prefix(prefix))
        .unwrap_or(first);
    let previous = crate::githooks::PREVIOUS_ENTRIES.contains(&head) && pinned_before_bootstrap();
    if head != first.as_str() && ([crate::githooks::ENTRY, crate::githooks::HARNESS_ENTRY].contains(&head) || previous)
    {
        let args: Vec<String> = tokens[1..].to_vec();
        row.set("script", head)
            .set("known", true)
            .set("scriptExists", root().join(head).exists())
            .set("args", args.clone())
            .set("direct", true);
        if previous {
            row.set("previousName", true);
        }
        return HookEntry {
            row,
            script: head.to_string(),
            args,
        };
    }
    HookEntry::unknown(row)
}

fn no_wiring_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.c04.cond.no_wiring",
        "フックの設定ファイルが読めないか、PreToolUse のフックが無いので、確認していない"
    )
}

fn cascade_wiring_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.c04.cascade_wiring",
        "「設定」が fail なので、「実体」と「動作」は確認していない"
    )
}

fn cascade_installed_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.c04.cascade_installed",
        "「実体」が fail なので、guard を実行して確認していない"
    )
}

/// The exception of a condition that needs the wiring: the JSON cannot be read, or there is no PreToolUse, so it is not checked.
const NO_WIRING: Exc = Exc {
    name: "no_wiring",
    outcome: Outcome::NotChecked,
    arg: Arg::None,
    reason: no_wiring_reason,
};

const CASCADE_WIRING: Exc = Exc {
    name: "cascade_wiring",
    outcome: Outcome::NotChecked,
    arg: Arg::None,
    reason: cascade_wiring_reason,
};

/// The declarations of one host's wiring. C04-claude and C04-codex have the same conditions; they differ in the file and in the
/// tools the matcher must list, so each host has its own (made by `wiring!`).
pub struct Wiring {
    ident: &'static str,
    file: &'static str,
    tools: &'static [&'static str],
    pub decls: &'static [&'static Decl],
    readable: &'static Decl,
    block: &'static Decl,
    matcher: &'static Decl,
    hooks: &'static Decl,
    targets: &'static Decl,
    pin: &'static Decl,
    guard: &'static Decl,
}

macro_rules! wiring {
    ($host:ident, $ident:literal, $file:expr, [$($tool:literal),+ $(,)?]) => {
        pub mod $host {
            use super::*;

            static READABLE: Decl = Decl {
                id: "wiring.readable",
                cell: CellOf::One("configured"),
                per: Per::One,
                text: |lang, _| {
                    msg_in!(lang, "doctor.c04.cond.readable", "{file} が JSON として読める", file = $file)
                },
                exceptions: &[],
                reach: Reach::Always,
            };
            static BLOCK: Decl = Decl {
                id: "wiring.pretooluse",
                cell: CellOf::One("configured"),
                per: Per::One,
                text: |lang, _| msg_in!(lang, "doctor.c04.cond.block", "PreToolUse にブロックがある"),
                exceptions: &[NO_WIRING],
                reach: Reach::Always,
            };
            static MATCHER: Decl = Decl {
                id: "matcher",
                cell: CellOf::One("configured"),
                per: Per::Fixed(&[$($tool),+]),
                text: |lang, tool| {
                    msg_in!(
                        lang,
                        "doctor.c04.cond.matcher",
                        "点検するブロックの matcher が {tool} を含む",
                        tool = tool
                    )
                },
                exceptions: &[NO_WIRING],
                reach: Reach::Always,
            };
            static HOOKS: Decl = Decl {
                id: "hooks.some",
                cell: CellOf::One("configured"),
                per: Per::One,
                text: |lang, _| {
                    msg_in!(lang, "doctor.c04.cond.hooks", "点検するブロックに、点検するフックが 1 つ以上ある")
                },
                exceptions: &[NO_WIRING],
                reach: Reach::Always,
            };
            static TARGETS: Decl = Decl {
                id: "hooks.targets",
                cell: CellOf::One("installed"),
                per: Per::One,
                text: |lang, _| {
                    msg_in!(
                        lang,
                        "doctor.c04.cond.targets",
                        "点検するフックの command がすべて、bootstrap をパスで呼ぶ決まった形で、呼び出し先がある"
                    )
                },
                exceptions: &[CASCADE_WIRING],
                reach: Reach::Always,
            };
            static PIN: Decl = Decl {
                id: "pin.launchable",
                cell: CellOf::One("installed"),
                per: Per::One,
                text: |lang, _| {
                    msg_in!(
                        lang,
                        "doctor.c04.cond.pin",
                        "固定したバージョンを起動できる"
                    )
                },
                exceptions: &[CASCADE_WIRING],
                reach: Reach::Only(Form::Package),
            };
            static GUARD: Decl = Decl {
                id: "guard.denies",
                cell: CellOf::One("invocation"),
                per: Per::One,
                text: |lang, _| {
                    msg_in!(
                        lang,
                        "doctor.c04.cond.guard",
                        "点検する最初のフックに、Bash の `git add -A` を渡すと deny になる"
                    )
                },
                exceptions: &[
                    CASCADE_WIRING,
                    Exc {
                        name: "cascade_installed",
                        outcome: Outcome::NotChecked,
                        arg: Arg::None,
                        reason: cascade_installed_reason,
                    },
                    CASCADE_ENV,
                    PROCESS_TIMED_OUT,
                ],
                reach: Reach::Always,
            };

            /// The declarations of this host, in the order they are shown.
            pub static WIRING: Wiring = Wiring {
                ident: $ident,
                file: $file,
                tools: &[$($tool),+],
                decls: &[&READABLE, &BLOCK, &MATCHER, &HOOKS, &TARGETS, &PIN, &GUARD],
                readable: &READABLE,
                block: &BLOCK,
                matcher: &MATCHER,
                hooks: &HOOKS,
                targets: &TARGETS,
                pin: &PIN,
                guard: &GUARD,
            };
        }
    };
}

wiring!(
    claude,
    "C04-claude",
    CLAUDE_SETTINGS,
    ["Bash", "Write", "Edit", "MultiEdit", "NotebookEdit"]
);
wiring!(
    codex,
    "C04-codex",
    ".agents/hooks.json",
    ["Bash", "apply_patch", "Edit", "Write"]
);

/// Puts the conditions that need the wiring as not checked, for a wiring that cannot be read or has no PreToolUse: the ones of
/// the configured cell (`NO_WIRING`), then the installed cell and the invocation cell (`CASCADE_WIRING`, whose reason is also put
/// in `notCheckedHere`).
fn put_without_wiring(draft: &mut Draft, w: &Wiring, with_block: bool) {
    if with_block {
        draft.conds.put_exc(w.block, "", "no_wiring", "");
    }
    for tool in w.tools {
        draft.conds.put_exc(w.matcher, tool, "no_wiring", "");
    }
    draft.conds.put_exc(w.hooks, "", "no_wiring", "");
    draft.put_not_checked(w.targets, "", "cascade_wiring", "");
    if !is_harness() {
        draft.put_not_checked(w.pin, "", "cascade_wiring", "");
    }
    draft.put_not_checked(w.guard, "", "cascade_wiring", "");
}

/// The row when the wiring's JSON cannot be read (the cells are fail, not checked, not checked).
fn unreadable_row(w: &Wiring, evidence: J, error: String, origin: Origin) -> Row {
    let mut draft = Draft::of(Conds::new(w.decls), evidence);
    draft.conds.put(w.readable, "", Outcome::Fail, error.as_str());
    draft.evidence.set("error", error);
    put_without_wiring(&mut draft, w, true);
    draft
        .row(w.ident, origin)
        .remediation(msg!("doctor.c04.unreadable", "{file} が JSON として読めないので、JSON の書式を直す。ファイルが無ければ、ハーネスを入れたリポジトリでは harness sync を実行する", file = w.file))
}

/// The row when there is no PreToolUse wiring (the cells are fail, not checked, not checked).
fn no_wiring_row(w: &Wiring, evidence: J, origin: Origin) -> Row {
    let mut draft = Draft::of(Conds::new(w.decls), evidence);
    draft.conds.put(w.readable, "", Outcome::Pass, "");
    draft.conds.put(w.block, "", Outcome::Fail, "");
    put_without_wiring(&mut draft, w, false);
    draft
        .row(w.ident, origin)
        .remediation(msg!("doctor.c04.no_wiring", "{file} に PreToolUse のフックが無い。ハーネスを入れたリポジトリでは harness sync を実行する。ハーネスのリポジトリでは、bootstrap の hook guard を呼ぶフックを {file} に書く", file = w.file))
}

/// Whether a hook definition is the harness's own (its command points to the bootstrap or a previous version's bootstrap).
fn is_harness_hook(hook: &serde_json::Value) -> bool {
    hook.get("command")
        .and_then(serde_json::Value::as_str)
        .is_some_and(crate::agents::sync::merge::is_harness_command)
}

/// The hook definitions of a block (empty when it has none).
fn hooks_of(block: &serde_json::Value) -> &[serde_json::Value] {
    block
        .get("hooks")
        .and_then(serde_json::Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// The block to inspect: the first block with a hook of the harness. A derived repository may have blocks of its own with
/// another matcher before it (sync appends the harness's block after them), so the position is not used. When no block has a
/// hook of the harness, the first block (so that the wiring without the guard is still reported by what it lacks).
fn target_block(blocks: &[serde_json::Value]) -> Option<&serde_json::Value> {
    blocks
        .iter()
        .find(|block| hooks_of(block).iter().any(is_harness_hook))
        .or_else(|| blocks.first())
}

/// The hooks to inspect in the block: the hooks of the harness when the block has any (the hooks of the derived repository
/// beside them are its own and are not read), otherwise all of them.
fn target_hooks(block: &serde_json::Value) -> Vec<serde_json::Value> {
    let hooks = hooks_of(block);
    if hooks.iter().any(is_harness_hook) {
        hooks.iter().filter(|hook| is_harness_hook(hook)).cloned().collect()
    } else {
        hooks.to_vec()
    }
}

/// Splits `want_tools` by whether the matcher (tool names joined by `|`) lists them: (matched, missing), each sorted.
fn match_tools<'a>(matcher: &str, want_tools: &[&'a str]) -> (Vec<&'a str>, Vec<&'a str>) {
    let listed: Vec<&str> = matcher.split('|').collect();
    let (mut matched, mut missing): (Vec<&str>, Vec<&str>) =
        want_tools.iter().copied().partition(|tool| listed.contains(tool));
    matched.sort_unstable();
    missing.sort_unstable();
    (matched, missing)
}

/// Adds the matcher, the matched and missing tools, and the inspected hooks to the evidence.
fn add_wiring_evidence(
    evidence: &mut J,
    matcher: &str,
    (matched, missing): (&[&str], &[&str]),
    inspected: &[HookEntry],
) {
    evidence
        .set("matcher", matcher)
        .set("matchedTools", J::strings(matched))
        .set("missingTools", J::strings(missing))
        .set(
            "hooks",
            J::Array(inspected.iter().map(|hook| hook.row.clone()).collect()),
        );
}

/// The first cell: pass when no tool is missing in the matcher and there is at least one hook.
fn configured_of(missing: &[&str], inspected: &[HookEntry]) -> Verdict {
    verdict(missing.is_empty() && !inspected.is_empty())
}

/// The second cell: pass when there is at least one hook and the call target of every hook exists.
fn installed_of(inspected: &[HookEntry]) -> Verdict {
    verdict(
        !inspected.is_empty()
            && inspected
                .iter()
                .all(|hook| hook.row.get("scriptExists") == Some(&J::Bool(true))),
    )
}

/// Passes `git add -A` as a Bash call to the wired guard, adds the probe to the evidence, and returns the decision it
/// printed (`TIMED_OUT` if the guard did not end in time).
fn probe_guard(evidence: &mut J, script: &str, args: &[String]) -> String {
    let root = root();
    let payload = serde_json::json!({"cwd": root.display().to_string(), "tool_name": "Bash", "tool_input": {"command": "git add -A"}});
    let program = root.join(script).to_string_lossy().into_owned();
    let mut argv = vec![program.as_str()];
    argv.extend(args.iter().map(String::as_str));
    let out = run_with(&argv, root, Some(&payload.to_string()), &[], false);
    let decided = if out.timed_out {
        TIMED_OUT.to_string()
    } else {
        decision_of(&out.stdout)
    };
    let mut probe = J::obj();
    probe.set("command", "git add -A").set("decision", decided.as_str());
    if !out.timed_out {
        probe.set("exit", i64::from(out.code));
    }
    evidence.set("probe", probe);
    decided
}

/// The wired guard as written in the reason of a timeout: the script and its arguments.
fn shown_command(script: &str, args: &[String]) -> String {
    std::iter::once(script)
        .chain(args.iter().map(String::as_str))
        .collect::<Vec<_>>()
        .join(" ")
}

/// What to fix: the matcher and call target (when the first or second cell is not pass) and the guard (when it does not deny; `decided` is
/// its decision).
fn problems_of(file: &str, configured: Verdict, installed: Verdict, invocation: Verdict, decided: &str) -> Vec<String> {
    let mut problems = Vec::new();
    if configured != PASS || installed != PASS {
        problems.push(msg!(
            "doctor.c04.fix",
            "{file} の PreToolUse の matcher と command を直す（command は bootstrap をパスで呼ぶ。満たしていない条件は `harness doctor -v` で確認する）",
            file = file
        ));
    }
    if invocation == FAIL {
        problems.push(msg!(
            "doctor.c04.not_denied",
            "{file} に設定した guard が `git add -A` を deny にしない（判定: {decision}）。PreToolUse の command が bootstrap の hook guard を呼ぶように直す",
            file = file,
            decision = decided
        ));
    }
    problems
}

/// Whether the host's PreToolUse wiring points at the guard and actually blocks (C04-claude and C04-codex).
/// The wiring's command (in a clone in the package form, the delivered bootstrap) is launched as it is. The stages are
/// called in this order: read the JSON (`unreadable_row`) → take out the block to inspect (`target_block`, `no_wiring_row`) → `match_tools`
/// and `inspect_hook_entry` (the matcher and the hooks) → `add_wiring_evidence` → `configured_of` and `installed_of`
/// (the first two cells) → `probe_guard` (the third cell, only when a hook to inspect exists) → `problems_of`.
fn check_pretooluse(w: &Wiring) -> Vec<Row> {
    let origin = || here!("check_pretooluse");
    let rel = w.file;
    let path = root().join(rel);
    let mut draft = Draft::new(w.decls);
    draft.evidence.set(
        "file",
        if path.exists() {
            rel.to_string()
        } else {
            path.display().to_string()
        },
    );
    let data = match read_json(&path) {
        Ok(data) => data,
        Err(error) => return vec![unreadable_row(w, draft.evidence, error, origin())],
    };
    let entries = data
        .get("hooks")
        .and_then(|hooks| hooks.get("PreToolUse"))
        .and_then(serde_json::Value::as_array);
    let Some(block) = entries.and_then(|entries| target_block(entries)) else {
        return vec![no_wiring_row(w, draft.evidence, origin())];
    };
    let matcher = block.get("matcher").and_then(serde_json::Value::as_str).unwrap_or("");
    let (matched, missing) = match_tools(matcher, w.tools);
    let hooks = target_hooks(block);
    let inspected: Vec<HookEntry> = hooks.iter().map(inspect_hook_entry).collect();
    add_wiring_evidence(&mut draft.evidence, matcher, (&matched, &missing), &inspected);
    draft.conds.put(w.readable, "", Outcome::Pass, "");
    draft.conds.put(w.block, "", Outcome::Pass, "");
    for tool in w.tools {
        draft.conds.check(w.matcher, tool, matched.contains(tool));
    }
    draft.conds.check(w.hooks, "", !inspected.is_empty());
    let configured = configured_of(&missing, &inspected);
    let target_exists = installed_of(&inspected);
    put_targets(&mut draft.conds, w, &inspected, target_exists == PASS);
    // In a clone in the package form, the wiring's command is the delivered bootstrap, which installs the pinned version
    // when it is not installed. The doctor does not install (→ docs/decisions/doctor.md#c04-は固定したバージョンが入っていない-clone-で-guard-を起動せず実体の欄を-fail-にする),
    // so it does not launch the guard when the pinned version cannot be launched, and reports it the same way as C05 and C11.
    let env_problems: Vec<String> = if is_harness() {
        Vec::new()
    } else {
        harness_install().problems.clone()
    };
    if target_exists == PASS && !env_problems.is_empty() {
        draft
            .evidence
            .set("treeForm", "package")
            .set("env", env_problems.clone());
    }
    if !is_harness() {
        draft.conds.check(w.pin, "", env_problems.is_empty());
    }
    let installed_ok = target_exists == PASS && env_problems.is_empty();
    let (script, args) = inspected
        .first()
        .map_or_default(|hook| (hook.script.clone(), hook.args.clone()));
    let mut decided = String::new();
    if installed_ok && !script.is_empty() {
        decided = probe_guard(&mut draft.evidence, &script, &args);
        if decided == TIMED_OUT {
            let shown = shown_command(&script, &args);
            draft.put_timed_out(w.guard, "", &shown);
        } else {
            draft.conds.check(w.guard, "", decided == "deny");
        }
    } else {
        // The call target does not exist or the pinned version cannot be launched (the second cell failed), so the guard
        // is not launched.
        let name = if env_problems.is_empty() {
            "cascade_installed"
        } else {
            "cascade_env"
        };
        draft.put_not_checked(w.guard, "", name, "");
    }
    let invocation = draft.conds.verdict("invocation");
    debug_assert_eq!(draft.conds.verdict("configured"), configured);
    let mut problems = problems_of(w.file, configured, target_exists, invocation, &decided);
    if !env_problems.is_empty() {
        problems.push(env_remediation(&env_problems));
    }
    vec![draft.row(w.ident, origin()).remediation(notes(&problems))]
}

/// The condition of the call targets: at least one hook, and every one of them has a call target that exists. The reason names
/// the hooks (as the `command` of the wiring) whose target does not, or says that there is no hook.
fn put_targets(conds: &mut Conds, w: &Wiring, inspected: &[HookEntry], ok: bool) {
    if ok {
        conds.put(w.targets, "", Outcome::Pass, "");
        return;
    }
    let bad: Vec<String> = inspected
        .iter()
        .filter(|hook| hook.row.get("scriptExists") != Some(&J::Bool(true)))
        .filter_map(|hook| {
            hook.row
                .get("command")
                .and_then(|command| command.as_str().map(str::to_string))
        })
        .collect();
    let reason = if inspected.is_empty() {
        msg!("doctor.c04.cond.no_hooks", "フックが 1 つも無い")
    } else {
        list(&bad)
    };
    conds.put(w.targets, "", Outcome::Fail, reason);
}

/// An allow rule that names the path of the previous version's bootstrap. Right after `Bash(` comes the previous
/// path (with `./` removed), followed by whitespace, `:`, or `)`. It does not match the rule of a different file whose
/// name continues the previous path with an extension.
fn previous_path_allow(data: &serde_json::Value) -> Vec<String> {
    let paths: Vec<&str> = crate::githooks::PREVIOUS_ENTRIES
        .iter()
        .copied()
        .chain([crate::githooks::PREVIOUS_HARNESS_ENTRY])
        .collect();
    let names = |rule: &&str| {
        let Some(rest) = rule.strip_prefix("Bash(") else {
            return false;
        };
        let rest = rest.strip_prefix("./").unwrap_or(rest);
        paths.iter().any(|path| {
            rest.strip_prefix(path)
                .is_some_and(|tail| tail.starts_with([' ', ':', ')']))
        })
    };
    json_strings_only(data.get("permissions").and_then(|permissions| permissions.get("allow")))
        .into_iter()
        .filter(|rule| names(&rule.as_str()))
        .collect()
}

/// C04-claude: the PreToolUse wiring of Claude. Allow rules that name the path of the previous version's bootstrap are
/// also listed in evidence. The forwarding sh at that path was removed in v1.3.0 and sync retires by name only the 12
/// that the wiring delivered, so what remains are rules added by hand. They let a file later placed at that path pass
/// without confirmation, so removal is suggested, but the column is not dropped because it is the derived repository's
/// own (→ docs/decisions/delivery.md#改名前の-bootstrap-のパスは-1-バージョンだけ転送して取り下げる).
pub fn check_c04_claude() -> Vec<Row> {
    const SETTINGS: &str = claude::WIRING.file;
    let mut rows = check_pretooluse(&claude::WIRING);
    if let (Some(row), Ok(data)) = (rows.first_mut(), read_json(&root().join(SETTINGS))) {
        let stale = previous_path_allow(&data);
        row.evidence.set("previousPathAllow", J::strings(&stale));
        if !stale.is_empty() {
            let note = msg!(
                "doctor.c04.previous_allow",
                "{file} の permissions.allow に、以前のバージョンの bootstrap のパスを指定した規則が {count} 行残っている（一覧は --json の evidence の previousPathAllow）。そのパスにハーネスはもうファイルを配布しないので、後から置かれたファイルが確認なしで実行される。手動で削除する",
                file = SETTINGS,
                count = stale.len()
            );
            row.remediation = if row.remediation.is_empty() {
                note
            } else {
                notes(&[row.remediation.clone(), note])
            };
        }
    }
    rows
}

/// C04-codex: the PreToolUse wiring of Codex.
pub fn check_c04_codex() -> Vec<Row> {
    check_pretooluse(&codex::WIRING)
}

#[cfg(test)]
mod tests {
    use super::{
        HookEntry, claude, codex, configured_of, installed_of, match_tools, no_wiring_row, problems_of, target_block,
        target_hooks, unreadable_row,
    };
    use crate::agents::doctor::row::{FAIL, NOT_CHECKED, PASS, UNCHECKED};
    use crate::here;
    use crate::pyjson::value::Json as J;

    fn hook(script_exists: Option<bool>) -> HookEntry {
        let mut row = J::obj();
        if let Some(exists) = script_exists {
            row.set("scriptExists", exists);
        }
        HookEntry::unknown(row)
    }

    #[test]
    fn the_tools_the_matcher_lists_are_matched_and_the_others_are_missing_both_sorted() {
        let (matched, missing) = match_tools("Write|Bash|Other", &["Edit", "Write", "Bash"]);
        assert_eq!(matched, ["Bash", "Write"]);
        assert_eq!(missing, ["Edit"]);
    }

    #[test]
    fn a_tool_is_matched_by_the_whole_name_only() {
        let (matched, missing) = match_tools("MultiEdit", &["Edit"]);
        assert!(matched.is_empty());
        assert_eq!(missing, ["Edit"]);
        let (matched, missing) = match_tools("", &["Bash"]);
        assert!(matched.is_empty());
        assert_eq!(missing, ["Bash"]);
    }

    #[test]
    fn the_first_cell_passes_only_with_no_missing_tool_and_a_hook() {
        assert_eq!(configured_of(&[], &[hook(None)]), PASS);
        assert_eq!(configured_of(&["Edit"], &[hook(None)]), FAIL);
        assert_eq!(configured_of(&[], &[]), FAIL);
    }

    #[test]
    fn the_second_cell_passes_only_when_every_hook_exists() {
        assert_eq!(installed_of(&[hook(Some(true)), hook(Some(true))]), PASS);
        assert_eq!(installed_of(&[hook(Some(true)), hook(Some(false))]), FAIL);
        assert_eq!(installed_of(&[hook(None)]), FAIL);
        assert_eq!(installed_of(&[]), FAIL);
    }

    #[test]
    fn nothing_needs_fixing_when_wired_installed_and_denied() {
        assert!(problems_of("wiring.json", PASS, PASS, PASS, "deny").is_empty());
        assert!(problems_of("wiring.json", PASS, PASS, UNCHECKED, "").is_empty());
    }

    #[test]
    fn the_wiring_and_the_guard_are_each_a_problem() {
        assert_eq!(problems_of("wiring.json", FAIL, PASS, UNCHECKED, "").len(), 1);
        assert_eq!(problems_of("wiring.json", PASS, FAIL, UNCHECKED, "").len(), 1);
        assert_eq!(problems_of("wiring.json", PASS, PASS, FAIL, "allow").len(), 1);
        assert_eq!(problems_of("wiring.json", FAIL, FAIL, FAIL, "allow").len(), 2);
    }

    // A row without a readable wiring fails the first cell and leaves the others unchecked, with the reason for each in
    // `notCheckedHere`; the neighbour is a passing guard row, whose cells all pass and which needs no reason.
    #[test]
    fn the_rows_without_a_readable_wiring_fail_the_first_cell_and_leave_the_others_unchecked() {
        let reason_of = |row: &super::Row, cell: &str| {
            row.evidence
                .get(NOT_CHECKED)
                .and_then(|reasons| reasons.get(cell))
                .is_some_and(|reason| *reason != J::Null)
        };
        let unreadable = unreadable_row(&claude::WIRING, J::obj(), "broken".to_string(), here!("test"));
        assert_eq!(
            (unreadable.configured, unreadable.installed, unreadable.invocation),
            (FAIL, UNCHECKED, UNCHECKED)
        );
        assert!(reason_of(&unreadable, "installed") && reason_of(&unreadable, "invocation"));
        assert!(!reason_of(&unreadable, "configured"));
        let none = no_wiring_row(&claude::WIRING, J::obj(), here!("test"));
        assert_eq!(
            (none.configured, none.installed, none.invocation),
            (FAIL, UNCHECKED, UNCHECKED)
        );
        assert!(reason_of(&none, "installed") && reason_of(&none, "invocation"));
    }

    // Each host declares a condition for each tool its matcher must list, in the order of the list (what `check_pretooluse` puts),
    // and the two hosts differ in exactly the tools and the file. Failing example: a tool in one list and not in the other.
    #[test]
    fn each_host_declares_a_condition_for_each_tool_of_its_matcher() {
        for (wiring, tools) in [
            (
                &claude::WIRING,
                &["Bash", "Write", "Edit", "MultiEdit", "NotebookEdit"][..],
            ),
            (&codex::WIRING, &["Bash", "apply_patch", "Edit", "Write"][..]),
        ] {
            assert_eq!(wiring.tools, tools);
            assert!(
                matches!(wiring.matcher.per, crate::agents::doctor::conditions::decl::Per::Fixed(fixed) if fixed == tools)
            );
            assert_eq!(wiring.decls.len(), 7);
        }
        assert_ne!(claude::WIRING.file, codex::WIRING.file);
    }

    // The tools a host's matcher must list are the ones the delivered wiring lists in its guard block. Doctor cannot read the
    // delivered file at run time (it judges a clone's wiring, which would then be compared with itself), so this test ties the
    // two lists to the two files under `src/agents_harness/wiring/`. Failing example: a tool added to or removed from the
    // matcher of one delivered file and not from the list here.
    #[test]
    fn the_tools_each_host_must_list_are_the_ones_the_delivered_wiring_lists() {
        let delivered = [
            (
                &claude::WIRING,
                include_str!("../../../../../../src/agents_harness/wiring/claude-settings.json"),
            ),
            (
                &codex::WIRING,
                include_str!("../../../../../../src/agents_harness/wiring/codex-hooks.json"),
            ),
        ];
        for (wiring, text) in delivered {
            let json: serde_json::Value = serde_json::from_str(text).expect("the delivered wiring is JSON");
            let matcher = json["hooks"]["PreToolUse"][0]["matcher"].as_str().expect("a matcher");
            let mut listed: Vec<&str> = matcher.split('|').collect();
            let mut want = wiring.tools.to_vec();
            listed.sort_unstable();
            want.sort_unstable();
            assert_eq!(listed, want, "{}", wiring.file);
        }
    }

    // The condition of the call targets names the hooks that have none (as the wiring writes them), or says that there is no
    // hook. Failing examples: a hook whose target does not exist, and a block with no hook.
    #[test]
    fn the_targets_condition_names_the_hooks_without_a_target() {
        use super::{Conds, Outcome, put_targets};
        let hook = |command: &str, exists: bool| {
            let mut row = J::obj();
            row.set("command", command).set("scriptExists", exists);
            HookEntry::unknown(row)
        };
        let outcome = |inspected: &[HookEntry]| {
            let mut conds = Conds::new(claude::WIRING.decls);
            put_targets(&mut conds, &claude::WIRING, inspected, installed_of(inspected) == PASS);
            let list = conds.into_vec();
            (list[0].outcome, list[0].reason.clone())
        };
        assert_eq!(outcome(&[hook("good", true)]), (Outcome::Pass, String::new()));
        let (result, reason) = outcome(&[hook("good", true), hook("gone", false)]);
        assert_eq!(result, Outcome::Fail);
        assert!(reason.contains("gone") && !reason.contains("good"), "{reason}");
        let (result, reason) = outcome(&[]);
        assert_eq!(result, Outcome::Fail);
        assert!(!reason.is_empty());
    }

    // The block to inspect is found by its hook, not by its position. Passing example: the block of the harness after a block of
    // the derived repository is chosen. Failing example: with no block of the harness, the first block is chosen (so that the
    // wiring without the guard is still reported), and with no block at all, there is none.
    #[test]
    fn the_block_to_inspect_is_the_first_one_with_a_hook_of_the_harness() {
        use serde_json::json;
        let own = json!({"matcher": "Bash", "hooks": [{"command": "\"$CLAUDE_PROJECT_DIR\"/.claude/hooks/own.sh"}]});
        let guard = json!({"matcher": "Bash|Write", "hooks": [{"command": "\"$CLAUDE_PROJECT_DIR\"/.agents/harness/bin/bootstrap hook guard"}]});
        let blocks = [own.clone(), guard.clone()];
        assert_eq!(target_block(&blocks), Some(&guard));
        let blocks = [guard.clone(), own.clone()];
        assert_eq!(target_block(&blocks), Some(&guard));
        let blocks = [own.clone()];
        assert_eq!(target_block(&blocks), Some(&own));
        assert_eq!(target_block(&[]), None);
    }

    // Beside a hook of the harness, a hook of the derived repository in the same block is not read; without any hook of the
    // harness, all the hooks are read (so that a wiring in an unknown form is still reported).
    #[test]
    fn a_hook_of_the_derived_repository_beside_the_guard_is_not_read() {
        use serde_json::json;
        let own = json!({"command": "own.sh"});
        let guard = json!({"command": "\"$CLAUDE_PROJECT_DIR\"/.agents/harness/bin/bootstrap hook guard"});
        let mixed = json!({"matcher": "Bash", "hooks": [guard.clone(), own.clone()]});
        assert_eq!(target_hooks(&mixed), [guard]);
        let only_own = json!({"matcher": "Bash", "hooks": [own.clone()]});
        assert_eq!(target_hooks(&only_own), [own]);
        assert!(target_hooks(&json!({"matcher": "Bash"})).is_empty());
    }
}
