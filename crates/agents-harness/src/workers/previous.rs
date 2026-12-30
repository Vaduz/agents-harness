//! The previous conversation of a Worker clone, decided from the transcripts that stay behind after the sessions died (→ docs/decisions/restart.md#全部のセッションが終わった後に担当の途中の-worker-を前の会話のまま開き直す).
//!
//! Pure: the transcripts of the clone (id and last write time), the session records, the liveness of each record and the transcript check are given. The transcripts are the source because `~/.claude/sessions/<pid>.json`
//! is removed by Claude Code itself when the session ends by `/exit` or by the hang-up of a killed tmux server, and stays only when the process is killed outright (measured; the decision record has the conditions), so the record of
//! the accident is not there. The records only add a name and a state to a conversation that has a transcript. The conversation id is typed into a command line, so only the shape Claude Code writes (a UUID) is accepted.

use crate::msg;
use crate::watch::core::sessions::claude::AgentSessionRecord;

/// One conversation that could be continued.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub id: String,
    /// The name and the state a session record of the conversation holds, when one is left.
    pub name: Option<String>,
    pub status: Option<String>,
    /// When the transcript was last written, in milliseconds.
    pub updated_ms: i64,
}

/// Whether `text` has the shape of the id Claude Code writes: a lower-case UUID (8-4-4-4-12). Nothing else is put into a command line.
pub fn is_conversation_id(text: &str) -> bool {
    let groups: Vec<&str> = text.split('-').collect();
    groups.len() == 5
        && groups.iter().zip([8usize, 4, 4, 4, 12]).all(|(group, len)| {
            group.len() == len && group.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        })
}

/// The reason to stop if `id` (given by `--resume`) does not have the shape of a conversation id.
pub fn check_conversation_id(id: &str) -> Result<(), String> {
    if is_conversation_id(id) {
        return Ok(());
    }
    Err(msg!(
        "workers.open_bad_id",
        "会話の id の形式ではない: {id}。小文字の UUID を指定する（候補は harness workers open --worker <番号> --resume --check で表示する）",
        id = id.chars().take(60).collect::<String>()
    ))
}

/// The conversations of the clone that are not running, the newest first. `transcripts` is each transcript of the clone's project directory with its last write time. `records` and `live` (per record) name the
/// conversations a live session runs, which are left out (open elsewhere), and give the name and the state of the others when a record is left.
pub fn candidates(transcripts: &[(String, i64)], records: &[AgentSessionRecord], live: &[bool]) -> Vec<Candidate> {
    let mut found: Vec<Candidate> = Vec::new();
    for (id, updated_ms) in transcripts {
        if !is_conversation_id(id)
            || records
                .iter()
                .zip(live)
                .any(|(record, live)| *live && record.session_id == *id)
        {
            continue;
        }
        let record = records
            .iter()
            .filter(|record| record.session_id == *id)
            .max_by_key(|record| record.status_updated_at_ms.or(record.started_at_ms));
        found.push(Candidate {
            id: id.clone(),
            name: record.and_then(|record| record.name.clone()),
            status: record.and_then(|record| record.status.clone()),
            updated_ms: *updated_ms,
        });
    }
    found.sort_by(|a, b| b.updated_ms.cmp(&a.updated_ms).then_with(|| a.id.cmp(&b.id)));
    found.dedup_by(|a, b| a.id == b.id);
    found
}

/// The conversation to continue, or the reason there is none. With no `given` id, the newest candidate; with one, that id, which needs the shape and a transcript under this clone's project directory
/// (it does not need to be a candidate: a record is not required) and must not be one that a live session runs (`running`).
pub fn choose(
    found: &[Candidate],
    given: Option<&str>,
    has_transcript: &dyn Fn(&str) -> bool,
    running: &[String],
    clone: &str,
) -> Result<String, String> {
    let Some(id) = given else {
        return found.first().map(|candidate| candidate.id.clone()).ok_or_else(|| {
            msg!(
                "workers.open_no_candidate",
                "clone {clone} の会話の記録（~/.claude/projects/ の下の、clone の project のディレクトリの <id>.jsonl）が無い。--new で新しい会話を開くか、--resume <会話の id> で指定する",
                clone = clone
            )
        });
    };
    check_conversation_id(id)?;
    if running.iter().any(|live| live == id) {
        return Err(msg!(
            "workers.open_id_running",
            "会話 {id} は、生きているセッションが使っている。同じ会話を 2 つで開かない",
            id = id
        ));
    }
    if !has_transcript(id) {
        return Err(msg!(
            "workers.open_id_no_transcript",
            "会話 {id} の記録が、clone {clone} の project のディレクトリの下に無い。別の clone の会話は開かない",
            id = id,
            clone = clone
        ));
    }
    Ok(id.to_string())
}

/// The conversation ids a task log holds for a clone: the Worker's session at the assignment and at the last report, as `claude-<id>` (or `codex-<id>`) written there. Only the Claude ones, without the prefix.
pub fn logged_ids(assigned: Option<&str>, reported: Option<&str>) -> Vec<String> {
    [assigned, reported]
        .into_iter()
        .flatten()
        .filter_map(|session| session.strip_prefix("claude-"))
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch::core::sessions::claude::parse_agent_session;

    const A: &str = "11111111-1111-4111-8111-111111111111";
    const B: &str = "22222222-2222-4222-8222-222222222222";
    const C: &str = "33333333-3333-4333-8333-333333333333";
    const OTHER: &str = "44444444-4444-4444-8444-444444444444";

    fn record(pid: u32, id: &str, updated: i64) -> AgentSessionRecord {
        parse_agent_session(&format!(
            r#"{{"pid":{pid},"sessionId":"{id}","cwd":"/w/repo4","status":"busy","statusUpdatedAt":{updated},"entrypoint":"cli","name":"n{pid}"}}"#
        ))
        .expect("a record")
    }

    fn t(id: &str, at: i64) -> (String, i64) {
        (id.to_string(), at)
    }

    #[test]
    fn only_the_uuid_shape_is_an_id() {
        assert!(is_conversation_id(A));
        // Failing examples: an upper-case one, a short one, a shell word, an option, an empty one.
        for text in [
            "11111111-1111-4111-8111-11111111111G",
            "11111111-1111-4111-8111-11111111111",
            "11111111-1111-4111-8111-111111111111; rm",
            "--help",
            "",
            "AAAAAAAA-1111-4111-8111-111111111111",
        ] {
            assert!(!is_conversation_id(text), "{text}");
        }
    }

    #[test]
    fn the_transcripts_of_the_clone_come_newest_first_with_what_a_left_record_adds() {
        // B has a record that was left; A and C have none (the usual case after the accident). A file whose name is not an id is not a conversation.
        let transcripts = [t(A, 10), t(B, 30), t(C, 20), t("notes", 99)];
        let records = [record(1, B, 5)];
        let found = candidates(&transcripts, &records, &[false]);
        assert_eq!(
            found
                .iter()
                .map(|c| (c.id.as_str(), c.updated_ms, c.name.as_deref()))
                .collect::<Vec<_>>(),
            [(B, 30, Some("n1")), (C, 20, None), (A, 10, None)]
        );
        // Failing: a conversation that a live record names is open elsewhere, so it is not a candidate. A record that is not live adds its name only.
        let found = candidates(&transcripts, &records, &[true]);
        assert_eq!(found.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), [C, A]);
        assert!(candidates(&[], &records, &[false]).is_empty());
    }

    #[test]
    fn the_newest_is_chosen_and_a_given_id_needs_shape_transcript_and_no_live_session() {
        let found = candidates(&[t(A, 1), t(B, 2)], &[], &[]);
        let has = |id: &str| id == A || id == B || id == C;
        assert_eq!(choose(&found, None, &has, &[], "/w/r"), Ok(B.to_string()));
        // An id that is not a candidate is still taken when its transcript is in this clone's directory.
        assert_eq!(choose(&found, Some(C), &has, &[], "/w/r"), Ok(C.to_string()));
        // Failing: none at all, a bad shape, no transcript for the given one, and one that a live session runs.
        assert!(
            choose(&[], None, &has, &[], "/w/r")
                .unwrap_err()
                .contains("project のディレクトリの <id>.jsonl")
        );
        assert!(
            choose(&found, Some("x; rm"), &has, &[], "/w/r")
                .unwrap_err()
                .contains("形式ではない")
        );
        assert!(
            choose(&found, Some(OTHER), &has, &[], "/w/r")
                .unwrap_err()
                .contains("project のディレクトリの下に無い")
        );
        assert!(
            choose(&found, Some(B), &has, &[B.to_string()], "/w/r")
                .unwrap_err()
                .contains("2 つで開かない")
        );
    }

    #[test]
    fn the_logged_ids_are_the_claude_ones_without_the_prefix() {
        let claude = format!("claude-{A}");
        let codex = format!("codex-{B}");
        assert_eq!(logged_ids(Some(&claude), Some(&codex)), [A]);
        assert_eq!(logged_ids(None, None), Vec::<String>::new());
    }
}
