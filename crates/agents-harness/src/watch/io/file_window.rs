//! Reads only the head and the tail of a file that is being appended to.
//!
//! The watcher looks at agent transcripts every second, and one of them can pass 1.7 MB. Reading them whole would make the watcher heavy. All that is wanted is what was asked first (the head) and
//! how things stand now (the tail), so a fixed amount of each is read. An unreadable range comes back empty: a row can still be built without it.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::time::UNIX_EPOCH;

/// The file's size, or None when it cannot be read (not there yet, or gone).
pub fn file_size(file: &Path) -> Option<u64> {
    fs::metadata(file).ok().map(|meta| meta.len())
}

/// When it was last written (epoch milliseconds), or None when unreadable.
pub fn file_mtime_ms(file: &Path) -> Option<u128> {
    let modified = fs::metadata(file).ok()?.modified().ok()?;
    modified.duration_since(UNIX_EPOCH).ok().map(|since| since.as_millis())
}

/// `[start, start + length)` of the file, with unreadable bytes replaced.
fn read_range(file: &Path, start: u64, length: u64) -> String {
    if length == 0 {
        return String::new();
    }
    let read = || -> std::io::Result<Vec<u8>> {
        let mut handle = File::open(file)?;
        handle.seek(SeekFrom::Start(start))?;
        let mut bytes = Vec::new();
        handle.take(length).read_to_end(&mut bytes)?;
        Ok(bytes)
    };
    read().map_or_default(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// The first `bytes` of the file.
pub fn read_head(file: &Path, bytes: u64) -> String {
    match file_size(file) {
        Some(size) => read_range(file, 0, size.min(bytes)),
        None => String::new(),
    }
}

/// The last `bytes` of the file.
pub fn read_tail(file: &Path, bytes: u64) -> String {
    match file_size(file) {
        Some(size) => {
            let start = size.saturating_sub(bytes);
            read_range(file, start, size - start)
        }
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;

    #[test]
    fn the_head_and_the_tail_are_cut_from_the_right_ends() {
        let dir = TempDir::new("window").expect("a directory");
        let file = dir.path.join("log.jsonl");
        fs::write(&file, "0123456789").unwrap();
        // Passing examples: a window smaller than the file, and one larger (the whole file).
        assert_eq!(read_head(&file, 4), "0123");
        assert_eq!(read_tail(&file, 4), "6789");
        assert_eq!(read_head(&file, 99), "0123456789");
        assert_eq!(read_tail(&file, 99), "0123456789");
        assert_eq!(file_size(&file), Some(10));
        assert!(file_mtime_ms(&file).is_some());
        // Failing examples: a file that is not there comes back empty, never an error.
        let missing = dir.path.join("none");
        assert_eq!(
            (read_head(&missing, 4), read_tail(&missing, 4), file_size(&missing)),
            (String::new(), String::new(), None)
        );
    }
}
