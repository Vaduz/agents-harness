//! How many messages wait for an addressee, counted without reading the whole store each time: the watch keeps, for each message file, what the count needs (the addressee and whether it is pending and unread), with the
//! `Stamp` of the file it read that from, and reads again only the files that changed.
//!
//! The answer is what `Store::pending_for(ident).len()` gives (the same files, the same test), as of the look: a message file is replaced as a whole (`write_private`: a temporary file, then a rename), so a changed message is a file with another inode, and `Stamp` also covers a rewrite in place (a file too new to trust is read again at the next count). A file that cannot be read is not remembered, so the next count reads it again. A store that is not private, or cannot be listed, holds nothing.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::SystemTime;

use crate::message::core::ids::is_message_id;
use crate::message::core::schema::{Message, State};
use crate::message::io::dirs::check_private;
use crate::message::io::store::Store;
use crate::stamp::Stamp;

/// What the count needs of one message: its addressee, and whether it is pending and unread.
type Waiting = Option<(String, bool)>;

/// The index of one store.
#[derive(Default)]
pub struct PendingIndex {
    files: HashMap<PathBuf, (Stamp, SystemTime, Waiting)>,
    /// How many files were read, for the tests.
    #[cfg(test)]
    pub reads: usize,
}

impl PendingIndex {
    /// The number of messages pending and unread for `ident` in `store`.
    pub fn count(&mut self, store: &Store, ident: &str) -> usize {
        let entries = match check_private(store.dir()) {
            Ok(()) => fs::read_dir(store.dir()).ok(),
            Err(_) => None,
        };
        let Some(entries) = entries else {
            self.files.clear();
            return 0;
        };
        let mut kept = HashMap::new();
        let mut count = 0;
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.strip_suffix(".json").is_some_and(is_message_id) {
                continue;
            }
            let Some(stamp) = entry.metadata().ok().map(|meta| Stamp::of(&meta)) else {
                continue;
            };
            let path = entry.path();
            let known = match self.files.remove(&path) {
                Some((known, read_at, waiting)) if known.unchanged(read_at, &stamp) => Some((known, read_at, waiting)),
                _ => {
                    #[cfg(test)]
                    {
                        self.reads += 1;
                    }
                    let read_at = SystemTime::now();
                    // A file that could not be read is not remembered, so the next count reads it again.
                    fs::read_to_string(&path)
                        .ok()
                        .map(|text| (stamp, read_at, parse(&text)))
                }
            };
            let Some((stamp, read_at, waiting)) = known else {
                continue;
            };
            if waiting.as_ref().is_some_and(|(to, pending)| *pending && to == ident) {
                count += 1;
            }
            kept.insert(path, (stamp, read_at, waiting));
        }
        self.files = kept;
        count
    }
}

/// What the count needs of the text of one file: None when it is not a message.
fn parse(text: &str) -> Waiting {
    let message: Message = Message::from_json(&serde_json::from_str::<serde_json::Value>(text).ok()?).ok()?;
    Some((
        message.to.clone(),
        message.state == State::Pending && message.read_at.is_none(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;

    fn message(id: &str, to: &str, state: State, read_at: Option<&str>) -> Message {
        Message {
            id: id.into(),
            from: "claude-a".into(),
            to: to.into(),
            body: "hello".into(),
            sent_at: "2026-12-05T00:00:00.000Z".into(),
            reply_to: None,
            state,
            read_at: read_at.map(str::to_string),
        }
    }

    fn age(path: &std::path::Path) {
        let hour_ago = SystemTime::now() - std::time::Duration::from_secs(3600);
        fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(hour_ago)
            .unwrap();
    }

    fn age_all(dir: &std::path::Path) {
        for entry in fs::read_dir(dir).unwrap().flatten() {
            if entry.path().extension().is_some_and(|ext| ext == "json") {
                age(&entry.path());
            }
        }
    }

    #[test]
    fn the_count_is_what_pending_for_gives_and_only_a_changed_file_is_read() {
        let dir = TempDir::new("pending-index-").unwrap();
        let store = Store::at(&dir.path);
        store.prepare().unwrap();
        for number in 0..300 {
            let id = format!("m-1a241ad9{number:03x}-0000000{}", number % 10);
            let to = if number % 3 == 0 { "claude-b" } else { "claude-c" };
            store.write(&message(&id, to, State::Pending, None)).unwrap();
        }
        store
            .write(&message(
                "m-1a241ad9fff-00000000",
                "claude-b",
                State::Pending,
                Some("2026-12-05T00:00:01.000Z"),
            ))
            .unwrap();
        fs::write(dir.path.join("m-1a241ad9ffe-00000000.json"), "not a message").unwrap();
        age_all(&dir.path);
        let mut index = PendingIndex::default();
        for ident in ["claude-b", "claude-c", "claude-zzz"] {
            assert_eq!(index.count(&store, ident), store.pending_for(ident).len(), "{ident}");
        }
        let first = index.reads;
        assert_eq!(first, 302);
        // Passing example: nothing changed, nothing is read.
        assert_eq!(index.count(&store, "claude-b"), 100);
        assert_eq!(index.reads, first);
        // Failing examples: a message that was read, a new one, and a removed one show on the next look.
        let mut read_one = store.pending_for("claude-b").remove(0);
        read_one.read_at = Some("2026-12-05T00:00:02.000Z".into());
        store.write(&read_one).unwrap();
        store
            .write(&message("m-1a241ada000-00000000", "claude-b", State::Pending, None))
            .unwrap();
        fs::remove_file(dir.path.join(format!("{}.json", store.pending_for("claude-b")[1].id))).unwrap();
        assert_eq!(index.count(&store, "claude-b"), store.pending_for("claude-b").len());
        assert_eq!(index.reads, first + 2);
        assert_eq!(index.count(&Store::at(&dir.path.join("none")), "claude-b"), 0);
    }

    #[test]
    fn a_message_that_could_not_be_read_is_counted_by_the_next_look() {
        use std::os::unix::fs::PermissionsExt;
        let dir = TempDir::new("pending-index-").unwrap();
        let store = Store::at(&dir.path);
        store.prepare().unwrap();
        store
            .write(&message("m-1a241ad9001-00000001", "claude-b", State::Pending, None))
            .unwrap();
        let path = dir.path.join("m-1a241ad9001-00000001.json");
        age(&path);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
        if fs::read_to_string(&path).is_ok() {
            crate::not_run::case(crate::not_run::READS_ANY_MODE, "a message that cannot be read");
            return;
        }
        let mut index = PendingIndex::default();
        // Failing example: the read fails, and the count is low for this look only.
        assert_eq!(index.count(&store, "claude-b"), 0);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(index.count(&store, "claude-b"), 1);
    }

    #[test]
    fn a_message_rewritten_in_place_with_the_same_size_inside_one_step_of_the_clock_is_not_missed() {
        let dir = TempDir::new("pending-index-").unwrap();
        let store = Store::at(&dir.path);
        store.prepare().unwrap();
        let id = "m-1a241ad9002-00000002";
        store.write(&message(id, "claude-b", State::Pending, None)).unwrap();
        let path = dir.path.join(format!("{id}.json"));
        let mut index = PendingIndex::default();
        assert_eq!(index.count(&store, "claude-b"), 1);
        let before = fs::metadata(&path).unwrap().modified().unwrap();
        // The same size and the same time: `claude-b` to `claude-c`.
        let text = fs::read_to_string(&path).unwrap().replace("claude-b", "claude-c");
        fs::write(&path, text).unwrap();
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(before)
            .unwrap();
        assert_eq!(index.count(&store, "claude-b"), 0);
        assert_eq!(index.count(&store, "claude-c"), 1);
    }
}
