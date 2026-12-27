//! The outbox: what `harness message send` leaves when it runs inside Codex's sandbox, where tmux and the processes cannot be reached and only the temporary directory can be written
//! (→ docs/decisions/message.md#codex-の-sandbox-の中の-send-は送り箱に書いて-hook-が届ける).
//!
//! One entry is a message file (`<id>.json`, the shape of `core::schema`) in `<outbox>/<sender>/`, with `to` holding the text of `--to` as typed, because a name cannot be resolved without the processes.
//! Whoever delivers the entries from outside the sandbox resolves `to` then. The three directories on the way (`agents-harness-<uid>`, `outbox` and the sender's) are each checked to be this user's and private,
//! since the temporary directory is shared: another user could have made the first one before this user did.

use std::path::{Path, PathBuf};

use super::dirs::{check_private, ensure_private};
use super::store::write_private;
use crate::message::core::ids::{file_safe, is_message_id};
use crate::message::core::schema::Message;
use crate::msg;

/// The directory of one sender's entries.
pub fn sender_dir(outbox: &Path, sender: &str) -> PathBuf {
    outbox.join(file_safe(sender))
}

/// Writes one entry. The reason if a directory on the way is not safe to use or the write fails.
pub fn write(outbox: &Path, sender: &str, message: &Message) -> Result<PathBuf, String> {
    if !is_message_id(&message.id) {
        return Err(msg!(
            "message.id_form",
            "メッセージの id（{id}）が id の形でない",
            id = message.id
        ));
    }
    let own = sender_dir(outbox, sender);
    if let Some(root) = outbox.parent() {
        ensure_private(root)?;
    }
    ensure_private(outbox)?;
    ensure_private(&own)?;
    let path = own.join(format!("{}.json", message.id));
    write_private(&path, message.to_json().to_string().as_bytes())?;
    Ok(path)
}

/// One entry taken out of the outbox for delivery: where it was claimed to, and what was in it.
#[derive(Debug)]
pub struct Claimed {
    /// The entry's id, from its file name.
    pub id: String,
    pub path: PathBuf,
    /// The entry, or the reason it could not be read as one.
    pub entry: Result<Message, String>,
}

/// Takes every entry of `sender` out of the outbox, oldest first, and returns them. An entry is claimed by renaming its file (`<id>.json.claimed`), which only one of two hooks running at the same time can
/// do, so an entry is delivered once. Nothing is returned when a directory on the way is not this user's or is open to others: what is there could have been put there by someone else.
pub fn claim_all(outbox: &Path, sender: &str) -> Vec<Claimed> {
    let own = sender_dir(outbox, sender);
    let trusted = outbox.parent().is_none_or(|root| check_private(root).is_ok())
        && check_private(outbox).is_ok()
        && check_private(&own).is_ok();
    if !trusted {
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(&own) else {
        return Vec::new();
    };
    let mut ids: Vec<String> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().to_string();
            let id = name.strip_suffix(".json")?.to_string();
            (is_message_id(&id) && entry.file_type().is_ok_and(|kind| kind.is_file())).then_some(id)
        })
        .collect();
    ids.sort();
    let mut claimed = Vec::new();
    for id in ids {
        let from = own.join(format!("{id}.json"));
        let to = own.join(format!("{id}.json.claimed"));
        if std::fs::rename(&from, &to).is_err() {
            continue;
        }
        let entry = std::fs::read_to_string(&to)
            .map_err(|err| {
                msg!(
                    "message.outbox_read",
                    "送り箱の件 {id} を読めない: {err}",
                    id = id,
                    err = err
                )
            })
            .and_then(|text| {
                serde_json::from_str::<serde_json::Value>(&text)
                    .map_err(|err| {
                        msg!(
                            "message.outbox_json",
                            "送り箱の件 {id} が JSON として読めない: {err}",
                            id = id,
                            err = err
                        )
                    })
                    .and_then(|json| Message::from_json(&json))
            });
        claimed.push(Claimed { id, path: to, entry });
    }
    claimed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::core::schema::State;
    use crate::tempdir::TempDir;
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};

    fn entry() -> Message {
        Message {
            id: "m-1-12345678".into(),
            from: "codex-019a".into(),
            to: "organizer".into(),
            body: "完了".into(),
            sent_at: "2026-11-02T00:00:00.000Z".into(),
            reply_to: None,
            state: State::Pending,
            read_at: None,
        }
    }

    #[test]
    fn an_entry_is_written_under_the_sender_in_private_directories() {
        let scratch = TempDir::new("message-outbox-").unwrap();
        let outbox = scratch.path.join("agents-harness-1000/outbox");
        let path = write(&outbox, "codex-019a", &entry()).unwrap();
        assert_eq!(path, outbox.join("codex-019a/m-1-12345678.json"));
        for dir in [
            outbox.parent().unwrap().to_path_buf(),
            outbox.clone(),
            outbox.join("codex-019a"),
        ] {
            assert_eq!(
                fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
                0o700,
                "{dir:?}"
            );
        }
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        let back: serde_json::Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(Message::from_json(&back), Ok(entry()));
    }

    #[test]
    fn claiming_takes_each_entry_once_oldest_first_and_reports_what_cannot_be_read() {
        // Passing: two entries are returned in order and a second claim finds nothing (each is renamed away). Failing: a file that is not JSON is returned with its reason; a file whose name is not an id, and a
        // directory, are not entries; a sender whose directory is open to others gets nothing.
        let scratch = TempDir::new("message-outbox-").unwrap();
        let outbox = scratch.path.join("agents-harness-1000/outbox");
        let mut second = entry();
        second.id = "m-2-12345678".into();
        write(&outbox, "codex-019a", &second).unwrap();
        write(&outbox, "codex-019a", &entry()).unwrap();
        let own = outbox.join("codex-019a");
        fs::write(own.join("m-3-12345678.json"), "not json").unwrap();
        fs::write(own.join("notes.json"), "{}").unwrap();
        fs::create_dir(own.join("m-4-12345678.json")).unwrap();
        let got = claim_all(&outbox, "codex-019a");
        let ids: Vec<&str> = got.iter().map(|claimed| claimed.id.as_str()).collect();
        assert_eq!(ids, ["m-1-12345678", "m-2-12345678", "m-3-12345678"]);
        assert_eq!(got[0].entry.as_ref().ok(), Some(&entry()));
        assert!(got[2].entry.is_err());
        assert!(got.iter().all(|claimed| claimed.path.exists()));
        assert!(claim_all(&outbox, "codex-019a").is_empty());
        assert!(own.join("notes.json").exists());
        assert!(claim_all(&outbox, "codex-other").is_empty());
        write(&outbox, "codex-open", &entry()).unwrap();
        fs::set_permissions(outbox.join("codex-open"), fs::Permissions::from_mode(0o777)).unwrap();
        assert!(claim_all(&outbox, "codex-open").is_empty());
    }

    #[test]
    fn a_directory_someone_else_could_have_planted_is_refused() {
        // Failing: the first directory is a symbolic link, or is open to others. Passing is the test above.
        let scratch = TempDir::new("message-outbox-").unwrap();
        let real = scratch.path.join("real");
        fs::create_dir(&real).unwrap();
        symlink(&real, scratch.path.join("agents-harness-1000")).unwrap();
        assert!(write(&scratch.path.join("agents-harness-1000/outbox"), "codex-a", &entry()).is_err());
        assert!(
            fs::read_dir(&real).unwrap().next().is_none(),
            "nothing was written through the link"
        );
        let open = scratch.path.join("agents-harness-1001");
        fs::create_dir(&open).unwrap();
        fs::set_permissions(&open, fs::Permissions::from_mode(0o777)).unwrap();
        assert!(write(&open.join("outbox"), "codex-a", &entry()).is_err());
        // A sender name that tries to leave its directory is made safe, and a bad id is refused.
        let ok = TempDir::new("message-outbox-").unwrap();
        let path = write(&ok.path.join("p/outbox"), "../evil", &entry()).unwrap();
        assert!(path.starts_with(ok.path.join("p/outbox")), "{path:?}");
        let mut bad = entry();
        bad.id = "../x".into();
        assert!(write(&ok.path.join("p/outbox"), "codex-a", &bad).is_err());
    }
}
