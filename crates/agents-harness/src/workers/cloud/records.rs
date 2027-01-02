//! The cloud Workers this machine started, one file each under `<state>/agents-harness/cloud-workers/<repo>/`. The id and the address of a session are kept only here, never in the repository.
//! Beside them, `root` remembers the Organizer's clone, as the tasks log does, and `clone-id` the id of that clone, so that the watch, which sees the whole machine, can tell whose records they are.
//! The names of the directory and of these files are `records::io::files`'s, since `harness records` moves them with the other records.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::clone_place::here_of;
use crate::message::io::dirs::{self, Dirs, ensure_private};
use crate::message::io::store::write_private;
use crate::msg;
use crate::records::io::files::{CLONE_ID, CLOUD, ROOT, cloud_name, remember_cloud};

pub use crate::tasks::core::cloud::{is_cloud as is_name, name_of, number_of};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub name: String,
    pub session: String,
    pub address: String,
    /// The mark of the last assignment an earlier session of this name was given, as the tasks log had it when this session was started. While the log's task still carries it, this session has been given no Issue.
    /// None: there was no earlier one, or that is not known (a record of an earlier version), or something has since been sent to this session.
    pub earlier: Option<String>,
}

/// Every repository with a record on this machine: its key, and the names of its Workers in the order of the numbers. Only the names of the files are read, so a record that cannot be read is listed like the
/// others, and no id or address of a session is loaded. A directory that cannot be read is left out.
pub fn recorded(dirs: &Dirs) -> Vec<(String, Vec<String>)> {
    let mut found: Vec<(String, Vec<String>)> = fs::read_dir(dirs.beside(CLOUD))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|repo| {
            let mut names: Vec<String> = fs::read_dir(repo.path())
                .ok()?
                .flatten()
                .filter_map(|entry| cloud_name(entry.file_name().to_str()?).map(str::to_string))
                .collect();
            names.sort_by_key(|name| number_of(name));
            (!names.is_empty()).then(|| (repo.file_name().to_string_lossy().to_string(), names))
        })
        .collect();
    found.sort();
    found
}

/// The Organizer's clone the records of `key` remember, if they remember one.
pub fn clone_of(dirs: &Dirs, key: &str) -> Option<PathBuf> {
    remembered(dirs, key, ROOT).map(PathBuf::from)
}

/// The id of that clone, if the records remember one.
pub fn clone_id_of(dirs: &Dirs, key: &str) -> Option<String> {
    remembered(dirs, key, CLONE_ID)
}

fn remembered(dirs: &Dirs, key: &str, file: &str) -> Option<String> {
    let text = fs::read_to_string(dirs.beside(CLOUD).join(key).join(file)).ok()?;
    Some(text.trim().to_string())
}

/// The lowest name no record uses.
pub fn next_name(records: &[Record]) -> String {
    let used: Vec<u32> = records.iter().filter_map(|record| number_of(&record.name)).collect();
    let number = (1..).find(|number| !used.contains(number)).unwrap_or(1);
    name_of(number)
}

pub struct Records {
    dir: PathBuf,
}

impl Records {
    /// The records of the repository of the clone at `root`.
    pub fn of(root: &Path) -> Result<Records, String> {
        Ok(Records {
            dir: dirs::current()?.beside(CLOUD).join(here_of(root).repo),
        })
    }

    /// Remembers the Organizer's clone of this repository, and its id where it has one, beside the records.
    pub fn remember(&self, organizer_root: &Path) -> Result<(), String> {
        self.prepare()?;
        remember_cloud(&self.dir, organizer_root)
    }

    fn file(&self, name: &str) -> PathBuf {
        self.dir.join(format!("{name}.json"))
    }

    fn unreadable(path: &Path, why: &str) -> String {
        msg!(
            "workers.cloud_record_unreadable",
            "クラウドの Worker の記録 {path} を読めない: {why}",
            path = path.display(),
            why = why
        )
    }

    /// Every record, in the order of the numbers. A record that cannot be read is an error, not a record that is left out: the maximum is judged from the count.
    pub fn all(&self) -> Result<Vec<Record>, String> {
        let entries = match fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(err) => return Err(Self::unreadable(&self.dir, &err.to_string())),
        };
        let mut records = Vec::new();
        for entry in entries {
            let path = entry
                .map_err(|err| Self::unreadable(&self.dir, &err.to_string()))?
                .path();
            let Some(name) = path.file_name().and_then(|file| file.to_str()).and_then(cloud_name) else {
                continue;
            };
            let text = fs::read_to_string(&path).map_err(|err| Self::unreadable(&path, &err.to_string()))?;
            let value: Value = serde_json::from_str(&text).map_err(|err| Self::unreadable(&path, &err.to_string()))?;
            let field = |key: &str| {
                value
                    .get(key)
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .ok_or_else(|| Self::unreadable(&path, key))
            };
            records.push(Record {
                name: name.to_string(),
                session: field("session")?,
                address: field("address")?,
                // Left out or unreadable: `/clear` is sent, so the record is still read.
                earlier: value.get("earlier").and_then(Value::as_str).map(str::to_string),
            });
        }
        records.sort_by_key(|record| number_of(&record.name));
        Ok(records)
    }

    /// Makes the directory, so that a place that cannot be written stops the command before a session is started.
    pub fn prepare(&self) -> Result<(), String> {
        if let Some(root) = self.dir.parent() {
            ensure_private(root)?;
        }
        ensure_private(&self.dir)
    }

    /// `remember` for a command that has a `--check` form, which writes nothing.
    pub fn remember_unless(&self, checking: bool, organizer_root: &Path) -> Result<(), String> {
        if checking {
            return Ok(());
        }
        self.remember(organizer_root)
    }

    pub fn write(&self, record: &Record) -> Result<(), String> {
        self.prepare()?;
        let mut value = json!({ "session": record.session, "address": record.address });
        if let Some(mark) = &record.earlier {
            value["earlier"] = json!(mark);
        }
        let text = value.to_string();
        write_private(&self.file(&record.name), text.as_bytes())
    }

    pub fn forget(&self, name: &str) -> Result<(), String> {
        fs::remove_file(self.file(name)).map_err(|err| {
            msg!(
                "workers.cloud_forget_failed",
                "クラウドの Worker {name} の記録を消せない: {err}",
                name = name,
                err = err
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_next_name_is_the_lowest_unused() {
        let record = |name: &str| Record {
            name: name.to_string(),
            session: String::new(),
            address: String::new(),
            earlier: None,
        };
        assert_eq!(next_name(&[]), "cloud-1");
        assert_eq!(next_name(&[record("cloud-1"), record("cloud-3")]), "cloud-2");
        assert_eq!(next_name(&[record("cloud-2")]), "cloud-1");
    }
}
