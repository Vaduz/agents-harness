//! What tells that a file was not changed since the watch read it: its modification time, change time, size and inode, and whether the file was already old when it was read.
//!
//! A rewrite of the same size inside one step of the clock leaves the modification time as it was, so a file whose modification time is less than `SETTLE` before the read is not trusted: it is read again at the next look
//! (the way git treats an entry that is as new as its index). The change time cannot be set back by a program, and a rewrite by rename gives another inode, so for a file older than that, equal stamps mean an unchanged file.

use std::fs::Metadata;
use std::os::unix::fs::MetadataExt;
use std::time::{Duration, SystemTime};

/// How much older than the read the modification time must be for the stamp to be trusted.
const SETTLE: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    modified_ns: i128,
    changed_ns: i128,
    len: u64,
    inode: u64,
}

impl Stamp {
    pub fn of(meta: &Metadata) -> Stamp {
        Stamp {
            modified_ns: i128::from(meta.mtime()) * 1_000_000_000 + i128::from(meta.mtime_nsec()),
            changed_ns: i128::from(meta.ctime()) * 1_000_000_000 + i128::from(meta.ctime_nsec()),
            len: meta.len(),
            inode: meta.ino(),
        }
    }

    /// Whether a file that had stamp `self` when it was read at `read_at` is unchanged now that it has stamp `now`: the stamps are equal and the file was already `SETTLE` old when it was read.
    pub fn unchanged(&self, read_at: SystemTime, now: &Stamp) -> bool {
        let read_ns = read_at
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |after| i128::try_from(after.as_nanos()).unwrap_or(0));
        self == now && read_ns - self.modified_ns >= i128::try_from(SETTLE.as_nanos()).unwrap_or(i128::MAX)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;

    #[test]
    fn a_stamp_is_trusted_only_when_the_file_was_old_enough_when_it_was_read_and_nothing_moved() {
        let dir = TempDir::new("stamp-").unwrap();
        let path = dir.path.join("f");
        std::fs::write(&path, "abcd").unwrap();
        let written = SystemTime::now() - Duration::from_secs(3600);
        std::fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(written)
            .unwrap();
        let stamp = Stamp::of(&std::fs::metadata(&path).unwrap());
        let modified = written;
        // Failing examples: read less than two seconds after the modification time; the same instant.
        assert!(!stamp.unchanged(modified, &stamp));
        assert!(!stamp.unchanged(modified + Duration::from_millis(1_999), &stamp));
        // Passing examples: read two seconds or more after it, and later.
        assert!(stamp.unchanged(modified + SETTLE, &stamp));
        assert!(stamp.unchanged(SystemTime::now(), &stamp));
        // Failing examples: the size, the inode (a replacement) and the modification time moved.
        std::fs::write(&path, "abcde").unwrap();
        std::fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(written)
            .unwrap();
        assert!(!stamp.unchanged(SystemTime::now(), &Stamp::of(&std::fs::metadata(&path).unwrap())));
        let other = dir.path.join("g");
        std::fs::write(&other, "abcd").unwrap();
        std::fs::File::options()
            .write(true)
            .open(&other)
            .unwrap()
            .set_modified(written)
            .unwrap();
        assert!(!stamp.unchanged(SystemTime::now(), &Stamp::of(&std::fs::metadata(&other).unwrap())));
        std::fs::File::options()
            .write(true)
            .open(&other)
            .unwrap()
            .set_modified(written + Duration::from_secs(5))
            .unwrap();
        let moved = Stamp::of(&std::fs::metadata(&other).unwrap());
        assert!(!moved.unchanged(SystemTime::now(), &Stamp::of(&std::fs::metadata(&path).unwrap())));
    }
}
