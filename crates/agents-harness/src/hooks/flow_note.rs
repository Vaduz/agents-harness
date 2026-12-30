//! The sentence SessionStart gives to a session that has a role: the flow the work of this repository goes in, from `[tasks] flow` (→ docs/decisions/tasks.md#worker-の作業の流れは設定で選びpr-の形では-gh-を-organizer-が直接打つ).
//!
//! The role prompts are fixed texts, so they cannot say which flow a repository chose; this sentence says it, as the sentence about the language of the messages does. The value is the one the clone has committed (not the working tree), the one
//! `harness tasks` and the guard read. A value that cannot be read is not told (the commands that need it say why). It is given at the start of the session, after a compaction and after `/clear`, with the sentence about the language. A session without a role
//! is not told.

use std::env;
use std::path::Path;

use crate::msg;
use crate::role;
use crate::tasks::core::flow::{Flow, Setting};
use crate::tasks::io::github::{committed_push_check, committed_setting};

/// The sentence for a session with `role` in a repository whose setting is `setting` and whose check before a push is `check`; empty for a session with no role. In the PR flow the sentence names the check (the items are joined by
/// spaces for reading, and an item with a space is shown as it is) or, when the written value cannot be read, says why and tells the Worker to ask the Organizer.
pub fn sentence(role: &str, setting: Setting, check: &Result<Vec<String>, String>) -> String {
    if role.trim().is_empty() {
        return String::new();
    }
    match setting.flow {
        Flow::Push => msg!(
            "session_start.flow_push",
            "このリポジトリの作業の流れは push の形（設定 [tasks] flow）: Worker は既定のブランチで作業して push し、harness tasks report で報告する。\
             Organizer は push 済みの commit を読んで受け入れる。"
        ),
        Flow::Pr => {
            let flow = msg!(
                "session_start.flow_pr",
                "このリポジトリの作業の流れは PR の形（設定 [tasks] flow）: Worker は branch で作業して push し、本文に Fix #<Issue 番号> と書いた PR を出して harness tasks report で報告する（既定のブランチへの push は guard が止める）。\
                 Organizer は PR をレビューし、{method} で merge してから harness tasks accept で受け入れる。",
                method = setting.merge_method.as_str()
            );
            let check = match check {
                Ok(words) => msg!(
                    "session_start.flow_pr_check",
                    "Worker が push の前に実行するチェックは {check}（設定 [tasks] push_check）。",
                    check = words.join(" ")
                ),
                Err(why) => msg!(
                    "session_start.flow_pr_check_invalid",
                    "Worker が push の前に実行するチェックは、設定を読めないので分からない: {why}。推測で選ばず、Organizer に聞く。",
                    why = why
                ),
            };
            format!("{flow}{check}")
        }
    }
}

/// The sentence for this session in the repository at `root`: empty when the session has no role, or the setting cannot be read.
pub fn note(root: &Path) -> String {
    let role = env::var(role::ENV).unwrap_or_default();
    if role.trim().is_empty() {
        return String::new();
    }
    committed_setting(root).map_or_else(
        |_| String::new(),
        |setting| sentence(&role, setting, &committed_push_check(root)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tasks::core::flow::MergeMethod;

    // The sentence names the flow of the repository (and, for the PR flow, how it is merged), and a session with no role is not told. Failing example: a roleless session told, or the sentence naming the other flow.
    #[test]
    fn a_session_with_a_role_is_told_the_flow_and_one_without_is_not() {
        let push = sentence(
            "worker",
            Setting {
                flow: Flow::Push,
                merge_method: MergeMethod::Squash,
            },
            &Ok(vec!["x".to_string()]),
        );
        let pr = sentence(
            "organizer",
            Setting {
                flow: Flow::Pr,
                merge_method: MergeMethod::Merge,
            },
            &Ok(vec!["make".to_string(), "check".to_string()]),
        );
        assert!(push.contains("push の形") && !push.contains("PR の形"), "{push}");
        assert!(
            pr.contains("PR の形") && pr.contains("merge") && !pr.contains("push の形"),
            "{pr}"
        );
        assert_eq!(sentence("", Setting::default(), &Ok(vec![])), "");
        assert_eq!(sentence("  ", Setting::default(), &Ok(vec![])), "");
        // The check is named in the PR flow only (the push flow has no such step), and an unreadable value says why and sends the Worker to the Organizer instead of naming a check.
        assert!(
            pr.contains("make check") && !pr.contains("チェックは harness check"),
            "{pr}"
        );
        assert!(!push.contains("push_check"), "{push}");
        let bad = sentence("worker", Setting::default(), &Err("REASON".to_string()));
        assert!(bad.contains("REASON") && bad.contains("Organizer"), "{bad}");
    }
}
