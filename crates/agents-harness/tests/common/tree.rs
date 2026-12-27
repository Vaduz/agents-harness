//! The state of a whole clone, to see that a run wrote nothing.

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// One entry of the clone (kind, mode, content or link target).
#[derive(PartialEq, Debug)]
pub enum Entry {
    Link(PathBuf),
    File(u32, Vec<u8>),
    Dir(u32),
}

/// The kind, mode, and content or link target of the whole clone (including inside `.git`), by path relative to `tree`.
pub fn snapshot(tree: &Path) -> BTreeMap<String, Entry> {
    let mut out = BTreeMap::new();
    let mut stack = vec![tree.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).expect("cannot read the clone") {
            let path = entry.expect("entry").path();
            let rel = path.strip_prefix(tree).unwrap().display().to_string();
            let meta = fs::symlink_metadata(&path).expect("entry type");
            let mode = meta.permissions().mode();
            if meta.file_type().is_symlink() {
                out.insert(rel, Entry::Link(fs::read_link(&path).expect("link target")));
            } else if meta.is_dir() {
                out.insert(rel, Entry::Dir(mode));
                stack.push(path);
            } else {
                out.insert(rel, Entry::File(mode, fs::read(&path).expect("content")));
            }
        }
    }
    out
}
