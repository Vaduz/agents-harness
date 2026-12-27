//! Reading and appending a kept session's file. A reader never creates anything (a search must work where nothing can be written); the files are made with mode 0600 (→ docs/decisions/recall.md#発言の保管は-clone-の外にセッションごとの追記だけのファイルで持つ).

use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use crate::recall::core::find::fold;
use crate::recall::core::item::{Head, Item, Line, Mark, parse_line};
use crate::recall::core::plan::is_session_file;

/// How much of the end of a file is looked at first for the last mark. A mark is the last line of a batch, so it is almost always in it.
const TAIL: u64 = 256 * 1024;

/// A kept session's file: its name, its path and the time of its last write in epoch milliseconds.
#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub written_ms: i64,
}

/// The session files in a repository's directory, oldest write first. A name that is not a session's is not listed.
pub fn entries(repo_dir: &Path) -> Vec<Entry> {
    let mut found: Vec<Entry> = fs::read_dir(repo_dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().to_string();
            if !is_session_file(&name) {
                return None;
            }
            let meta = entry.metadata().ok()?;
            if !meta.is_file() {
                return None;
            }
            let written = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
            Some(Entry {
                name,
                path: entry.path(),
                written_ms: i64::try_from(written.as_millis()).unwrap_or(i64::MAX),
            })
        })
        .collect();
    found.sort_by(|a, b| (a.written_ms, &a.name).cmp(&(b.written_ms, &b.name)));
    found
}

/// Every line of a file that can be read; the lines that cannot are skipped.
pub fn lines(path: &Path) -> Vec<Line> {
    fs::read(path).map_or_default(|bytes| String::from_utf8_lossy(&bytes).lines().filter_map(parse_line).collect())
}

/// The items of a file; with `words` (see `prefilter_terms`) only those whose line holds every word are read as JSON, the others are skipped without being parsed.
pub fn items(path: &Path, words: &[String]) -> Vec<Item> {
    let Ok(bytes) = fs::read(path) else {
        return Vec::new();
    };
    String::from_utf8_lossy(&bytes)
        .lines()
        .filter(|line| line.contains("\"k\":\"say\""))
        .filter(|line| {
            words.is_empty() || {
                let folded = fold(line);
                words.iter().all(|word| folded.contains(word.as_str()))
            }
        })
        .filter_map(|line| {
            if let Some(Line::Say(item)) = parse_line(line) {
                Some(item)
            } else {
                None
            }
        })
        .collect()
}

/// The head of a file: its first line, when that is a head.
pub fn head_of(path: &Path) -> Option<Head> {
    let mut file = File::open(path).ok()?;
    let mut buffer = Vec::new();
    // A head is a short line; a first line that is longer than this is not one.
    Read::take(&mut file, 64 * 1024).read_to_end(&mut buffer).ok()?;
    let first = buffer.split(|byte| *byte == b'\n').next()?;
    match parse_line(&String::from_utf8_lossy(first))? {
        Line::Head(head) => Some(head),
        _ => None,
    }
}

/// The last mark of a file: from its end first, and from the whole file when the end has none.
pub fn last_mark(path: &Path) -> Option<Mark> {
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let from = len.saturating_sub(TAIL);
    file.seek(SeekFrom::Start(from)).ok()?;
    let mut tail = Vec::new();
    file.read_to_end(&mut tail).ok()?;
    let marks = |bytes: &[u8]| {
        String::from_utf8_lossy(bytes)
            .lines()
            .filter_map(parse_line)
            .filter_map(|line| if let Line::Mark(mark) = line { Some(mark) } else { None })
            .next_back()
    };
    marks(&tail).or_else(|| {
        if from == 0 {
            return None;
        }
        marks(&fs::read(path).ok()?)
    })
}

/// The keys of the items the file keeps.
pub fn keys_of(path: &Path) -> HashSet<String> {
    lines(path)
        .into_iter()
        .filter_map(|line| {
            if let Line::Say(item) = line {
                Some(item.key)
            } else {
                None
            }
        })
        .collect()
}

/// Appends `text` (whole lines) to the file in one write, making the file with mode 0600 when it is missing.
pub fn append(path: &Path, text: &str) -> Result<(), String> {
    OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(path)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .map_err(|err| {
            crate::msg!(
                "recall.write_failed",
                "{path} に書けない: {err}",
                path = path.display(),
                err = err
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recall::core::item::{Item, Who};
    use crate::tempdir::TempDir;
    use std::os::unix::fs::PermissionsExt;

    fn say(key: &str) -> String {
        format!("{}\n", Item::new("t", Who::User, "x", key.into(), None).to_line())
    }

    fn mark(off: u64) -> String {
        format!(
            "{}\n",
            Mark {
                off,
                size: off,
                at: 1,
                ex: 1
            }
            .to_line()
        )
    }

    #[test]
    fn the_last_mark_is_found_at_the_end_and_a_file_made_by_append_is_private() {
        let scratch = TempDir::new("agents-harness-recall-store-").unwrap();
        let file = scratch.path.join("claude-aaaa.jsonl");
        append(&file, &format!("{}{}{}{}", say("a"), mark(10), say("b"), mark(20))).unwrap();
        assert_eq!(last_mark(&file).map(|mark| mark.off), Some(20));
        assert_eq!(keys_of(&file), HashSet::from(["a".to_string(), "b".to_string()]));
        assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        // Failing: a file with no mark, and one that is missing.
        let bare = scratch.path.join("claude-bbbb.jsonl");
        append(&bare, &say("a")).unwrap();
        assert_eq!(last_mark(&bare), None);
        assert_eq!(last_mark(&scratch.path.join("claude-cccc.jsonl")), None);
    }

    #[test]
    fn the_items_of_a_file_can_be_read_with_only_the_lines_that_hold_the_words() {
        let scratch = TempDir::new("agents-harness-recall-store-").unwrap();
        let file = scratch.path.join("claude-aaaa.jsonl");
        let item = |key: &str, text: &str| format!("{}\n", Item::new("t", Who::User, text, key.into(), None).to_line());
        append(
            &file,
            &format!(
                "{}{}{}{}",
                item("a", "保管の Hook"),
                mark(1),
                item("b", "別の話"),
                item("c", "line\nbreak 保管")
            ),
        )
        .unwrap();
        let texts = |words: &[&str]| -> Vec<String> {
            items(&file, &words.iter().map(ToString::to_string).collect::<Vec<_>>())
                .into_iter()
                .map(|item| item.text)
                .collect()
        };
        assert_eq!(texts(&[]).len(), 3);
        assert_eq!(texts(&["保管", "hook"]), ["保管の Hook"]);
        assert_eq!(texts(&["保管"]).len(), 2);
        // Failing: a line that does not hold a word is not read, and a mark line is never an item.
        assert!(texts(&["存在しない"]).is_empty());
    }

    #[test]
    fn a_mark_that_is_not_in_the_end_of_a_big_file_is_still_found() {
        let scratch = TempDir::new("agents-harness-recall-store-").unwrap();
        let file = scratch.path.join("codex-aaaa.jsonl");
        let big = Item::new("t", Who::User, &"あ".repeat(1000), "k".into(), None).to_line();
        let mut text = mark(7);
        for _ in 0..200 {
            text.push_str(&big);
            text.push('\n');
        }
        append(&file, &text).unwrap();
        assert!(fs::metadata(&file).unwrap().len() > TAIL);
        assert_eq!(last_mark(&file).map(|mark| mark.off), Some(7));
    }

    #[test]
    fn only_session_files_are_listed_and_a_directory_that_is_missing_lists_nothing() {
        let scratch = TempDir::new("agents-harness-recall-store-").unwrap();
        for name in ["claude-aaaa.jsonl", "errors.jsonl", ".sweep", "claude-aaaa.lock"] {
            fs::write(scratch.path.join(name), "").unwrap();
        }
        let names: Vec<String> = entries(&scratch.path).into_iter().map(|entry| entry.name).collect();
        assert_eq!(names, ["claude-aaaa.jsonl"]);
        assert!(entries(&scratch.path.join("none")).is_empty());
    }
}
