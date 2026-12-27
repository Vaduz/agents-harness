//! What a pull is told: the paths that block it, the roles that may be in the clone while it is pulled into, and the commands to run after it.

use crate::config::{self, value::Value};
use crate::msg;
use crate::watch::core::plan::{AfterPullHook, BlockedPath};

use super::fields::{list_field, read_rows, reject_unknown_keys, string_field};

/// The paths that block a pull (`pull_blocked`). An entry that is not `"<prefix>=<reason>"` is left out and one line says why.
pub(super) fn blocked_paths(values: &[(String, Value)], problems: &mut Vec<String>) -> Vec<BlockedPath> {
    let mut blocked = Vec::new();
    for entry in config::typed::strings(values, "PULL_BLOCKED") {
        match blocked_from(&entry) {
            Some(rule) => blocked.push(rule),
            None => problems.push(msg!(
                "watch.tree.bad_blocked",
                "pull_blocked の {entry} は \"<接頭辞>=<理由>\" の形でないので除いた",
                entry = entry
            )),
        }
    }
    blocked
}

/// The roles whose sessions may be in the clone while it is pulled into (`pull_allow_roles`), trimmed and listed once. A blank entry is left out and one line says so.
pub(super) fn allow_roles(values: &[(String, Value)], problems: &mut Vec<String>) -> Vec<String> {
    let mut allow_roles: Vec<String> = Vec::new();
    for entry in config::typed::strings(values, "PULL_ALLOW_ROLES") {
        let role = entry.trim();
        if role.is_empty() {
            problems.push(msg!(
                "watch.tree.bad_allow_role",
                "pull_allow_roles に空の項目があるので除いた"
            ));
        } else if !allow_roles.iter().any(|known| known == role) {
            allow_roles.push(role.to_string());
        }
    }
    allow_roles
}

/// The commands to run after a pull (`[[watch.after_pull]]`).
pub(super) fn after_pull(values: &[(String, Value)], problems: &mut Vec<String>) -> Vec<AfterPullHook> {
    read_rows(
        values,
        "AFTER_PULL",
        |fields, _| hook_from(fields),
        |number, reason| {
            msg!(
                "watch.tree.bad_after_pull",
                "after_pull の {number} 番目を除いた: {reason}",
                number = number,
                reason = reason
            )
        },
        problems,
    )
}

fn hook_from(row: &[(String, Value)]) -> Result<AfterPullHook, String> {
    reject_unknown_keys(row, "watch.after_pull")?;
    let command = string_field(row, "command")?.ok_or_else(|| msg!("watch.tree.no_command", "command が無い"))?;
    Ok(AfterPullHook {
        label: string_field(row, "label")?.unwrap_or_else(|| command.clone()),
        command,
        args: list_field(row, "args")?.unwrap_or_default(),
        run_on: list_field(row, "run_on")?,
    })
}

/// `"<prefix>=<reason>"`, both trimmed and not empty.
fn blocked_from(entry: &str) -> Option<BlockedPath> {
    let (prefix, reason) = entry.split_once('=')?;
    let (prefix, reason) = (prefix.trim(), reason.trim());
    (!prefix.is_empty() && !reason.is_empty()).then(|| BlockedPath {
        prefix: prefix.to_string(),
        reason: reason.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use crate::config::value::Value;
    use crate::test_support::{table, values};
    use crate::watch::cli::tree::settings::settings_of;

    #[test]
    fn a_mistyped_blocked_entry_is_left_out_and_said() {
        let settings = settings_of(&values(&[(
            "PULL_BLOCKED",
            Value::strs(&["no-equals", "=reason", "prefix=", "ok/=fine"]),
        )]));
        assert_eq!(settings.blocked.len(), 1);
        assert_eq!(settings.blocked[0].prefix, "ok/");
        assert_eq!(settings.problems.len(), 3);
    }

    #[test]
    fn the_roles_that_allow_a_pull_default_to_none_and_an_empty_entry_is_left_out_and_said() {
        // Passing example: nothing written allows no role, with nothing said. Failing example: a blank entry is dropped with one line, a repeated role is kept once, and the
        // others are trimmed.
        let none = settings_of(&values(&[]));
        assert!(none.allow_roles.is_empty() && none.problems.is_empty());
        let listed = settings_of(&values(&[(
            "PULL_ALLOW_ROLES",
            Value::strs(&["organizer", " organizer ", "", "  ", "reviewer"]),
        )]));
        assert_eq!(listed.allow_roles, ["organizer", "reviewer"]);
        assert_eq!(listed.problems.len(), 2);
    }

    #[test]
    fn after_pull_hooks_default_the_label_to_the_command_and_gate_on_whole_paths() {
        let settings = settings_of(&values(&[(
            "AFTER_PULL",
            Value::List(vec![
                table(&[("command", Value::str("make")), ("args", Value::strs(&["cron"]))]),
                table(&[
                    ("label", Value::str("cron:restore")),
                    ("command", Value::str("npm")),
                    ("run_on", Value::strs(&["cron/schedule.json"])),
                ]),
                table(&[("label", Value::str("no command"))]),
                table(&[("command", Value::str("x")), ("run", Value::str("typo"))]),
            ]),
        )]));
        assert_eq!(settings.after_pull.len(), 2);
        assert_eq!(settings.after_pull[0].label, "make");
        assert_eq!(settings.after_pull[0].run_on, None);
        assert_eq!(
            settings.after_pull[1].run_on,
            Some(vec!["cron/schedule.json".to_string()])
        );
        assert_eq!(settings.problems.len(), 2);
    }
}
