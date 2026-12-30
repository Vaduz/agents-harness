//! A report typed inside Codex's sandbox: where nothing outside the temporary directory can be written, the record is left in the outbox beside the message and written to the log when the Stop hook delivers
//! (→ docs/decisions/tasks.md#worker-の担当は-clone-ごとの追記だけの記録から読み機械で見る).
//!
//! The entry is `<outbox>/<sender>/<message id>.task.json` (the message's own file is `<id>.json`, which the message outbox reads and this does not). It carries only what the sandbox decided: the Issue, the commit, the summary and the time it was
//! typed. The role, the clone and the session are decided again by the delivery, from the hook's own clone and session, so an entry cannot name another Worker. The record is written only for a message that was delivered, and only if the
//! task is still working then; an entry whose message was not delivered is dropped, and one whose message is not there yet waits for the next delivery.

use std::path::Path;

use serde_json::{Value, json};

use crate::clone_place::here_of;
use crate::message::core::ids::{file_safe, is_message_id};
use crate::message::io::dirs::{Dirs, check_private, ensure_private};
use crate::message::io::outbox::sender_dir;
use crate::message::io::store::{Store, write_private};
use crate::msg;
use crate::tasks::core::event::{By, Event, Kind, Role};
use crate::tasks::core::state::{Phase, fold, open_task};
use crate::tasks::io::store::TaskLog;

/// What a report typed in the sandbox leaves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The id of the message that goes with it (the outbox's own entry has the same id).
    pub message: String,
    pub issue: String,
    pub commit: String,
    pub summary: Option<String>,
    /// The branch of the pull request, in the PR flow (the sandbox cannot ask GitHub, so the number is not known here).
    pub branch: Option<String>,
    /// When it was typed.
    pub at: String,
}

impl Entry {
    fn to_json(&self) -> Value {
        let mut value = json!({
            "schema": 1,
            "message": self.message,
            "issue": self.issue,
            "commit": self.commit,
            "at": self.at,
        });
        if let Some(summary) = &self.summary {
            value["summary"] = json!(summary);
        }
        if let Some(branch) = &self.branch {
            value["branch"] = json!(branch);
        }
        value
    }

    fn from_json(value: &Value) -> Option<Entry> {
        let object = value.as_object()?;
        if object.get("schema")?.as_u64()? != 1
            || object
                .keys()
                .any(|key| !["schema", "message", "issue", "commit", "at", "summary", "branch"].contains(&key.as_str()))
        {
            return None;
        }
        let text = |key: &str| object.get(key)?.as_str().map(str::to_string);
        let message = text("message").filter(|id| is_message_id(id))?;
        Some(Entry {
            message,
            issue: text("issue")?,
            commit: text("commit")?,
            summary: match object.get("summary") {
                None => None,
                Some(summary) => Some(summary.as_str()?.to_string()),
            },
            branch: match object.get("branch") {
                None => None,
                Some(branch) => Some(branch.as_str()?.to_string()),
            },
            at: text("at")?,
        })
    }
}

fn path_of(outbox: &Path, sender: &str, message: &str) -> std::path::PathBuf {
    sender_dir(outbox, sender).join(format!("{}.task.json", file_safe(message)))
}

/// Leaves the entry in the sender's directory of the outbox.
pub fn write(outbox: &Path, sender: &str, entry: &Entry) -> Result<(), String> {
    if let Some(root) = outbox.parent() {
        ensure_private(root)?;
    }
    ensure_private(outbox)?;
    ensure_private(&sender_dir(outbox, sender))?;
    write_private(
        &path_of(outbox, sender, &entry.message),
        entry.to_json().to_string().as_bytes(),
    )
}

/// The entries of the sender, oldest first by their message id. The directories are checked as the message outbox checks them; entries that cannot be read are dropped.
pub fn entries(outbox: &Path, sender: &str) -> Vec<(Entry, std::path::PathBuf)> {
    let own = sender_dir(outbox, sender);
    let trusted = outbox.parent().is_none_or(|root| check_private(root).is_ok())
        && check_private(outbox).is_ok()
        && check_private(&own).is_ok();
    let Ok(read) = std::fs::read_dir(&own)
        .map(|dir| dir.flatten().collect::<Vec<_>>())
        .map_err(|_| ())
    else {
        return Vec::new();
    };
    if !trusted {
        return Vec::new();
    }
    let mut found: Vec<(Entry, std::path::PathBuf)> = read
        .into_iter()
        .filter(|entry| entry.file_name().to_string_lossy().ends_with(".task.json"))
        .filter_map(|entry| {
            let path = entry.path();
            let parsed = std::fs::read_to_string(&path)
                .ok()
                .and_then(|text| serde_json::from_str::<Value>(&text).ok())
                .and_then(|value| Entry::from_json(&value));
            if parsed.is_none() {
                let _ = std::fs::remove_file(&path);
            }
            parsed.map(|entry| (entry, path))
        })
        .collect();
    found.sort_by(|a, b| a.0.message.cmp(&b.0.message));
    found
}

/// What a delivery did with the entries.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Done {
    pub recorded: Vec<String>,
    pub dropped: Vec<String>,
}

/// Writes the records for the entries of the Codex session `ident`, whose clone is `root`, whose messages are in `store`. Never stops anything: what cannot be written stays for the next delivery or is dropped with a word on the standard error.
pub fn deliver_reports(dirs: &Dirs, root: Option<&Path>, ident: &str, store: &Store) -> Done {
    let mut done = Done::default();
    let found = entries(&dirs.outbox, ident);
    if found.is_empty() {
        return done;
    }
    let here = root.map(here_of);
    // The records of the repository may have become another's since the report was typed.
    let refusal = here.as_ref().and_then(|here| {
        crate::records::io::access::access(dirs, here, crate::records::io::access::Use::Check).refusal
    });
    for (entry, path) in found {
        let Some(here) = here
            .as_ref()
            .filter(|here| matches!(here.place, crate::worker_clone::Place::Worker { .. }))
        else {
            let _ = std::fs::remove_file(&path);
            done.dropped.push(entry.message);
            continue;
        };
        if store.read(&entry.message).is_none() {
            continue;
        }
        let crate::worker_clone::Place::Worker { number, .. } = here.place else {
            continue;
        };
        // The entry stays, so that the record is written once the records are sorted out.
        if let Some(why) = &refusal {
            eprintln!("tasks: {why}");
            continue;
        }
        let log = TaskLog::of(dirs, &here.repo);
        let written = log.hold().and_then(|held| {
            let tasks = fold(&held.read().0);
            let task = open_task(&tasks, &here.name, Some(&entry.issue), &[Phase::Working])
                .map_err(|refusal| refusal.text())?;
            held.append(&Event {
                at: entry.at.clone(),
                repo: here.repo.clone(),
                issue: task.issue.clone(),
                clone: here.name.clone(),
                worker: number,
                by: By {
                    role: Role::Worker,
                    clone: here.name.clone(),
                    session: Some(ident.to_string()),
                },
                kind: Kind::Reported {
                    commit: entry.commit.clone(),
                    message: Some(entry.message.clone()),
                    summary: entry.summary.clone(),
                    pr: None,
                    branch: entry.branch.clone(),
                },
            })
        });
        let _ = std::fs::remove_file(&path);
        match written {
            Ok(()) => done.recorded.push(entry.message),
            Err(why) => {
                let mend = format!(
                    "harness tasks report {}{} --record-only {}",
                    entry.issue,
                    entry
                        .summary
                        .as_ref()
                        .map_or(String::new(), |text| format!(" --summary '{text}'")),
                    entry.message
                );
                eprintln!(
                    "{}",
                    msg!(
                        "tasks.outbox_not_recorded",
                        "tasks: 報告のメッセージ {id} は送ったが、担当の記録に書けなかった: {why}。記録だけを足すには、Worker の clone で sandbox の外から次を実行する: {mend}",
                        id = entry.message,
                        why = why,
                        mend = mend
                    )
                );
                done.dropped.push(entry.message);
            }
        }
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;

    fn entry(id: &str, issue: &str) -> Entry {
        Entry {
            message: id.into(),
            issue: issue.into(),
            commit: "abc123".into(),
            summary: Some("完了".into()),
            branch: None,
            at: "2026-11-10T03:00:00.000Z".into(),
        }
    }

    #[test]
    fn an_entry_is_left_beside_the_message_and_read_back_oldest_first() {
        let scratch = TempDir::new("tasks-outbox-").unwrap();
        let outbox = scratch.path.join("agents-harness-1000/outbox");
        write(&outbox, "codex-019a", &entry("m-2-12345678", "656")).unwrap();
        write(&outbox, "codex-019a", &entry("m-1-12345678", "656")).unwrap();
        let ids: Vec<String> = entries(&outbox, "codex-019a")
            .into_iter()
            .map(|(e, _)| e.message)
            .collect();
        assert_eq!(ids, ["m-1-12345678", "m-2-12345678"]);
        // Another sender's directory has none, and the message outbox does not see these files.
        assert!(entries(&outbox, "codex-other").is_empty());
        let claimed = crate::message::io::outbox::claim_all(&outbox, "codex-019a");
        assert!(claimed.is_empty(), "{claimed:?}");
    }

    #[test]
    fn an_entry_that_is_not_one_this_version_writes_is_dropped_when_read() {
        let scratch = TempDir::new("tasks-outbox-").unwrap();
        let outbox = scratch.path.join("agents-harness-1000/outbox");
        write(&outbox, "codex-019a", &entry("m-1-12345678", "656")).unwrap();
        let own = sender_dir(&outbox, "codex-019a");
        std::fs::write(own.join("m-2-12345678.task.json"), "{\"schema\":1,\"extra\":1}").unwrap();
        std::fs::write(own.join("m-3-12345678.task.json"), "not json").unwrap();
        assert_eq!(entries(&outbox, "codex-019a").len(), 1);
        assert!(!own.join("m-2-12345678.task.json").exists());
        assert!(!own.join("m-3-12345678.task.json").exists());
    }
}
