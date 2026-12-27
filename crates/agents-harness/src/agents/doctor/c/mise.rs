//! Reading `mise ... --json`, and whether a tool of `mise ls --current` is installed. C08, C25 and C31 read mise through
//! this file, so the three of them judge "installed" in one way.

use std::path::Path;

use serde_json::Value;

use crate::agents::doctor::common::root;
use crate::process::{self, Done, Failure};

/// Seconds to wait for `mise ls --current --json` and `mise config ls --json`. One value for the items that read them, so a
/// slow machine gives the same answer in each. C08 waits 30 seconds for `mise exec` to look for a tool (a different
/// command), which stays in c08.rs.
pub const READ_SECONDS: u64 = 60;

/// Why `mise ... --json` could not be read. Each item words the reason for itself: the sentences differ between items
/// (the line of stderr that is shown), and they are kept as they were.
pub enum Unread {
    /// Did not end within the seconds.
    Timeout(u64),
    /// Could not be started (the message of the error).
    Spawn(String),
    /// Ended with a code other than 0.
    Exited(Done),
    /// The output is not JSON (the message of the parser).
    Parse(String),
}

/// Runs `mise <args> --json` at the root of the clone and reads the JSON. It only reads and installs nothing.
pub fn json(mise: &Path, args: &[&str], seconds: u64) -> Result<Value, Unread> {
    let mut full: Vec<&str> = args.to_vec();
    full.push("--json");
    let done = match process::timed::run(mise, &full, root(), seconds) {
        Ok(done) => done,
        Err(Failure::Timeout) => return Err(Unread::Timeout(seconds)),
        Err(Failure::Spawn(err)) => return Err(Unread::Spawn(err.to_string())),
    };
    if !done.success() {
        return Err(Unread::Exited(done));
    }
    serde_json::from_str(&done.stdout).map_err(|err| Unread::Parse(crate::reasons::json_error(&done.stdout, &err)))
}

/// Whether a tool of `mise ls --current --json` is installed: it has at least one entry, and every entry says
/// `installed: true`. A tool with no entry, and a value that is not a list of entries, are not installed.
pub fn is_installed(entries: Option<&Value>) -> bool {
    entries.and_then(Value::as_array).is_some_and(|entries| {
        !entries.is_empty()
            && entries
                .iter()
                .all(|entry| entry.get("installed").and_then(Value::as_bool) == Some(true))
    })
}

/// Splits the declared tools by `mise ls --current` into the source file of each installed one and the names of
/// those not installed. The source is an empty string when mise does not report it.
pub fn split_installed(
    tools: &[String],
    current: &serde_json::Map<String, Value>,
) -> (Vec<(String, String)>, Vec<String>) {
    let mut installed = Vec::new();
    let mut missing = Vec::new();
    for name in tools {
        let entries = current.get(name);
        if is_installed(entries) {
            let source = entries
                .and_then(Value::as_array)
                .and_then(|rows| rows.first())
                .and_then(|row| row.get("source"))
                .and_then(|source| source.get("path"))
                .and_then(Value::as_str)
                .unwrap_or("");
            installed.push((name.clone(), source.to_string()));
        } else {
            missing.push(name.clone());
        }
    }
    (installed, missing)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(ToString::to_string).collect()
    }

    fn current(value: Value) -> serde_json::Map<String, Value> {
        value.as_object().cloned().unwrap_or_default()
    }

    // A tool is installed only when it has an entry and every entry is installed. Failing examples: no entry, an entry that is
    // not installed, one of two entries not installed, a value that is not a list. Passing example: every entry installed.
    #[test]
    fn a_tool_is_installed_only_when_it_has_an_entry_and_every_entry_is_installed() {
        assert!(is_installed(Some(&json!([{"installed": true}]))));
        assert!(is_installed(Some(&json!([{"installed": true}, {"installed": true}]))));
        assert!(!is_installed(Some(&json!([]))));
        assert!(!is_installed(Some(&json!([{"installed": false}]))));
        assert!(!is_installed(Some(&json!([{"installed": true}, {"installed": false}]))));
        assert!(!is_installed(Some(&json!([{"installed": true}, {}]))));
        assert!(!is_installed(Some(&json!({"installed": true}))));
        assert!(!is_installed(None));
    }

    #[test]
    fn split_installed_keeps_source_of_installed_tools() {
        let map = current(json!({
            "jq": [{"installed": true, "source": {"path": "/x/mise.toml"}}],
            "gh": [{"installed": true}]
        }));
        let (found, missing) = split_installed(&names(&["jq", "gh"]), &map);
        assert_eq!(
            found,
            vec![
                ("jq".to_string(), "/x/mise.toml".to_string()),
                ("gh".to_string(), String::new())
            ]
        );
        assert!(missing.is_empty());
    }

    #[test]
    fn split_installed_reports_missing_tools() {
        let map = current(json!({
            "jq": [{"installed": true}],
            "gh": [{"installed": false}],
            "bat": [],
            "rg": [{"installed": true}, {"installed": false}]
        }));
        let (found, missing) = split_installed(&names(&["jq", "gh", "fd", "bat", "rg"]), &map);
        assert_eq!(found, vec![("jq".to_string(), String::new())]);
        assert_eq!(missing, names(&["gh", "fd", "bat", "rg"]));
    }

    // The four ways that reading fails are told apart, and a success is the parsed JSON. `/bin/sh -c <script> --json` stands
    // in for mise: `--json` is added after the script, so the shell takes it as `$0`.
    //
    // The timeout case runs `exec sleep`: a timeout kills the child only, and a sleep started by the shell would outlive the test.
    #[test]
    fn json_tells_a_timeout_a_spawn_failure_an_exit_and_a_parse_failure_apart() {
        let sh = Path::new("/bin/sh");
        assert!(matches!(json(sh, &["-c", "echo '[1]'"], 5), Ok(value) if value == json!([1])));
        assert!(matches!(json(sh, &["-c", "exec sleep 30"], 1), Err(Unread::Timeout(1))));
        assert!(matches!(
            json(Path::new("/no/such/mise"), &["ls"], 5),
            Err(Unread::Spawn(_))
        ));
        assert!(matches!(json(sh, &["-c", "exit 3"], 5), Err(Unread::Exited(done)) if done.code == Some(3)));
        assert!(matches!(json(sh, &["-c", "echo not-json"], 5), Err(Unread::Parse(_))));
    }
}
