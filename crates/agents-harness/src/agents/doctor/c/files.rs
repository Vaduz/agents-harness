//! Reading and resolving paths that several C items share.

use std::path::{Path, PathBuf};

/// The real form of a path (Python's `resolve()`. A symlink with no target is also resolved by following the link
/// content).
pub(super) fn resolve(path: &Path) -> PathBuf {
    if let Ok(found) = path.canonicalize() {
        return found;
    }
    let parent = path.parent().map_or_default(resolve);
    let Some(name) = path.file_name() else { return parent };
    match std::fs::read_link(path) {
        Ok(target) => {
            let joined = parent.join(target);
            PathBuf::from(crate::pypath::normpath(&joined.to_string_lossy()))
        }
        Err(_) => parent.join(name),
    }
}

/// Reads a JSON file (the same range as Python's json.loads). If unreadable, the text of the Python exception.
pub(super) fn read_json(path: &Path) -> Result<serde_json::Value, String> {
    let text = std::fs::read_to_string(path).map_err(|err| crate::reasons::os_error(&err, path))?;
    crate::pyjson::serde_value::loads_value(&text).map_err(|err| err.to_string())
}

/// Whether `event` in the settings has a hook whose command contains `hook <name>`.
pub(super) fn is_wired(settings: &serde_json::Value, event: &str, name: &str) -> bool {
    settings
        .get("hooks")
        .and_then(|hooks| hooks.get(event))
        .and_then(serde_json::Value::as_array)
        .is_some_and(|blocks| {
            blocks.iter().any(|block| {
                block
                    .get("hooks")
                    .and_then(serde_json::Value::as_array)
                    .is_some_and(|hooks| {
                        hooks.iter().any(|hook| {
                            hook.get("command")
                                .and_then(serde_json::Value::as_str)
                                .is_some_and(|command| command.contains(&format!("hook {name}")))
                        })
                    })
            })
        })
}
