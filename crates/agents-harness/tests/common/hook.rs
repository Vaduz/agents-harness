//! What a hook's output says.

use serde_json::Value;

/// The guard's decision (no output, and JSON that contains no decision, are allow).
pub fn decision_of(stdout: &str) -> String {
    if stdout.trim().is_empty() {
        return "allow".to_string();
    }
    let parsed: Value = serde_json::from_str(stdout).unwrap_or_else(|err| panic!("not JSON: {err}: {stdout}"));
    parsed["hookSpecificOutput"]["permissionDecision"]
        .as_str()
        .unwrap_or("allow")
        .to_string()
}
