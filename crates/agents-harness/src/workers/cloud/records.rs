//! The cloud Workers this machine started, one file each under `<state>/agents-harness/cloud-workers/<repo>/`. The id and the address of a session are kept only here, never in the repository.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::clone_place::here_of;
use crate::message::io::dirs::{self, ensure_private};
use crate::message::io::store::write_private;
use crate::msg;

/// What the name of a cloud Worker starts with. It is not a number, so it is never read as the number of a clone.
const PREFIX: &str = "cloud-";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub name: String,
    pub session: String,
    pub address: String,
}

/// The number of a name (`cloud-2` is 2), or None when `text` is not the name of a cloud Worker.
fn number_of(text: &str) -> Option<u32> {
    let digits = text.strip_prefix(PREFIX)?;
    let number: u32 = digits.parse().ok()?;
    (number >= 1 && digits == number.to_string()).then_some(number)
}

pub fn is_name(text: &str) -> bool {
    number_of(text).is_some()
}

/// The lowest name no record uses.
pub fn next_name(records: &[Record]) -> String {
    let used: Vec<u32> = records.iter().filter_map(|record| number_of(&record.name)).collect();
    let number = (1..).find(|number| !used.contains(number)).unwrap_or(1);
    format!("{PREFIX}{number}")
}

pub struct Records {
    dir: PathBuf,
}

impl Records {
    /// The records of the repository of the clone at `root`.
    pub fn of(root: &Path) -> Result<Records, String> {
        Ok(Records {
            dir: dirs::current()?.beside("cloud-workers").join(here_of(root).repo),
        })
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
            let Some(name) = path
                .file_name()
                .and_then(|file| file.to_str())
                .and_then(|file| file.strip_suffix(".json"))
                .filter(|name| is_name(name))
            else {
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

    pub fn write(&self, record: &Record) -> Result<(), String> {
        self.prepare()?;
        let text = json!({ "session": record.session, "address": record.address }).to_string();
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
    fn a_name_is_not_a_clone_number() {
        // Passing examples.
        for name in ["cloud-1", "cloud-12"] {
            assert!(is_name(name), "{name}");
        }
        // Failing examples: a number, no number, zero, a leading zero, a sign, another prefix.
        for text in ["2", "cloud-", "cloud-0", "cloud-01", "cloud-+1", "Cloud-1", "cloud1"] {
            assert!(!is_name(text), "{text}");
        }
    }

    #[test]
    fn the_next_name_is_the_lowest_unused() {
        let record = |name: &str| Record {
            name: name.to_string(),
            session: String::new(),
            address: String::new(),
        };
        assert_eq!(next_name(&[]), "cloud-1");
        assert_eq!(next_name(&[record("cloud-1"), record("cloud-3")]), "cloud-2");
        assert_eq!(next_name(&[record("cloud-2")]), "cloud-1");
    }
}
