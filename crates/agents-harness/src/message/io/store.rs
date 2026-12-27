//! The messages on disk: one file per message (`<id>.json`), written to a temporary file and renamed into place, readable by the owner only.
//!
//! A reader of the store never creates anything (`harness message read` must work where nothing can be written), and a writer creates the directory on its first write. The state of a message
//! (pending or notified, and when and how) is kept in its own file, so a rewrite replaces the file whole, under the lock of the target it concerns.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde_json::Value;

use super::dirs::{check_private, ensure_private};
use super::lock::{self, Lock};
use crate::message::core::ids::{file_safe, is_message_id};
use crate::message::core::schema::{Message, State};
use crate::message::core::tune::{LOCK_WAIT, WAITER_PROBE};
use crate::{msg, private_dir};

/// The store at one directory.
#[derive(Clone, Debug)]
pub struct Store {
    dir: PathBuf,
}

/// Writes `bytes` to `path` through a temporary file in the same directory, with mode 0600. A reader sees the old file or the new one, never a half.
pub fn write_private(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let name = path
        .file_name()
        .map_or_default(|name| name.to_string_lossy().to_string());
    let temp = path.with_file_name(format!(".{name}.tmp{}", private_dir::writer_mark()));
    let fail = |err: std::io::Error| {
        msg!(
            "message.write_failed",
            "{path} に書けない: {err}",
            path = path.display(),
            err = err
        )
    };
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&temp)
        .map_err(fail)?;
    if let Err(err) = file.write_all(bytes).and_then(|()| file.flush()) {
        let _ = fs::remove_file(&temp);
        return Err(fail(err));
    }
    fs::rename(&temp, path).map_err(|err| {
        let _ = fs::remove_file(&temp);
        fail(err)
    })
}

impl Store {
    /// The store at `dir`. Nothing is read or created.
    pub fn at(dir: &Path) -> Store {
        Store { dir: dir.to_path_buf() }
    }

    /// The directory.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Makes the directory (and the ones for locks, for the waiting hooks' locks and for the records of failed turns) private. Called by a writer before its first write.
    pub fn prepare(&self) -> Result<(), String> {
        ensure_private(&self.dir)?;
        ensure_private(&self.dir.join("locks"))?;
        ensure_private(&self.dir.join("waiters"))?;
        ensure_private(&self.dir.join("failures"))
    }

    /// Where the record of the failed turns of `ident` is.
    pub fn failure_path(&self, ident: &str) -> PathBuf {
        self.dir.join("failures").join(file_safe(ident))
    }

    fn path_of(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.json"))
    }

    /// Writes (or rewrites) a message. The id must have the form of one.
    pub fn write(&self, message: &Message) -> Result<(), String> {
        if !is_message_id(&message.id) {
            return Err(msg!(
                "message.id_form",
                "メッセージの id（{id}）が id の形でない",
                id = message.id
            ));
        }
        write_private(&self.path_of(&message.id), message.to_json().to_string().as_bytes())
    }

    /// The message with this id. None when there is none (or the id is not of the form, or the file is not a message).
    pub fn read(&self, id: &str) -> Option<Message> {
        if !is_message_id(id) || check_private(&self.dir).is_err() {
            return None;
        }
        let text = fs::read_to_string(self.path_of(id)).ok()?;
        Message::from_json(&serde_json::from_str::<Value>(&text).ok()?).ok()
    }

    /// Every message in the store, oldest first. A file that is not a message is skipped.
    pub fn all(&self) -> Vec<Message> {
        if check_private(&self.dir).is_err() {
            return Vec::new();
        }
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut found: Vec<Message> = entries
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().to_string();
                let id = name.strip_suffix(".json")?;
                self.read(id)
            })
            .collect();
        found.sort_by(|left, right| (&left.sent_at, &left.id).cmp(&(&right.sent_at, &right.id)));
        found
    }

    /// The lock that serialises work on one target. The name is made safe to use as a file name.
    pub fn lock_target(&self, ident: &str) -> Result<Lock, String> {
        let name = file_safe(ident);
        lock::acquire(&self.dir.join("locks").join(format!("{name}.lock")), LOCK_WAIT)
    }

    fn waiter_path(&self, ident: &str) -> PathBuf {
        self.dir.join("waiters").join(format!("{}.lock", file_safe(ident)))
    }

    /// Takes the lock a waiting hook holds for as long as it waits for `ident`, retrying for `WAITER_PROBE` (a `send` takes it for an instant to look). The reason if another waiter holds it.
    pub fn take_waiter(&self, ident: &str) -> Result<Lock, String> {
        lock::acquire(&self.waiter_path(ident), WAITER_PROBE)
    }

    /// Whether a hook is waiting for `ident` now. Nothing is created.
    pub fn waiter_held(&self, ident: &str) -> bool {
        lock::is_held(&self.waiter_path(ident))
    }

    /// The messages waiting for `ident`: pending and unread, oldest first.
    pub fn pending_for(&self, ident: &str) -> Vec<Message> {
        self.all()
            .into_iter()
            .filter(|message| message.to == ident && message.state == State::Pending && message.read_at.is_none())
            .collect()
    }

    /// Removes the message files and the records of failed turns older than `keep_days`, and the leftovers of an interrupted write older than a day. Returns how many files went.
    pub fn prune(&self, keep_days: u64) -> usize {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return 0;
        };
        let day = Duration::from_hours(24);
        let old = |meta: &fs::Metadata, limit: Duration| {
            meta.modified()
                .ok()
                .and_then(|at| SystemTime::now().duration_since(at).ok())
                .is_some_and(|age| age > limit)
        };
        let mut removed = 0;
        let kept = day * u32::try_from(keep_days).unwrap_or(u32::MAX);
        for entry in fs::read_dir(self.dir.join("failures")).into_iter().flatten().flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_file() && old(&meta, kept) && fs::remove_file(entry.path()).is_ok() {
                removed += 1;
            }
        }
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let Ok(meta) = entry.metadata() else { continue };
            let is_message = name.strip_suffix(".json").is_some_and(is_message_id);
            let is_leftover = name.starts_with(".m-") && name.contains(".json.tmp");
            let limit = if is_message { kept } else { day };
            if meta.is_file()
                && (is_message || is_leftover)
                && old(&meta, limit)
                && fs::remove_file(entry.path()).is_ok()
            {
                removed += 1;
            }
        }
        removed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::core::schema::{State, Via};
    use crate::tempdir::TempDir;
    use std::os::unix::fs::PermissionsExt;

    fn message(id: &str, sent_at: &str) -> Message {
        Message {
            id: id.to_string(),
            from: "codex-a".into(),
            to: "claude-b".into(),
            body: "本文".into(),
            sent_at: sent_at.to_string(),
            reply_to: None,
            state: State::Pending,
            read_at: None,
        }
    }

    #[test]
    fn a_message_is_written_private_read_back_and_rewritten_whole() {
        let scratch = TempDir::new("message-store-").unwrap();
        let store = Store::at(&scratch.path.join("messages"));
        assert!(store.all().is_empty() && store.read("m-1-12345678").is_none());
        store.prepare().unwrap();
        let mut sent = message("m-1-12345678", "2026-11-02T00:00:00.000Z");
        store.write(&sent).unwrap();
        let file = store.dir().join("m-1-12345678.json");
        assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(fs::metadata(store.dir()).unwrap().permissions().mode() & 0o777, 0o700);
        assert_eq!(store.read("m-1-12345678"), Some(sent.clone()));
        sent.state = State::Notified {
            at: "t".into(),
            via: Via::Pane,
        };
        store.write(&sent).unwrap();
        assert_eq!(store.read("m-1-12345678"), Some(sent));
        // No temporary file is left.
        let names: Vec<String> = fs::read_dir(store.dir())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        assert!(names.iter().all(|name| !name.contains(".tmp")), "{names:?}");
    }

    #[test]
    fn the_listing_is_oldest_first_and_skips_what_is_not_a_message() {
        let scratch = TempDir::new("message-store-").unwrap();
        let store = Store::at(&scratch.path.join("m"));
        store.prepare().unwrap();
        store
            .write(&message("m-2-00000002", "2026-11-02T00:00:02.000Z"))
            .unwrap();
        store
            .write(&message("m-1-00000001", "2026-11-02T00:00:01.000Z"))
            .unwrap();
        fs::write(store.dir().join("m-3-00000003.json"), "not json").unwrap();
        fs::write(store.dir().join("notes.json"), "{}").unwrap();
        let ids: Vec<String> = store.all().into_iter().map(|m| m.id).collect();
        assert_eq!(ids, ["m-1-00000001", "m-2-00000002"]);
        // An id that is not of the form is neither written nor read.
        assert!(store.write(&message("../x", "t")).is_err());
        assert!(store.read("../x").is_none());
    }

    #[test]
    fn a_waiter_is_held_by_one_hook_and_seen_by_a_look_that_creates_nothing() {
        // Failing: a second waiter for the same session while the first holds the lock; a look at a store with no directory. Passing: another session's waiter; the same session once the first let go.
        let scratch = TempDir::new("message-store-").unwrap();
        let store = Store::at(&scratch.path.join("m"));
        assert!(!store.waiter_held("claude-a"));
        assert!(!store.dir().exists(), "looking created nothing");
        store.prepare().unwrap();
        assert!(!store.waiter_held("claude-a"));
        let first = store.take_waiter("claude-a").unwrap();
        assert!(store.waiter_held("claude-a") && !store.waiter_held("claude-b"));
        assert!(store.take_waiter("claude-a").is_err());
        assert!(store.take_waiter("claude-b").is_ok());
        drop(first);
        // A process another test thread forks at this instant holds the descriptor until it execs, so the release is waited for.
        let step = Duration::from_millis(20);
        let released = (0..lock::PATIENT.as_millis() / step.as_millis()).any(|_| {
            let free = !store.waiter_held("claude-a");
            if !free {
                std::thread::sleep(step);
            }
            free
        });
        assert!(released);
        // The probe above may have been forked into a child as well, and `take_waiter` gives up after `WAITER_PROBE`, so it is tried again for as long as `PATIENT`.
        let attempts = lock::PATIENT.as_millis() / WAITER_PROBE.as_millis();
        assert!((0..attempts).any(|_| store.take_waiter("claude-a").is_ok()));
        assert_eq!(
            fs::metadata(store.dir().join("waiters")).unwrap().permissions().mode() & 0o777,
            0o700
        );
    }

    #[test]
    fn what_waits_for_a_session_is_pending_and_unread_and_addressed_to_it() {
        let scratch = TempDir::new("message-store-").unwrap();
        let store = Store::at(&scratch.path.join("m"));
        store.prepare().unwrap();
        let mut notified = message("m-1-00000001", "2026-11-02T00:00:01.000Z");
        notified.state = State::Notified {
            at: "t".into(),
            via: Via::Pane,
        };
        let mut read = message("m-2-00000002", "2026-11-02T00:00:02.000Z");
        read.read_at = Some("t".into());
        let mut elsewhere = message("m-3-00000003", "2026-11-02T00:00:03.000Z");
        elsewhere.to = "claude-c".into();
        for each in [
            &notified,
            &read,
            &elsewhere,
            &message("m-5-00000005", "2026-11-02T00:00:05.000Z"),
            &message("m-4-00000004", "2026-11-02T00:00:04.000Z"),
        ] {
            store.write(each).unwrap();
        }
        let ids: Vec<String> = store.pending_for("claude-b").into_iter().map(|m| m.id).collect();
        assert_eq!(ids, ["m-4-00000004", "m-5-00000005"]);
        assert!(store.pending_for("claude-zzz").is_empty());
    }

    #[test]
    fn a_store_directory_that_is_open_to_others_is_not_read() {
        let scratch = TempDir::new("message-store-").unwrap();
        let store = Store::at(&scratch.path.join("m"));
        store.prepare().unwrap();
        store.write(&message("m-1-00000001", "t")).unwrap();
        assert_eq!(store.all().len(), 1);
        fs::set_permissions(store.dir(), fs::Permissions::from_mode(0o755)).unwrap();
        assert!(store.all().is_empty() && store.read("m-1-00000001").is_none());
        assert!(store.prepare().is_err());
    }

    #[test]
    fn prune_removes_only_old_messages_and_old_leftovers() {
        let scratch = TempDir::new("message-store-").unwrap();
        let store = Store::at(&scratch.path.join("m"));
        store.prepare().unwrap();
        store.write(&message("m-1-00000001", "t")).unwrap();
        store.write(&message("m-2-00000002", "t")).unwrap();
        fs::write(store.dir().join(".m-3-00000003.json.tmp9"), "x").unwrap();
        fs::write(store.dir().join("messages.jsonl"), "{}\n").unwrap();
        let age = |name: &str, days: u64| {
            let file = fs::File::open(store.dir().join(name)).unwrap();
            file.set_modified(SystemTime::now() - Duration::from_hours(days * 24) + Duration::from_mins(1))
                .unwrap();
        };
        age("m-1-00000001.json", 15);
        age(".m-3-00000003.json.tmp9", 2);
        age("messages.jsonl", 90);
        // keep 14 days: the 15-day-old message and the 2-day-old leftover go; the fresh message and the log stay.
        assert_eq!(store.prune(14), 2);
        let ids: Vec<String> = store.all().into_iter().map(|m| m.id).collect();
        assert_eq!(ids, ["m-2-00000002"]);
        assert!(store.dir().join("messages.jsonl").exists());
        // A message 15 days old stays when 30 days are kept.
        age("m-2-00000002.json", 15);
        assert_eq!(store.prune(30), 0);
    }
}
