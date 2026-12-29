//! Small helpers shared by the hooks other than the PreToolUse guard (→
//! src/agents_harness/docs/hooks.md#操作を止めるフックは-pretooluse-の-guard-だけ).
//!
//! They are not placed together with guard because the purposes differ. Guard is closed around "blocking" only, while
//! this module holds only the ledger for passing "what that session touched" to later hooks, and what surrounds it
//! (the values of `[advisory]`, how to read the payload, and how to output the advice JSON; `emit`, the output
//! function, is written so that it cannot return `continue: false`).
//!
//! The ledger is `<LEDGER_DIR>/<session_id>.paths` (default log/agent; log/ is gitignored, so it does not dirty the
//! repository). PostToolUse appends one path per line, and Stop reads it to narrow the target of the check to the
//! session's own edits. It is not shared across sessions (so that the edits of other sessions are not reported as
//! one's own failures).
//!
//! There is no guarantee that the toolchain of each language is resolved on the PATH of the hook, so the format and
//! lint commands are not guessed, and the argv written in `[advisory]` of `.config/agent-harness.toml` is started as it
//! is (nothing happens when it is empty). The place where the settings are read is only one:
//! `crates/agents-harness/src/config/mod.rs`.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::Regex;

use crate::config::{self, defaults, value::Value};
use crate::process;
use crate::pyjson::{self, value::Json};
use crate::pytext;

/// The values of `[advisory]` (read only once, when the hook starts).
pub struct Advisory {
    values: Vec<(String, Value)>,
}

impl Advisory {
    pub fn load() -> Advisory {
        Advisory {
            values: config::section::values("advisory", &defaults::defaults("advisory")),
        }
    }

    pub fn cfg(&self, key: &str) -> Value {
        config::typed::value_or_empty(&self.values, key)
    }

    /// String items (a set of extensions or a list of prefixes; used for matching).
    pub fn strs(&self, key: &str) -> Vec<String> {
        self.cfg(key).items().iter().map(Value::python_str).collect()
    }

    /// The location of the ledger (relative to the repository).
    pub fn ledger_dir(&self) -> PathBuf {
        let value = self.cfg("LEDGER_DIR");
        PathBuf::from(if value.truthy() {
            value.python_str()
        } else {
            "log/agent".to_string()
        })
    }

    pub fn ledger_file(&self, root: &Path, session: &str, suffix: &str) -> PathBuf {
        let name = safe_id().replace_all(if session.is_empty() { "unknown" } else { session }, "_");
        root.join(self.ledger_dir()).join(format!("{name}{suffix}"))
    }

    /// Appends the path edited by this session to the ledger (duplicates are kept as they are; the reading side folds
    /// them).
    pub fn record_edit(&self, root: &Path, session: &str, rel: &str) {
        let path = self.ledger_file(root, session, ".paths");
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(mut handle) = fs::OpenOptions::new().create(true).append(true).open(&path) {
            let _ = handle.write_all(format!("{rel}\n").as_bytes());
        }
    }

    /// Reads the ledger and drops duplicates while keeping the order.
    pub fn read_edits(&self, root: &Path, session: &str) -> Vec<String> {
        let Ok(text) = fs::read_to_string(self.ledger_file(root, session, ".paths")) else {
            return Vec::new();
        };
        let mut out: Vec<String> = Vec::new();
        for line in pytext::splitlines(&text) {
            let rel = line.trim();
            if !rel.is_empty() && !out.iter().any(|seen| seen == rel) {
                out.push(rel.to_string());
            }
        }
        out
    }
}

/// The characters dropped before session_id is used in a path.
pub fn safe_id() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"[^A-Za-z0-9_.-]").unwrap())
}

/// Reads the JSON on stdin (the same range as Python's json.load, as in guard; →
/// docs/decisions/guard.md#hook-の入力は-serde_json-で読めなければ-pyjson-の読み手で読み直す). An empty object if it is broken
/// (the hook passes silently).
pub fn read_payload() -> serde_json::Value {
    let mut raw = Vec::new();
    let _ = std::io::stdin().read_to_end(&mut raw);
    String::from_utf8(raw)
        .ok()
        .and_then(|text| pyjson::serde_value::loads_value(&text).ok())
        .filter(serde_json::Value::is_object)
        .unwrap_or_else(|| serde_json::Value::Object(serde_json::Map::new()))
}

/// The string value of the payload (empty if missing or not a string).
pub fn text(payload: &serde_json::Value, key: &str) -> String {
    payload
        .get(key)
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .to_string()
}

/// The root of the repository. The starting point is the cwd of the payload (or the cwd of the hook if absent). None
/// outside git (the hook passes silently).
pub fn repo_root(payload: &serde_json::Value) -> Option<PathBuf> {
    let cwd = text(payload, "cwd");
    config::repo_root::find_root_from(if cwd.is_empty() { None } else { Some(Path::new(&cwd)) })
}

/// What a hook that works on the session's own edits (post_format and session_stop) needs before it does anything: the
/// `[advisory]` values, the payload, the root of the repository, and the session id.
pub struct Start {
    pub advisory: Advisory,
    pub payload: serde_json::Value,
    pub root: PathBuf,
    pub session: String,
}

/// Reads the settings and the payload and finds the root. None outside git (the hook passes silently with exit code 0).
pub fn start() -> Option<Start> {
    let advisory = Advisory::load();
    let payload = read_payload();
    let root = repo_root(&payload)?;
    let session = text(&payload, "session_id");
    Some(Start {
        advisory,
        payload,
        root,
        session,
    })
}

/// Accepts an absolute or relative path and returns the path relative to root if it is inside the repository.
pub fn relative_to_root(root: &Path, raw: &str) -> Option<String> {
    if raw.is_empty() {
        return None;
    }
    let path = Path::new(raw);
    let path = if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    };
    let resolved = config::repo_root::resolve(&path)?;
    let base = config::repo_root::resolve(root)?;
    let rel = resolved.strip_prefix(&base).ok()?.to_string_lossy().to_string();
    Some(if rel.is_empty() { ".".to_string() } else { rel })
}

/// Whether it is already gitignored. If git cannot be launched, it errs on the side of ignored.
pub fn git_ignored(root: &Path, rel: &str) -> bool {
    process::git::git(&["check-ignore", "-q", "--", rel], root, 5).is_none_or(|done| done.success())
}

/// Whether it matches `FORMAT_IGNORE_PATH` (the same format as gitignore). Always false when unset.
pub fn extra_ignored(root: &Path, rel: &str, ignore_file: &str) -> bool {
    if ignore_file.is_empty() {
        return false;
    }
    let setting = format!("core.excludesFile={ignore_file}");
    let args = ["-c", setting.as_str(), "check-ignore", "-q", "--no-index", "--", rel];
    process::git::git(&args, root, 5).is_some_and(|done| done.success())
}

/// Turns the argv of the settings into a startable form. None if it is empty or argv[0] is not found in the repository.
pub fn resolve_argv(root: &Path, command: &Value) -> Option<Vec<String>> {
    let mut argv: Vec<String> = command.items().iter().map(Value::python_str).collect();
    let head = argv.first()?.clone();
    if head.contains('/') {
        let binary = config::repo_root::resolve(&root.join(&head))?;
        if !binary.exists() {
            return None;
        }
        argv[0] = binary.to_string_lossy().to_string();
    }
    Some(argv)
}

/// The advice JSON (empty if everything is empty). additionalContext goes to Claude and systemMessage to the person. If
/// the settings could not be read, that one line is added to the notice for the person.
pub fn emit(event: &str, context: &str, message: &str, session_title: &str) -> String {
    let warning = config::load::warning();
    let message = match (message.is_empty(), warning.is_empty()) {
        (_, true) => message.to_string(),
        (true, false) => warning,
        (false, false) => format!("{message} / {warning}"),
    };
    if context.is_empty() && message.is_empty() && session_title.is_empty() {
        return String::new();
    }
    let mut out: Vec<(&str, Json)> = Vec::new();
    let mut specific: Vec<(&str, Json)> = vec![("hookEventName", Json::str(event))];
    if !context.is_empty() {
        out.push(("additionalContext", Json::str(context)));
        specific.push(("additionalContext", Json::str(context)));
    }
    if !session_title.is_empty() {
        specific.push(("sessionTitle", Json::str(session_title)));
    }
    if specific.len() > 1 {
        out.push(("hookSpecificOutput", Json::object(specific)));
    }
    if !message.is_empty() {
        out.push(("systemMessage", Json::Str(message)));
    }
    pyjson::dump::dumps(&Json::object(out))
}

/// Writes the output of the hook and returns 0.
pub fn finish(out: String) -> i32 {
    if !out.is_empty() {
        print!("{out}");
    }
    0
}
