//! The built binary as the decision tables place it: as a hard link (`link_built`), and the check that nothing changed it
//! through one.

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::sync::OnceLock;

use super::{bin, copy_exec};

/// What an operation on a file itself (not on a directory entry) changes and a build or a launch would see: the content
/// (length and modification time), the mode and the owner. The change time is left out, because making and removing a
/// link changes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InodeState {
    inode: u64,
    len: u64,
    modified: (i64, i64),
    mode: u32,
    owner: (u32, u32),
}

impl InodeState {
    /// None when there is no file at `path`.
    pub fn of(path: &Path) -> Option<InodeState> {
        let meta = fs::metadata(path).ok()?;
        Some(InodeState {
            inode: meta.ino(),
            len: meta.len(),
            modified: (meta.mtime(), meta.mtime_nsec()),
            mode: meta.mode(),
            owner: (meta.uid(), meta.gid()),
        })
    }

    /// Whether the file that had this state was changed where it is. Another inode is another file (cargo built it again),
    /// not a change through a link.
    pub fn changed_in_place(&self, now: &InodeState) -> bool {
        self.inode == now.inode && self != now
    }
}

static BEFORE: OnceLock<InodeState> = OnceLock::new();

/// Keeps the state of the built binary. Call it before the first link to it (hard or symbolic) is made in this process;
/// later calls change nothing.
pub fn remember_built() {
    if let Some(state) = InodeState::of(&bin()) {
        let _ = BEFORE.set(state);
    }
}

/// How the built binary differs from what `remember_built` kept, or None (also when no link was made).
pub fn built_changed() -> Option<String> {
    let before = BEFORE.get()?;
    let now = InodeState::of(&bin())?;
    before.changed_in_place(&now).then(|| format!("{before:?} -> {now:?}"))
}

/// Places the built binary at `to` without writing its content where the file system allows it: `to` becomes a hard link to
/// the binary cargo built. Where no link can be made (`to` is on another file system) it is copied (`copy_exec`).
///
/// With a link, `to` and the built binary are one file: what changes the content, the mode, the owner or a time of `to`
/// changes the built binary. So never open `to` for writing, set no mode or time on it, and replace it by removing it
/// first (`write_exec` and `copy_exec` do). `Scratch` fails the case when the built binary was changed. Making a link opens
/// nothing for writing, so the ETXTBSY that `copy_exec` avoids does not arise. A link has its own path, so `current_exe`
/// in what is started from `to` gives `to`, as with a copy.
pub fn link_built(to: &Path) {
    remember_built();
    fs::create_dir_all(to.parent().expect("parent")).expect("parent directory");
    if fs::symlink_metadata(to).is_ok() {
        fs::remove_file(to).expect("cannot remove the existing file");
    }
    if fs::hard_link(bin(), to).is_err() {
        copy_exec(&bin(), to);
    }
}
