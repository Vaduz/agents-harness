//! The note a detached server leaves behind, so the next watch can find it.
//!
//! A detached server outlives the watch that started it. The only thing connecting the two is this file, and the only question it has to answer is *is the process it names still the process I
//! started*, because a pid on its own cannot answer that: pids are reused, and the one in a file written three days ago may belong to somebody's editor now. So the file records more than the pid:
//!
//! - `script` is checked against the command line, because a pid that is not running what we started is not ours however alive it is.
//! - `startTicks` is the `starttime` from `/proc/<pid>/stat`, which **changes when a pid is reused** and is the only field that closes that hole outright. It is Linux-only, and null elsewhere;
//!   there the two checks above are what there is.
//!
//! **A file that cannot be read or parsed is treated as no file at all.** It is a hint about the world, not a record to be trusted: acting on half of one would mean signalling a pid nobody vouched for.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

/// What a note holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PidFile {
    pub pid: u32,
    /// The npm script the process was started with, for matching its command line.
    pub script: String,
    /// When it was started, in epoch milliseconds. Shown, not checked. 0 when unknown.
    pub started_at_ms: i64,
    /// `/proc/<pid>/stat` field 22 as it was at the start, or None off Linux.
    pub start_ticks: Option<String>,
}

/// Where one server's note lives. They are gathered under `servers/` so a person looking at a log directory can tell the watcher's bookkeeping from the servers' own output.
pub fn path_for(log_dir: &Path, id: &str) -> PathBuf {
    log_dir.join("servers").join(format!("{id}.pid"))
}

/// The note, or None when there is none worth trusting.
pub fn read(file: &Path) -> Option<PidFile> {
    let parsed: Value = serde_json::from_str(&fs::read_to_string(file).ok()?).ok()?;
    let shape = parsed.as_object()?;
    let pid = u32::try_from(shape.get("pid")?.as_u64()?).ok().filter(|pid| *pid > 0)?;
    Some(PidFile {
        pid,
        script: shape.get("script")?.as_str()?.to_string(),
        started_at_ms: shape.get("startedAt").and_then(Value::as_i64).unwrap_or(0),
        start_ticks: shape.get("startTicks").and_then(Value::as_str).map(str::to_string),
    })
}

/// Leaves the note. Failing to write it is **not** fatal: the server is running either way, and what is lost is only the next watch's chance to adopt it rather than find the port taken.
pub fn write(file: &Path, note: &PidFile) -> bool {
    let ticks = note
        .start_ticks
        .as_ref()
        .map_or("null".to_string(), |ticks| Value::String(ticks.clone()).to_string());
    let text = format!(
        "{{\n  \"pid\": {},\n  \"script\": {},\n  \"startedAt\": {},\n  \"startTicks\": {}\n}}\n",
        note.pid,
        Value::String(note.script.clone()),
        note.started_at_ms,
        ticks
    );
    if let Some(parent) = file.parent()
        && fs::create_dir_all(parent).is_err()
    {
        return false;
    }
    fs::write(file, text).is_ok()
}

/// Takes the note away. A file that was already gone is the ordinary case.
pub fn remove(file: &Path) {
    let _ = fs::remove_file(file);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;

    fn note() -> PidFile {
        PidFile {
            pid: 4242,
            script: "start".to_string(),
            started_at_ms: 1_787_000_000_000,
            start_ticks: Some("123456".to_string()),
        }
    }

    #[test]
    fn a_note_round_trips_in_next_watchs_key_order() {
        let dir = TempDir::new("watch-pid-").expect("tempdir");
        let file = path_for(&dir.path, "web");
        assert_eq!(file, dir.path.join("servers/web.pid"));
        assert!(write(&file, &note()));
        assert_eq!(read(&file), Some(note()));
        let text = fs::read_to_string(&file).unwrap();
        assert!(
            text.starts_with("{\n  \"pid\": 4242,\n  \"script\": \"start\",\n  \"startedAt\": "),
            "{text}"
        );
        assert!(text.ends_with("\"startTicks\": \"123456\"\n}\n"), "{text}");
        // Off Linux the ticks are null and read back as none.
        let bare = PidFile {
            start_ticks: None,
            ..note()
        };
        assert!(write(&file, &bare));
        assert_eq!(read(&file), Some(bare));
        remove(&file);
        assert_eq!(read(&file), None);
    }

    #[test]
    fn a_note_that_cannot_be_trusted_is_no_note() {
        let dir = TempDir::new("watch-pid-").expect("tempdir");
        let file = dir.path.join("bad.pid");
        // Failing examples: not JSON, not an object, no pid, a zero or negative or non-integer pid, no script, and a script that is not a string.
        for body in [
            "not json",
            "[1,2]",
            "{\"script\":\"start\"}",
            "{\"pid\":0,\"script\":\"start\"}",
            "{\"pid\":-3,\"script\":\"start\"}",
            "{\"pid\":1.5,\"script\":\"start\"}",
            "{\"pid\":7}",
            "{\"pid\":7,\"script\":5}",
        ] {
            fs::write(&file, body).unwrap();
            assert_eq!(read(&file), None, "{body}");
        }
        // Passing example: a note with only the required fields, the others defaulted.
        fs::write(&file, "{\"pid\":7,\"script\":\"start\"}").unwrap();
        assert_eq!(
            read(&file),
            Some(PidFile {
                pid: 7,
                script: "start".to_string(),
                started_at_ms: 0,
                start_ticks: None
            })
        );
        assert_eq!(read(&dir.path.join("missing.pid")), None);
        assert!(!write(&dir.path.join("bad.pid/inside/x.pid"), &note()));
    }
}
