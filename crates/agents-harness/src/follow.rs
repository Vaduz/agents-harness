//! Reading a file that only grows (a log of lines) without reading it again from its start, and without keeping its lines: the watch keeps a state built from the lines (what `fold` of the log gives) and, at each look, applies
//! only the lines that were appended.
//!
//! A look is one `stat`. The file is taken to be the same one if its device and inode are the same and it has not become smaller than the offset; then the bytes after the offset are read, up to the last line end (a line that
//! is still being written waits for its end). A file that was replaced (another inode), made smaller than the offset, or removed is read again from its start. Not seen: a rewrite in place that leaves the file at least as long
//! as the offset, and a file deleted and made again that reuses the inode and is at least as long; nothing in the harness does either to these logs, so they take a manual edit. A file whose bytes are not UTF-8 gives the empty
//! state, the same as `read_to_string` of the whole file, which fails for it, and keeps it only while the file stays as it was: any change of its `Stamp`, or a file too new for the `Stamp` to be trusted (a cut back to a shorter length, a repair in place, another append) makes the next look read it again from its start. Nothing is created. What is kept does not grow with the file: it is the state, not the lines.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::time::SystemTime;

use crate::stamp::Stamp;

/// The state of one file that only grows, kept between looks.
pub struct Follow<S> {
    file: Option<(u64, u64)>,
    offset: u64,
    state: S,
    /// Set when the text read was not UTF-8: the `Stamp` the file had then and when it was read.
    broken: Option<(Stamp, SystemTime)>,
    /// How many bytes this follower has read, for the tests that say a look does not read the whole file.
    #[cfg(test)]
    pub read_bytes: u64,
}

impl<S: Default> Default for Follow<S> {
    fn default() -> Self {
        Follow {
            file: None,
            offset: 0,
            state: S::default(),
            broken: None,
            #[cfg(test)]
            read_bytes: 0,
        }
    }
}

impl<S: Default> Follow<S> {
    fn reset(&mut self) -> bool {
        let had = self.file.is_some() || self.offset > 0 || self.broken.is_some();
        self.file = None;
        self.offset = 0;
        self.state = S::default();
        self.broken = None;
        had
    }

    /// Looks at `path` and brings the state up to date: `apply` is given a text of whole lines that were appended. Returns the state and whether it may have changed in this look. A file that cannot be opened gives the
    /// empty state.
    pub fn refresh(&mut self, path: &Path, apply: impl Fn(&mut S, &str)) -> (&S, bool) {
        let Ok(mut file) = File::open(path) else {
            let changed = self.reset();
            return (&self.state, changed);
        };
        let Ok(meta) = file.metadata() else {
            return (&self.state, false);
        };
        let id = (meta.dev(), meta.ino());
        let mut changed = false;
        let stamp = Stamp::of(&meta);
        if self.file != Some(id)
            || meta.len() < self.offset
            || self
                .broken
                .is_some_and(|(then, read_at)| !then.unchanged(read_at, &stamp))
        {
            changed = self.reset();
            self.file = Some(id);
        }
        if meta.len() > self.offset && self.broken.is_none() {
            if file.seek(SeekFrom::Start(self.offset)).is_err() {
                return (&self.state, changed);
            }
            let mut bytes = Vec::new();
            let Ok(count) = file.take(meta.len() - self.offset).read_to_end(&mut bytes) else {
                return (&self.state, changed);
            };
            #[cfg(test)]
            {
                self.read_bytes += count as u64;
            }
            // Only up to the last line end: the rest is a line that is being written (or was never ended).
            let whole = bytes[..count]
                .iter()
                .rposition(|byte| *byte == b'\n')
                .map_or(0, |end| end + 1);
            if whole > 0 {
                bytes.truncate(whole);
                if let Ok(text) = String::from_utf8(bytes) {
                    apply(&mut self.state, &text);
                    self.offset += whole as u64;
                } else {
                    self.state = S::default();
                    self.broken = Some((stamp, SystemTime::now()));
                }
                changed = true;
            }
        }
        (&self.state, changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;
    use std::io::Write;

    fn add(state: &mut Vec<String>, text: &str) {
        state.extend(text.lines().filter(|line| !line.trim().is_empty()).map(str::to_string));
    }

    fn append(path: &Path, text: &[u8]) {
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .unwrap();
        file.write_all(text).unwrap();
    }

    #[test]
    fn a_look_that_finds_nothing_new_reads_nothing_however_large_the_file_is() {
        let dir = TempDir::new("follow-").unwrap();
        let path = dir.path.join("log");
        let mut follow: Follow<Vec<String>> = Follow::default();
        for size in [10, 10_000] {
            let _ = std::fs::remove_file(&path);
            follow = Follow::default();
            append(&path, "line\n".repeat(size).as_bytes());
            assert_eq!(follow.refresh(&path, add).0.len(), size);
            let first = follow.read_bytes;
            for _ in 0..5 {
                let (state, changed) = follow.refresh(&path, add);
                assert_eq!(state.len(), size);
                assert!(!changed);
            }
            assert_eq!(follow.read_bytes, first, "{size}");
        }
        // Passing example: an append is read alone.
        let before = follow.read_bytes;
        append(&path, b"new\n");
        let (state, changed) = follow.refresh(&path, add);
        assert!(changed && state.len() == 10_001 && state[10_000] == "new");
        assert_eq!(follow.read_bytes - before, 4);
    }

    #[test]
    fn a_line_still_being_written_waits_for_its_end() {
        let dir = TempDir::new("follow-").unwrap();
        let path = dir.path.join("log");
        let mut follow: Follow<Vec<String>> = Follow::default();
        append(&path, b"a\nhalf");
        assert_eq!(*follow.refresh(&path, add).0, ["a"]);
        append(&path, b" done\n");
        assert_eq!(*follow.refresh(&path, add).0, ["a", "half done"]);
    }

    #[test]
    fn a_file_that_was_made_smaller_replaced_or_removed_is_read_again_from_its_start() {
        let dir = TempDir::new("follow-").unwrap();
        let path = dir.path.join("log");
        let mut follow: Follow<Vec<String>> = Follow::default();
        append(&path, b"one\ntwo\nthree\n");
        assert_eq!(follow.refresh(&path, add).0.len(), 3);
        // Smaller.
        std::fs::write(&path, "x\n").unwrap();
        assert_eq!(*follow.refresh(&path, add).0, ["x"]);
        // Replaced by a longer file (another inode).
        let other = dir.path.join("other");
        std::fs::write(&other, "a\nb\nc\nd\n").unwrap();
        std::fs::rename(&other, &path).unwrap();
        let (state, changed) = follow.refresh(&path, add);
        assert!(changed);
        assert_eq!(*state, ["a", "b", "c", "d"]);
        // Removed.
        std::fs::remove_file(&path).unwrap();
        let (state, changed) = follow.refresh(&path, add);
        assert!(changed && state.is_empty());
        assert!(!follow.refresh(&path, add).1);
    }

    #[test]
    fn a_file_with_bytes_that_are_not_utf8_gives_the_empty_state_as_a_whole_read_does() {
        let dir = TempDir::new("follow-").unwrap();
        let path = dir.path.join("log");
        let mut follow: Follow<Vec<String>> = Follow::default();
        append(&path, b"a\n");
        assert_eq!(*follow.refresh(&path, add).0, ["a"]);
        // The whole file now fails `read_to_string`, so the state is empty while the file stays as it is.
        append(&path, b"\xff\xfe\n");
        assert!(follow.refresh(&path, add).0.is_empty());
        assert!(follow.refresh(&path, add).0.is_empty());
        assert!(std::fs::read_to_string(&path).is_err());
        // A: the bad line is cut off again, back to the length the file had at the offset.
        std::fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(2)
            .unwrap();
        assert_eq!(*follow.refresh(&path, add).0, ["a"]);
        // B: a watch that starts on a file that already has bad bytes, and the file is repaired in place (a longer one, then the same length).
        let other = dir.path.join("other");
        std::fs::write(&other, b"a\n\xff\n").unwrap();
        let mut fresh: Follow<Vec<String>> = Follow::default();
        assert!(fresh.refresh(&other, add).0.is_empty());
        std::fs::write(&other, "a\nb\nc\n").unwrap();
        assert_eq!(*fresh.refresh(&other, add).0, ["a", "b", "c"]);
        let mut same: Follow<Vec<String>> = Follow::default();
        std::fs::write(&other, b"a\n\xff\n").unwrap();
        assert!(same.refresh(&other, add).0.is_empty());
        let before = std::fs::metadata(&other).unwrap().modified().unwrap();
        std::fs::write(&other, "a\nb\n").unwrap();
        std::fs::File::options()
            .write(true)
            .open(&other)
            .unwrap()
            .set_modified(before)
            .unwrap();
        assert_eq!(*same.refresh(&other, add).0, ["a", "b"]);
    }
}
