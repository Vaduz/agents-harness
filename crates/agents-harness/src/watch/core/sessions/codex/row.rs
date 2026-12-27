//! Folding what is known about one Codex thread into one row of the sessions section.

use super::rollout::CodexSessionMeta;
use super::tip::CodexTip;
use crate::watch::core::sessions::claude::{elapsed_seconds, tree_label};
use crate::watch::core::types::session::AgentSessionRow;

/// The line typed to restart a thread. `resume <id>` names the thread by id; with no argument a picker opens, and `--last` takes whichever thread was written to most recently, and either can bring up the wrong one.
fn codex_resume_command(thread_id: &str) -> String {
    format!("codex resume {thread_id}")
}

/// What `io` found out besides the rollout.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CodexRowExtra {
    pub name: Option<String>,
    pub is_self: bool,
    /// The tmux pane it is in, or None outside tmux.
    pub pane: Option<String>,
    /// Whether that pane can be used for a restart (`tmux_panes::Placement`).
    pub restartable: bool,
    /// `AGENT_ROLE` of the process.
    pub role: Option<String>,
    /// The version of the CLI the process runs (`core::sessions::codex::version`), or None when it could not be read. Not the thread's `cli_version`, which is the version that created it.
    pub version: Option<String>,
}

/// Folds into one row. Without a name, the head of the thread id is used: unnamed rows cannot be told apart.
pub fn to_codex_session_row(
    meta: &CodexSessionMeta,
    pid: u32,
    tip: &CodexTip,
    now_ms: i64,
    extra: CodexRowExtra,
) -> AgentSessionRow {
    let changed_at_ms = tip.status_at_ms.or(meta.started_at_ms);
    AgentSessionRow {
        pid,
        agent: "codex".to_string(),
        name: extra
            .name
            .unwrap_or_else(|| format!("({})", meta.thread_id.chars().take(8).collect::<String>())),
        tree: tree_label(&meta.cwd),
        cwd: meta.cwd.clone(),
        session_id: Some(meta.thread_id.clone()),
        role: extra.role,
        status: tip.status.clone(),
        model: tip.model.clone(),
        context_tokens: tip.context_tokens,
        idle_seconds: changed_at_ms.map(|at| elapsed_seconds(now_ms, at)),
        status_at_ms: changed_at_ms,
        version: extra.version,
        is_self: extra.is_self,
        pane: extra.pane,
        restartable: extra.restartable,
        unrecorded: false,
        started_seconds_ago: None,
        // The rollout is the file the process currently has open, so having read it is proof enough that there is something to resume.
        resume: Some(codex_resume_command(&meta.thread_id)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::iso;
    use crate::watch::core::sessions::codex::testing::meta;

    #[test]
    fn a_row_folds_the_tree_the_elapsed_time_and_the_version_the_process_runs() {
        let now = iso::parse("2026-08-21T18:32:30.000Z").unwrap();
        let tip = CodexTip {
            status: crate::session_status::Status::Busy,
            status_at_ms: iso::parse("2026-08-21T18:32:00.000Z"),
            model: Some("gpt-5.6-sol".to_string()),
            context_tokens: Some(86472),
        };
        let row = to_codex_session_row(
            &meta(|_| {}),
            2_133_881,
            &tip,
            now,
            CodexRowExtra {
                name: Some("fix the 404".to_string()),
                role: Some("worker".to_string()),
                version: Some("0.167.0".to_string()),
                ..CodexRowExtra::default()
            },
        );
        assert_eq!(
            (
                row.pid,
                row.agent.as_str(),
                row.name.as_str(),
                row.tree.as_str(),
                row.cwd.as_str(),
                row.status.as_str()
            ),
            (2_133_881, "codex", "fix the 404", "site", "/home/user/site", "busy")
        );
        assert_eq!(
            (
                row.model.as_deref(),
                row.context_tokens,
                row.idle_seconds,
                row.version.as_deref(),
                row.role.as_deref()
            ),
            (
                Some("gpt-5.6-sol"),
                Some(86472),
                Some(30),
                Some("0.167.0"),
                Some("worker")
            )
        );
        assert_eq!(row.session_id.as_deref(), Some("01a02588-fc7c-7070-b611-629df45b305e"));
        assert!(!row.unrecorded);
    }

    #[test]
    fn the_version_of_a_row_is_the_process_s_and_never_the_one_that_created_the_thread() {
        let now = iso::parse("2026-08-21T18:32:30.000Z").unwrap();
        let tip = CodexTip::unknown();
        // The thread was created by 0.149.0 (its `session_meta`) and resumed by a process of 0.167.0: the row says 0.167.0.
        let version = |extra: Option<&str>| {
            to_codex_session_row(
                &meta(|_| {}),
                1,
                &tip,
                now,
                CodexRowExtra {
                    version: extra.map(str::to_string),
                    ..CodexRowExtra::default()
                },
            )
            .version
        };
        assert_eq!(version(Some("0.167.0")).as_deref(), Some("0.167.0"));
        // Failing example: a process whose version could not be read gives no version, not the old one of the thread.
        assert_eq!(version(None), None);
    }

    #[test]
    fn a_row_carries_the_pane_and_the_resume_line_and_falls_back_to_the_head_of_the_id() {
        let now = iso::parse("2026-08-21T18:32:30.000Z").unwrap();
        let tip = CodexTip::unknown();
        let in_pane = to_codex_session_row(
            &meta(|_| {}),
            1,
            &tip,
            now,
            CodexRowExtra {
                pane: Some("%2".to_string()),
                ..CodexRowExtra::default()
            },
        );
        assert_eq!(in_pane.pane.as_deref(), Some("%2"));
        assert_eq!(
            in_pane.resume.as_deref(),
            Some("codex resume 01a02588-fc7c-7070-b611-629df45b305e")
        );
        // Outside tmux there is no pane. Unnamed rows use the head of the id, and with no status time the elapsed time is measured from the start.
        assert_eq!(in_pane.name, "(01a02588)");
        let outside = to_codex_session_row(&meta(|_| {}), 1, &tip, now, CodexRowExtra::default());
        assert_eq!(outside.pane, None);
        assert_eq!(
            outside.idle_seconds,
            Some(((now - meta(|_| {}).started_at_ms.unwrap()) as f64 / 1000.0).round() as u64)
        );
    }
}
