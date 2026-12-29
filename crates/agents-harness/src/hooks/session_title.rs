//! At the first prompt, sets the session name to `<clone name>-<first 8 characters of session_id>` (UserPromptSubmit →
//! src/agents_harness/docs/hooks.md#操作を止めるフックは-pretooluse-の-guard-だけ).
//!
//! When `hookSpecificOutput.sessionTitle` is returned, Claude Code appends `custom-title` to the transcript and at the
//! same time replaces the registered name in `$XDG_RUNTIME_DIR/cc-socks` (the name that ListAgents lists and that
//! SendMessage uses as the destination). The default name is the working tree name plus a serial number (a form like
//! `myrepo-43`), and even with three sessions running side by side it is not clear which is which (the serial number
//! changes at every launch and does not connect to the name in the conversation log either).
//!
//! A session launched by the launcher (`harness start`) gets a role. It is read from the environment variable that the
//! placement set on the pane command (`AGENT_ROLE`), and the name becomes
//! `<clone name>-<role>-<first 8 characters>` (`role_format`) (→ src/agents_harness/docs/sessions.md#セッション名と-remote-control). The
//! Remote Control prefix of `[launch]` only affects the name on the Remote Control side and does not appear as a
//! ListAgents destination, so it is added here.
//!
//! Only when `session_id` is absent from the payload, it falls back to the former `<clone name> <summary of the first
//! request>` (`task_phrase`).
//!
//! The renaming is done only once per session (`[session] rename_once`). The name is also a destination, and Claude
//! Code cannot look up by the old name (formerNames in the pid file is only written and not used for resolution).
//! Renaming for every task would silently invalidate the destination of a peer that read ListAgents just before.
//!
//! A session that already has a name is not touched. The decision is whether the transcript has `custom-title`, and
//! this hook stays silent even after a person has run `/rename` (`ai-title` is a summary that Claude Code adds on its
//! own, so it is not used for the decision).

use std::env;
use std::fs;
use std::path::Path;

use super::util::{self, Advisory};
use crate::config::{self, defaults, value::Value};
use crate::role;

/// A prompt shorter than this is not regarded as a task description (so that the name is not set by "continue" or
/// "OK").
const MIN_PROMPT_CHARS: usize = 10;
/// Prompts that are not the start of a task (slash commands, bash mode, and notes).
const SKIP_PREFIXES: &[char] = &['/', '!', '#'];
/// The marker of input that the system wraps and delivers (→
/// docs/decisions/hooks.md#システムが包んだ入力ではセッション名を付けず包みで付いた名前は付け直す). Besides prompts typed by a person, `UserPromptSubmit`
/// also receives SendMessage from other sessions (`<cross-session-message …>`), completion notices of background
/// tasks (`<task-notification>`), expansions of slash commands (`<command-name>` / `<local-command-caveat>`), and
/// `<system-reminder>`. None of them is a task started by this session, so neither the wrapper itself nor its content
/// is used as the name.
const WRAPPER_PREFIX: &str = "<";

/// The values of `[session]`.
struct Session {
    rename: bool,
    rename_once: bool,
    id_chars: i64,
    max_task_chars: i64,
    name_format: String,
    role_format: String,
}

impl Session {
    fn load() -> Session {
        let values = config::section::values("session", &defaults::defaults("session"));
        let get = |key: &str| config::typed::get(&values, key).cloned().unwrap_or(Value::Int(0));
        let int = |key: &str| match get(key) {
            Value::Int(number) => number,
            Value::Bool(flag) => i64::from(flag),
            _ => 0,
        };
        let name_format = get("FORMAT").python_str();
        Session {
            rename: get("RENAME").truthy(),
            rename_once: get("RENAME_ONCE").truthy(),
            id_chars: int("ID_CHARS"),
            max_task_chars: int("TASK_MAX_CHARS"),
            name_format: if name_format.is_empty() {
                "{root}-{id}".to_string()
            } else {
                name_format
            },
            role_format: get("ROLE_FORMAT").python_str(),
        }
    }
}

/// Python's `text[:count]` (a negative number counts from the end and drops that many).
fn head(text: &str, count: i64) -> String {
    let chars: Vec<char> = text.chars().collect();
    let len = chars.len() as i64;
    let end = if count < 0 {
        (len + count).max(0)
    } else {
        count.min(len)
    };
    chars[..end as usize].iter().collect()
}

/// If a line of the transcript is a custom-title record, returns its name (None if it is not such a record).
///
/// It is not judged by string matching. The transcript holds the conversation as it is, so a turn that merely talks
/// about this hook itself contains the string `custom-title`. A name cannot be said to be set until the type is read.
/// The name is `customTitle` (measured 2026-08-19). When it cannot be read, it is an empty string, meaning "a name is
/// set but the content is unknown" (it does not err toward not set).
fn title_record(line: &str) -> Option<String> {
    if !line.contains("\"custom-title\"") {
        return None;
    }
    let record: serde_json::Value = serde_json::from_str(line).ok()?;
    if record.get("type").and_then(serde_json::Value::as_str) != Some("custom-title") {
        return None;
    }
    for key in ["customTitle", "title"] {
        if let Some(serde_json::Value::String(value)) = record.get(key) {
            return Some(value.clone());
        }
    }
    Some(String::new())
}

/// Whether this session has a name (one that need not be set again).
///
/// At the time of the first prompt the transcript may not exist yet (measured 2026-08-19: the first call of
/// `claude -p`). No transcript means no name is set yet. Only when it exists but could not be read does it err toward
/// "set".
///
/// A name that was set from a wrapper is regarded as "not set" (→
/// docs/decisions/hooks.md#システムが包んだ入力ではセッション名を付けず包みで付いた名前は付け直す). Before wrapped input was excluded, the hook used the
/// `<cross-session-message …>` from other sessions as the name as it was, and those records remain in the transcript
/// (measured: 3 identical records). If it stayed silent because of `rename_once`, the broken name could not be fixed,
/// so a name containing `<` is made a target for renaming. The name is set again the next time a person types a task
/// prompt (for a wrapped prompt `task_phrase` stays silent, so a message from the Organizer does not set the name).
///
/// The last custom-title is the one looked at (renaming adds records, so the current name is the last one).
fn already_named(transcript: &str) -> bool {
    if transcript.is_empty() || !Path::new(transcript).exists() {
        return false;
    }
    let Ok(text) = fs::read_to_string(transcript) else {
        return true;
    };
    let current = text.split_inclusive('\n').rev().find_map(title_record);
    current.is_some_and(|name| !name.contains(WRAPPER_PREFIX))
}

/// Returns the first substantive line of the prompt, shortened to the length that goes into the name
/// (`[session] task_max_chars`).
///
/// When the first substantive line starts with `<`, it is not used as the name (→
/// docs/decisions/hooks.md#システムが包んだ入力ではセッション名を付けず包みで付いた名前は付け直す). That is a wrapper added by the
/// system, and the content of the wrapper is also a "message from another session" or a "task completion notice", not
/// a task started by this session. If the name were taken by descending to the second and later lines of the content,
/// the Worker would set its name from the Organizer's request text (renaming happens only once, so it could no longer
/// set the name from the real task).
fn task_phrase(session: &Session, prompt: &str) -> Option<String> {
    let body = prompt.trim();
    if body.chars().count() < MIN_PROMPT_CHARS || body.starts_with(SKIP_PREFIXES) {
        return None;
    }
    for raw in crate::pytext::splitlines(body) {
        let line = raw.split_whitespace().collect::<Vec<_>>().join(" ");
        if line.chars().count() < MIN_PROMPT_CHARS || line.starts_with(SKIP_PREFIXES) {
            continue;
        }
        return if line.starts_with(WRAPPER_PREFIX) {
            None
        } else {
            Some(head(&line, session.max_task_chars).trim().to_string())
        };
    }
    None
}

/// The role that the placement set on the pane command (empty if there is none).
///
/// Only `AGENT_ROLE` (`role::ENV`) is read. It is not inferred from the Remote Control prefix
/// (`CLAUDE_REMOTE_CONTROL_SESSION_NAME_PREFIX`). That one can be turned off with a flag of `[launch]`, and turning it
/// off would also erase the role. Because it goes into the name, characters are dropped with `util::safe_id`.
fn role_from_env() -> String {
    let raw = env::var(role::ENV).unwrap_or_default();
    util::safe_id().replace_all(raw.trim(), "").to_string()
}

/// Substitution into the name format (string formats such as `{name}`, `{{`, `}}`, `{name!s}`, and `{name:<width>}`;
/// the part of Python's `str.format` used for the name format). An unknown name, a positional substitution, and an
/// unclosed brace are Err (the caller falls back to the default format).
fn format_name(fmt: &str, fields: &[(&str, &str)]) -> Result<String, ()> {
    let chars: Vec<char> = fmt.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '{' if chars.get(i + 1) == Some(&'{') => {
                out.push('{');
                i += 2;
            }
            '}' if chars.get(i + 1) == Some(&'}') => {
                out.push('}');
                i += 2;
            }
            '}' => return Err(()),
            '{' => {
                let close = chars[i + 1..].iter().position(|ch| *ch == '}').ok_or(())? + i + 1;
                let inner: String = chars[i + 1..close].iter().collect();
                let (name_part, spec) = inner
                    .split_once(':')
                    .map_or((inner.as_str(), ""), |(name, spec)| (name, spec));
                let (name, conversion) = name_part
                    .split_once('!')
                    .map_or((name_part, ""), |(name, conv)| (name, conv));
                if name.is_empty() || name.chars().all(|ch| ch.is_ascii_digit()) {
                    return Err(());
                }
                let value = fields
                    .iter()
                    .find(|(key, _)| *key == name)
                    .map(|(_, value)| value.to_string())
                    .ok_or(())?;
                let value = match conversion {
                    "" | "s" => value,
                    _ => return Err(()),
                };
                out.push_str(&format_spec(&value, spec)?);
                i = close + 1;
            }
            ch => {
                out.push(ch);
                i += 1;
            }
        }
    }
    Ok(out)
}

/// String format (`[[fill]align][width][.precision]`). Any other form is Err.
fn format_spec(value: &str, spec: &str) -> Result<String, ()> {
    if spec.is_empty() {
        return Ok(value.to_string());
    }
    let chars: Vec<char> = spec.chars().collect();
    let (fill, align, rest) = match chars.as_slice() {
        [fill, align, rest @ ..] if "<>^".contains(*align) => (*fill, *align, rest),
        [align, rest @ ..] if "<>^".contains(*align) => (' ', *align, rest),
        rest => (' ', '<', rest),
    };
    let rest: String = rest.iter().collect();
    let (width, precision) = rest
        .split_once('.')
        .map_or((rest.as_str(), None), |(width, precision)| (width, Some(precision)));
    let width: usize = if width.is_empty() {
        0
    } else {
        width.parse().map_err(|_| ())?
    };
    let text: String = match precision {
        Some(precision) => value.chars().take(precision.parse().map_err(|_| ())?).collect(),
        None => value.to_string(),
    };
    let pad = width.saturating_sub(text.chars().count());
    let fill_text = |count: usize| std::iter::repeat_n(fill, count).collect::<String>();
    Ok(match align {
        '>' => format!("{}{text}", fill_text(pad)),
        '^' => format!("{}{text}{}", fill_text(pad / 2), fill_text(pad - pad / 2)),
        _ => format!("{text}{}", fill_text(pad)),
    })
}

/// The name to set (None if no name is to be set).
///
/// With a format that uses `{id}`, if `session_id` exists the name is decided without looking at the content, so the
/// name is set at any prompt. With a format that uses `{task}`, the name is set only when a summary could be taken. A
/// Worker session may never receive a prompt typed by a person (the work proceeds only with
/// `<cross-session-message …>` from the Organizer), and if it kept waiting for a summary it would stay with the
/// default name forever. Since the name does not depend on the content, there is no harm in setting it early.
///
/// `role` is the role that the launcher set (`role_from_env`). If present, the name is set in the form of
/// `[session] role_format`. `{role}` is filled with an empty string when there is no role (when written in `format`).
/// The name is not used for a path, but it is added after dropping characters with `util::safe_id`. The name is also a
/// ListAgents destination, so a stray space or symbol would make a destination that cannot be typed. A format that
/// depends on neither the content nor the id (one that always gives the same name) sets the name only when it is known
/// to be a real session (session_id exists). Otherwise it would set the name even for input that the system wraps and
/// delivers (→
/// docs/decisions/hooks.md#システムが包んだ入力ではセッション名を付けず包みで付いた名前は付け直す). If an unknown substitution is written, it falls back to the default format and the naming itself
/// continues.
fn session_name(session: &Session, root_name: &str, payload: &serde_json::Value, role: &str) -> Option<String> {
    let fmt = if !role.is_empty() && !session.role_format.is_empty() {
        &session.role_format
    } else {
        &session.name_format
    };
    let ident = match payload.get("session_id") {
        Some(serde_json::Value::String(raw)) => head(&util::safe_id().replace_all(raw.trim(), ""), session.id_chars),
        _ => String::new(),
    };
    let prompt = util::text(payload, "prompt");
    let mut phrase = if fmt.contains("{task}") {
        task_phrase(session, &prompt)
    } else {
        None
    };
    if fmt.contains("{id}") && ident.is_empty() {
        // A path where the format uses id but there is no session_id. Falls back to the former
        // `<clone name> <summary of the first request>`.
        if phrase.is_none() {
            phrase = task_phrase(session, &prompt);
        }
        return phrase.map(|phrase| format!("{root_name} {phrase}"));
    }
    if fmt.contains("{task}") && phrase.is_none() {
        return None;
    }
    if !fmt.contains("{id}") && !fmt.contains("{task}") && ident.is_empty() {
        return None;
    }
    let fields = [
        ("root", root_name),
        ("id", ident.as_str()),
        ("task", phrase.as_deref().unwrap_or("")),
        ("role", role),
    ];
    match format_name(fmt, &fields) {
        Ok(name) => Some(name),
        Err(()) if ident.is_empty() => None,
        Err(()) => Some(if role.is_empty() {
            format!("{root_name}-{ident}")
        } else {
            format!("{root_name}-{role}-{ident}")
        }),
    }
}

pub fn main() -> i32 {
    let _advisory = Advisory::load();
    let session = Session::load();
    let payload = util::read_payload();
    let Some(root) = util::repo_root(&payload) else {
        return 0;
    };
    if !session.rename {
        return 0;
    }
    if session.rename_once && already_named(&util::text(&payload, "transcript_path")) {
        return 0;
    }
    let root_name = root
        .file_name()
        .map_or(String::new(), |name| name.to_string_lossy().to_string());
    let Some(name) = session_name(&session, &root_name, &payload, &role_from_env()) else {
        return 0;
    };
    util::finish(util::emit("UserPromptSubmit", "", "", &name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_follows_python_str_format() {
        let fields = [("root", "r"), ("id", "abcd1234"), ("task", ""), ("role", "worker")];
        assert_eq!(
            format_name("{root}-{role}-{id}", &fields),
            Ok("r-worker-abcd1234".to_string())
        );
        assert_eq!(format_name("{{x}}-{id:.4}", &fields), Ok("{x}-abcd".to_string()));
        assert_eq!(format_name("{root:*>3}", &fields), Ok("**r".to_string()));
        assert_eq!(format_name("{nope}", &fields), Err(()));
        assert_eq!(format_name("{}", &fields), Err(()));
        assert_eq!(format_name("{root", &fields), Err(()));
        assert_eq!(format_name("root}", &fields), Err(()));
    }

    #[test]
    fn head_slices_like_python() {
        assert_eq!(head("abcdef", 3), "abc");
        assert_eq!(head("abcdef", -2), "abcd");
        assert_eq!(head("ab", 8), "ab");
    }
}
