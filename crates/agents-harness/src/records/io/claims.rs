//! The claim files, `agents-harness/repos/<key>.json`, beside the records and outside every clone. A release from before them does not look at the directory.

use std::fs;
use std::path::PathBuf;

use crate::message::core::tune::LOCK_WAIT;
use crate::message::io::dirs::{Dirs, ensure_private};
use crate::message::io::lock::{self, Lock};
use crate::message::io::store::write_private;
use crate::records::core::claim::Claim;

pub fn dir(dirs: &Dirs) -> PathBuf {
    dirs.beside("repos")
}

pub fn path(dirs: &Dirs, key: &str) -> PathBuf {
    dir(dirs).join(format!("{key}.json"))
}

/// The claim of `key`: an empty one when there is no file. Err when there is a file that is not a claim.
pub fn read(dirs: &Dirs, key: &str) -> Result<Claim, ()> {
    match fs::read_to_string(path(dirs, key)) {
        Ok(text) => Claim::parse(&text).ok_or(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Claim::default()),
        Err(_) => Err(()),
    }
}

/// Takes the lock of the claim of `key`, for a change that reads it first.
pub fn hold(dirs: &Dirs, key: &str) -> Result<Lock, String> {
    ensure_private(&dir(dirs))?;
    lock::acquire(&dir(dirs).join(format!("{key}.lock")), LOCK_WAIT)
}

/// Writes the claim of `key` whole (to a temporary file, then renamed).
pub fn write(dirs: &Dirs, key: &str, claim: &Claim) -> Result<(), String> {
    ensure_private(&dir(dirs))?;
    write_private(&path(dirs, key), claim.to_json().to_string().as_bytes())
}

/// Every claim that can be read, with its key, in the order of the keys.
pub fn all(dirs: &Dirs) -> Vec<(String, Claim)> {
    let mut found: Vec<(String, Claim)> = fs::read_dir(dir(dirs))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let key = entry.file_name().to_string_lossy().strip_suffix(".json")?.to_string();
            let claim = read(dirs, &key).ok()?;
            Some((key, claim))
        })
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}
