//! The records the host (Claude and Codex) keeps of its sessions, listed with what `harness recall import` needs of each: the session, where it worked, whether it is a subagent's, and when it was last written
//! (→ docs/decisions/recall.md#前から在る会話の記録は手で取り込む).
//!
//! Only the beginning of a record is read here (the line that says where the session worked); the rest is read by the collection.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde_json::Value;

use crate::watch::core::sessions::codex::rollout::parse_codex_session_meta;

/// The most bytes read from the start of a record to find where the session worked.
const HEAD_CAP: u64 = 4 * 1024 * 1024;

/// One record of the host.
#[derive(Debug, PartialEq, Eq)]
pub struct Found {
    pub session_id: String,
    pub path: PathBuf,
    /// Where the session worked, as the record says; None when the record does not say (or cannot be read).
    pub cwd: Option<String>,
    pub subagent: bool,
    /// When the record was last written, in epoch milliseconds.
    pub written_ms: i64,
}

fn subdirs(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir).map_or_default(|entries| {
        entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect()
    })
}

fn written_ms(path: &Path) -> i64 {
    fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |since| i64::try_from(since.as_millis()).unwrap_or(i64::MAX))
}

/// The start of a file: its first `HEAD_CAP` bytes, as text up to the last whole line.
fn start_of(path: &Path) -> Option<String> {
    let mut bytes = Vec::new();
    File::open(path).ok()?.take(HEAD_CAP).read_to_end(&mut bytes).ok()?;
    let whole = crate::recall::core::plan::complete_len(&bytes);
    Some(String::from_utf8_lossy(&bytes[..whole]).to_string())
}

/// The records of Claude: `projects/<directory>/<session>.jsonl`. A subagent's record is deeper (`<session>/subagents/…`) and is not listed. The directory name is not read (it is the working directory with
/// its separators replaced, which cannot be taken back); the record says where the session worked, in the first line that has a `cwd`.
pub fn claude(projects: &Path) -> Vec<Found> {
    let mut found = Vec::new();
    for dir in subdirs(projects) {
        for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            let Some(id) = path
                .file_name()
                .and_then(|name| name.to_str())
                .and_then(|name| name.strip_suffix(".jsonl"))
            else {
                continue;
            };
            if !path.is_file() {
                continue;
            }
            let cwd = start_of(&path).and_then(|text| {
                text.lines()
                    .filter(|line| line.contains("\"cwd\":\""))
                    .find_map(|line| {
                        serde_json::from_str::<Value>(line)
                            .ok()?
                            .get("cwd")?
                            .as_str()
                            .map(str::to_string)
                    })
            });
            found.push(Found {
                session_id: id.to_string(),
                written_ms: written_ms(&path),
                path,
                cwd,
                subagent: false,
            });
        }
    }
    found.sort_by(|a, b| a.path.cmp(&b.path));
    found
}

/// The records of Codex: `sessions/<YYYY>/<MM>/<DD>/rollout-<time>-<id>.jsonl`. The first line (`session_meta`) says the session's id, where it worked, and whether it is a subagent's.
pub fn codex(sessions: &Path) -> Vec<Found> {
    let mut found = Vec::new();
    for year in subdirs(sessions) {
        for month in subdirs(&year) {
            for day in subdirs(&month) {
                for entry in fs::read_dir(&day).into_iter().flatten().flatten() {
                    let path = entry.path();
                    let name = entry.file_name().to_string_lossy().to_string();
                    if !(name.starts_with("rollout-") && name.ends_with(".jsonl") && path.is_file()) {
                        continue;
                    }
                    let Some(meta) = start_of(&path)
                        .and_then(|text| text.lines().next().map(str::to_string))
                        .and_then(|line| parse_codex_session_meta(&line))
                    else {
                        continue;
                    };
                    found.push(Found {
                        session_id: meta.thread_id,
                        cwd: Some(meta.cwd).filter(|cwd| !cwd.is_empty()),
                        subagent: meta.subagent,
                        written_ms: written_ms(&path),
                        path,
                    });
                }
            }
        }
    }
    found.sort_by(|a, b| a.path.cmp(&b.path));
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;

    fn write(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    #[test]
    fn claude_gives_the_session_and_where_it_worked_and_not_a_subagents_record() {
        let scratch = TempDir::new("agents-harness-hosts-").unwrap();
        let projects = scratch.path.join("projects");
        write(
            &projects.join("-w-repo/aaaa-1111.jsonl"),
            "{\"type\":\"file-history-snapshot\"}\n{\"type\":\"user\",\"cwd\":\"/w/repo/src\",\"uuid\":\"u\"}\n",
        );
        // No line says where: the cwd is None. A subagent's record is deeper. A file that is not a record is not listed.
        write(
            &projects.join("-w-repo/bbbb-2222.jsonl"),
            "{\"type\":\"last-prompt\"}\n",
        );
        write(
            &projects.join("-w-repo/aaaa-1111/subagents/agent-x.jsonl"),
            "{\"cwd\":\"/w/repo\"}\n",
        );
        write(&projects.join("-w-repo/notes.txt"), "x");
        let found = claude(&projects);
        let seen: Vec<(&str, Option<&str>)> = found
            .iter()
            .map(|found| (found.session_id.as_str(), found.cwd.as_deref()))
            .collect();
        assert_eq!(seen, [("aaaa-1111", Some("/w/repo/src")), ("bbbb-2222", None)]);
        assert!(found.iter().all(|found| !found.subagent && found.written_ms > 0));
    }

    #[test]
    fn codex_gives_the_id_and_the_working_directory_of_the_first_line_and_tells_a_subagent() {
        let scratch = TempDir::new("agents-harness-hosts-").unwrap();
        let sessions = scratch.path.join("sessions");
        write(
            &sessions.join("2026/11/10/rollout-2026-11-10T01-00-00-0a1b.jsonl"),
            "{\"type\":\"session_meta\",\"payload\":{\"id\":\"0a1b\",\"cwd\":\"/w/repo\"}}\n",
        );
        write(
            &sessions.join("2026/11/10/rollout-2026-11-10T02-00-00-0a1c.jsonl"),
            "{\"type\":\"session_meta\",\"payload\":{\"id\":\"0a1c\",\"cwd\":\"/w/repo\",\"parent_thread_id\":\"0a1b\"}}\n",
        );
        // Neither: no id in the first line, and a file whose name is not a rollout's.
        write(&sessions.join("2026/11/10/rollout-x.jsonl"), "not json\n");
        write(&sessions.join("2026/11/10/other.jsonl"), "{}\n");
        let found = codex(&sessions);
        let seen: Vec<(&str, Option<&str>, bool)> = found
            .iter()
            .map(|found| (found.session_id.as_str(), found.cwd.as_deref(), found.subagent))
            .collect();
        assert_eq!(
            seen,
            [("0a1b", Some("/w/repo"), false), ("0a1c", Some("/w/repo"), true)]
        );
    }

    #[test]
    fn codex_reads_the_first_line_as_the_one_reader_does() {
        // The rows where `recall` used to read the line its own way and now answers as `watch` does. Listed: a record with only `session_id`, one whose `cwd` is empty (none), a subagent told by `source.subagent` alone or
        // by `thread_source` alone. Not listed: a first line that is not a `session_meta`, though its payload has an `id`.
        let scratch = TempDir::new("agents-harness-hosts-").unwrap();
        let sessions = scratch.path.join("sessions");
        let day = sessions.join("2026/11/10");
        write(
            &day.join("rollout-2026-11-10T01-00-00-s1.jsonl"),
            "{\"type\":\"session_meta\",\"payload\":{\"session_id\":\"s1\",\"cwd\":\"/w\"}}\n",
        );
        write(
            &day.join("rollout-2026-11-10T02-00-00-s2.jsonl"),
            "{\"type\":\"session_meta\",\"payload\":{\"id\":\"s2\",\"cwd\":\"\"}}\n",
        );
        write(
            &day.join("rollout-2026-11-10T03-00-00-s3.jsonl"),
            "{\"type\":\"session_meta\",\"payload\":{\"id\":\"s3\",\"source\":{\"subagent\":{}}}}\n",
        );
        write(
            &day.join("rollout-2026-11-10T04-00-00-s4.jsonl"),
            "{\"type\":\"session_meta\",\"payload\":{\"id\":\"s4\",\"thread_source\":\"subagent\"}}\n",
        );
        write(
            &day.join("rollout-2026-11-10T05-00-00-s5.jsonl"),
            "{\"type\":\"event_msg\",\"payload\":{\"id\":\"s5\",\"cwd\":\"/w\"}}\n",
        );
        let seen: Vec<(String, Option<String>, bool)> = codex(&sessions)
            .into_iter()
            .map(|found| (found.session_id, found.cwd, found.subagent))
            .collect();
        assert_eq!(
            seen,
            [
                ("s1".to_string(), Some("/w".to_string()), false),
                ("s2".to_string(), None, false),
                ("s3".to_string(), None, true),
                ("s4".to_string(), None, true),
            ]
        );
    }
}
