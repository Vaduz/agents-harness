//! The form shared by the decisions that protect one path: the agent's memory location
//! (`crates/agents-harness/src/hooks/guard/memory.rs`) and the version pin
//! (`crates/agents-harness/src/hooks/guard/mise_pin.rs`)
//! (→ src/agents_harness/docs/hooks.md#操作を止めるフックは-pretooluse-の-guard-だけ).
//!
//! Both decisions look at the same three routes: the segments of a Bash command, the write target of a Write / Edit
//! tool, and the headers of Codex's apply_patch. If each kept its own copy of the three, fixing a gap in one would
//! leave the same gap in the other, so the three live here as the provided methods of `Protected`. What an
//! implementation holds is only what differs: the path to match, the reason, the judgment on one segment, and whether
//! deleting a file in apply_patch counts as a write. The parts used by both (`redirect_targets`, `writes_directly`,
//! and the read-only commands) are also here, so that neither decision's file is read by the other.

use regex::Regex;

use super::common::{Guard, Verdict, head, program};
use crate::{msg, pytext};

/// A path that the agent must not write, and the judgment on the routes that can write it. The methods other than the
/// four required ones are the same for every implementation.
pub trait Protected: Sync {
    /// The regex of the path. It is also applied to the raw command string, so it must be delimited at both ends.
    fn path(&self) -> &'static Regex;

    /// The reason for denying (the part before the detected command or path).
    fn reason(&self, guard: &Guard) -> String;

    /// Whether this segment, which has the path in a token, is to be blocked.
    fn blocks(&self, guard: &Guard, seg: &[String]) -> bool;

    /// Whether `*** Delete File: ` in apply_patch is also regarded as a write.
    fn delete_is_write(&self) -> bool;

    /// Blocks if the Bash command can write the path. When the segments cannot be read, it errs toward blocking.
    fn check_command(&self, guard: &Guard, command: &str, raw_segs: &[Vec<String>]) -> Verdict {
        if !self.path().is_match(command) {
            return Ok(());
        }
        let reason = || {
            msg!(
                "guard.detected_command",
                "{reason} 検出したコマンド: {command}",
                reason = self.reason(guard),
                command = head(command, 200)
            )
        };
        if raw_segs.is_empty() {
            return guard.deny(reason());
        }
        for raw in raw_segs {
            if !raw.iter().any(|token| self.path().is_match(token)) {
                continue;
            }
            let stripped = program(raw);
            let seg = if stripped.is_empty() { raw.clone() } else { stripped };
            if self.blocks(guard, &seg) {
                return guard.deny(reason());
            }
        }
        Ok(())
    }

    /// Blocks if the write target of a Write / Edit tool is the path.
    fn check_file_write(&self, guard: &Guard, tool: &str, tool_input: &serde_json::Value) -> Verdict {
        match tool_path(tool_input) {
            Some(path) if self.path().is_match(&path) => guard.deny(msg!(
                "guard.detected_write",
                "{reason} 検出した {tool} の書き込み先: {path}",
                reason = self.reason(guard),
                tool = tool,
                path = path
            )),
            _ => Ok(()),
        }
    }

    /// Blocks if Codex's apply_patch adds, updates, or moves the path (or deletes it, when `delete_is_write`).
    fn check_apply_patch(&self, guard: &Guard, tool_input: &serde_json::Value) -> Verdict {
        let Some(patch) = patch_text(tool_input) else {
            return Ok(());
        };
        let delete = self.delete_is_write().then_some(APPLY_PATCH_DELETE_HEADER);
        for line in pytext::splitlines(&patch) {
            let Some(header) = APPLY_PATCH_WRITE_HEADERS
                .iter()
                .copied()
                .chain(delete)
                .find(|header| line.starts_with(*header))
            else {
                continue;
            };
            let path = line[header.len()..].trim();
            if self.path().is_match(path) {
                return guard.deny(msg!(
                    "guard.detected_patch",
                    "{reason} 検出した apply_patch の書き込み先: {path}",
                    reason = self.reason(guard),
                    path = path
                ));
            }
        }
        Ok(())
    }
}

/// The headers of apply_patch that write a file.
const APPLY_PATCH_WRITE_HEADERS: &[&str] = &["*** Add File: ", "*** Update File: ", "*** Move to: "];
/// The header of apply_patch that deletes a file (cleanup for a path that may be deleted, a write for one that may not).
const APPLY_PATCH_DELETE_HEADER: &str = "*** Delete File: ";

/// Commands that only read or check, whatever the path is. Each decision adds its own to this list: deleting is
/// cleanup for the memory location but removes the pin, so `rm` is not here. `[` and `[[` are the other spellings of
/// `test`. `segments` also splits at `&&` and `||` inside `[[ ]]`, so the part after them begins with an operand and is
/// stopped when it holds the path.
pub const READ_ONLY_COMMANDS: &[&str] = &[
    "ls", "cat", "head", "tail", "sed", "grep", "rg", "find", "wc", "stat", "file", "test", "[", "[[", "du", "diff",
    "realpath", "dirname", "basename", "echo", "git",
];

/// Things that look like redirect destinations but are not files.
const NEUTRAL_REDIRECT_TARGETS: &[&str] = &["/dev/null"];

/// The redirect destinations of this segment: the word after `>`, `>>`, `>|`, `>&`, `&>` or `&>>`. `/dev/null` and
/// the descriptor of `>&` (`2>&1`, `>&-`) are not files, so they are dropped.
pub fn redirect_targets(seg: &[String]) -> Vec<String> {
    seg.windows(2)
        .filter(|pair| pair[0].starts_with('>') || pair[0].starts_with("&>"))
        .filter(|pair| !(pair[0] == ">&" && is_descriptor(&pair[1])))
        .map(|pair| pair[1].clone())
        .filter(|target| !target.starts_with('&') && !NEUTRAL_REDIRECT_TARGETS.contains(&target.as_str()))
        .collect()
}

/// Whether the word after `>&` duplicates, moves or closes a descriptor (`1`, `1-`, `-`).
fn is_descriptor(word: &str) -> bool {
    let number = word.strip_suffix('-').unwrap_or(word);
    !word.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit())
}

/// Whether this segment writes the path by itself, whatever command it is: a redirect whose destination is the path or
/// a variable (the variable may hold the path), or `sed -i` / `--in-place`.
pub fn writes_directly(seg: &[String], path: &Regex) -> bool {
    if redirect_targets(seg)
        .iter()
        .any(|target| path.is_match(target) || target.starts_with('$'))
    {
        return true;
    }
    seg[0] == "sed"
        && seg[1..]
            .iter()
            .any(|token| token.starts_with("-i") || token == "--in-place")
}

/// The write target of a tool that writes files (`file_path` or `notebook_path`). Takes the first non-empty value and
/// does not look at it if it is not a string.
fn tool_path(tool_input: &serde_json::Value) -> Option<String> {
    let truthy = |value: &&serde_json::Value| match value {
        serde_json::Value::Null => false,
        serde_json::Value::Bool(flag) => *flag,
        serde_json::Value::String(text) => !text.is_empty(),
        serde_json::Value::Array(items) => !items.is_empty(),
        serde_json::Value::Object(map) => !map.is_empty(),
        serde_json::Value::Number(number) => number.as_f64() != Some(0.0),
    };
    let found = tool_input
        .get("file_path")
        .filter(truthy)
        .or_else(|| tool_input.get("notebook_path").filter(truthy))?;
    found.as_str().map(str::to_string)
}

/// The body of apply_patch (only when `command` is a non-empty string).
fn patch_text(tool_input: &serde_json::Value) -> Option<String> {
    tool_input
        .get("command")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string)
}
