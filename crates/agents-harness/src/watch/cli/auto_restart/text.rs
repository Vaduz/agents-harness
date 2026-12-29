//! The words and the one outside reading of the automatic restart: why a session was held, and how many messages wait for it.

use crate::msg;
use crate::watch::core::sessions::auto_restart::gates::Hold;
use crate::watch::core::types::session::AgentSessionRow;
use crate::watch::io::pending_index::PendingIndex;

/// How many messages are pending for the session. 0 when the session has no identifier or the store cannot be found: a store that cannot be read holds nothing to deliver.
pub(super) fn pending_messages(row: &AgentSessionRow, index: &mut PendingIndex) -> usize {
    let (Some(ident), Ok(dirs)) = (row.identifier(), crate::message::io::dirs::current()) else {
        return 0;
    };
    index.count(&crate::message::io::store::Store::at(&dirs.store), &ident)
}

/// The reason's name (for saying it once) and the sentence.
pub(super) fn hold_text(hold: &Hold, row: &AgentSessionRow, from: &str, installed: &str) -> (&'static str, String) {
    match hold {
        Hold::Draft => (
            "draft",
            msg!(
                "watch.restart.draft",
                "{agent}（pid {pid}、{from}）は、インストール済みの {installed} より古いが、入力欄に文があるので再起動しない（空になれば再起動する）",
                agent = row.agent,
                pid = row.pid,
                from = from,
                installed = installed
            ),
        ),
        Hold::DraftUnreadable => (
            "draft_unreadable",
            msg!(
                "watch.restart.draft_unreadable",
                "{agent}（pid {pid}、{from}）は、インストール済みの {installed} より古いが、画面から入力欄を読めないので再起動しない",
                agent = row.agent,
                pid = row.pid,
                from = from,
                installed = installed
            ),
        ),
        Hold::FlagsLost(flags) => (
            "flags_lost",
            msg!(
                "watch.restart.flags_lost",
                "{agent}（pid {pid}、{from}）は、インストール済みの {installed} より古いが、役割が無く、再起動で失う起動時のフラグ（{flags}）があるので再起動しない。`harness restart --resume --role <役割>` を手動で実行するか、フラグを付けて起動し直す",
                agent = row.agent,
                pid = row.pid,
                from = from,
                installed = installed,
                flags = flags.join(" ")
            ),
        ),
        Hold::PendingMessages(count) => (
            "pending_messages",
            msg!(
                "watch.restart.pending_messages",
                "{agent}（pid {pid}、{from}）は、インストール済みの {installed} より古いが、保留のメッセージが {count} 件あるので再起動しない（読まれれば再起動する）",
                agent = row.agent,
                pid = row.pid,
                from = from,
                installed = installed,
                count = count
            ),
        ),
        Hold::StartCommand(start) => (
            "start_command",
            msg!(
                "watch.restart.start_command",
                "{agent}（pid {pid}、{from}）は、インストール済みの {installed} より古いが、ペイン {pane} の起動コマンド（{start}）がエージェントを起動する行を含むので再起動しない（再起動すると、そのコマンドが役割の環境変数なしで実行し直される）。ペインを対話シェルで開き直し、起動の行を入力してエージェントを起動すれば、再起動する",
                agent = row.agent,
                pid = row.pid,
                from = from,
                installed = installed,
                pane = row.pane.as_deref().unwrap_or_default(),
                start = start
            ),
        ),
        Hold::ArgvUnreadable => (
            "argv_unreadable",
            msg!(
                "watch.restart.argv_unreadable",
                "{agent}（pid {pid}、{from}）は、インストール済みの {installed} より古いが、起動時の引数を読めない（/proc が無い）ので再起動しない",
                agent = row.agent,
                pid = row.pid,
                from = from,
                installed = installed
            ),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::session_row;

    #[test]
    fn every_reason_names_the_session_its_versions_and_what_to_do_and_has_a_name_of_its_own() {
        let mut row = session_row();
        row.pid = 42;
        row.agent = "claude".to_string();
        row.pane = Some("%7".to_string());
        let holds = [
            Hold::Draft,
            Hold::DraftUnreadable,
            Hold::FlagsLost(vec!["--model".to_string(), "opus".to_string()]),
            Hold::PendingMessages(3),
            Hold::ArgvUnreadable,
            Hold::StartCommand(r#"zsh -ic "claude -r abc; exec zsh""#.to_string()),
        ];
        let said: Vec<(&str, String)> = holds
            .iter()
            .map(|hold| hold_text(hold, &row, "2.1.317", "2.1.318"))
            .collect();
        for (_, text) in &said {
            assert!(
                text.contains("pid 42") && text.contains("2.1.317") && text.contains("2.1.318"),
                "{text}"
            );
        }
        // Each reason is said once for itself, so two different reasons for one session are both said.
        let mut names: Vec<&str> = said.iter().map(|(name, _)| *name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), holds.len());
        assert!(said[2].1.contains("--model opus"));
        assert!(said[3].1.contains('3'));
        assert!(said[5].1.contains("%7") && said[5].1.contains(r#"zsh -ic "claude -r abc; exec zsh""#));
    }

    #[test]
    fn a_session_with_no_identifier_has_no_pending_messages() {
        // Failing example is the store, which is process-wide and not touched here: a session whose conversation id is unknown has no address a message could be pending for.
        let mut row = session_row();
        row.session_id = None;
        assert_eq!(pending_messages(&row, &mut PendingIndex::default()), 0);
    }
}
