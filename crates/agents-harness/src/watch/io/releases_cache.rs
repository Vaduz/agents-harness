//! The file that keeps GitHub's `releases/latest` answers, and the back-off after a 403 or 429, **across processes**.
//!
//! `harness watch` and every `harness doctor` (T15) ask the same API, and GitHub allows 60 unauthenticated requests an hour. Memory inside one process does not
//! help the doctor, which is a new process each time, so the answers live on disk where every process on this machine reads them. The newest release of
//! a project is the same for every clone, so the file is one for each user of the machine: under `agents-harness-<uid>/releases` of the temp directory (used only while
//! it is that user's alone → docs/decisions/architecture.md#temp-の下の置き場は持ち主とディレクトリの形を確認してから使う), not the
//! `<appName>-cache` of the quota (whose file names are an agreement with other programs). It is written the way the quota's files are: whole, under another
//! name, then renamed, so a reader never sees half of it. A missing, broken, or older file reads as nothing.
//!
//! What it holds: the API the answers came from; per repository the newest version and when it was fetched; when asking is allowed again (one value, because
//! it is one API); and when a request last went out. A reader that asks another API (`[watch] github_api` of a repository that names its own) finds the file
//! empty and replaces it, so answers of different APIs never mix. **No token is ever written here.**

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::{external_text, private_dir};

/// The name of the file inside the cache directory.
const FILE_NAME: &str = "github-releases.json";

/// The newest version of one repository, and when it was fetched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub latest: String,
    pub fetched_at_ms: i64,
}

/// Everything the file holds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReleaseCache {
    /// The API the answers came from.
    pub api: String,
    /// When asking is allowed again (0: not blocked). Set on a 403 or 429.
    pub blocked_until_ms: i64,
    /// When a request to GitHub last went out, whatever it came back with (0: never).
    pub last_asked_at_ms: i64,
    /// By repository (`owner/name`).
    pub releases: BTreeMap<String, Release>,
}

impl ReleaseCache {
    fn to_json(&self) -> Value {
        let releases: Map<String, Value> = self
            .releases
            .iter()
            .map(|(repo, release)| {
                (
                    repo.clone(),
                    json!({ "latest": release.latest, "fetchedAtMs": release.fetched_at_ms }),
                )
            })
            .collect();
        json!({
            "api": self.api,
            "blockedUntilMs": self.blocked_until_ms,
            "lastAskedAtMs": self.last_asked_at_ms,
            "releases": releases,
        })
    }

    /// Reads what is there; a field of the wrong type is dropped, so a file from an older or a damaged writer costs only that field.
    fn from_json(value: &Value) -> ReleaseCache {
        let number = |key: &str| value.get(key).and_then(Value::as_i64).unwrap_or(0);
        let releases = value
            .get("releases")
            .and_then(Value::as_object)
            .map_or_default(|object| {
                object
                    .iter()
                    .filter_map(|(repo, entry)| {
                        Some((
                            repo.clone(),
                            Release {
                                latest: external_text::one_line(entry.get("latest")?.as_str()?),
                                fetched_at_ms: entry.get("fetchedAtMs")?.as_i64()?,
                            },
                        ))
                    })
                    .collect()
            });
        ReleaseCache {
            api: value.get("api").and_then(Value::as_str).unwrap_or_default().to_string(),
            blocked_until_ms: number("blockedUntilMs"),
            last_asked_at_ms: number("lastAskedAtMs"),
            releases,
        }
    }
}

/// The directory for this user on this machine: `agents-harness-<uid>/releases` under the temp directory, the same whichever repository asks.
pub fn dir() -> PathBuf {
    private_dir::user_temp().join("releases")
}

fn file(dir: &Path) -> PathBuf {
    dir.join(FILE_NAME)
}

/// The file in `dir`. Missing, broken, and older shapes read as an empty cache, and so does a file in a directory (or under a parent) that is not this user's alone.
pub fn read(dir: &Path) -> ReleaseCache {
    private_dir::check_nested(dir)
        .ok()
        .and_then(|()| private_dir::read_own_file(&file(dir), private_dir::own_uid()))
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .map_or_default(|value| ReleaseCache::from_json(&value))
}

/// The file in `dir` as seen by a reader of `api`: what it holds when it holds answers of `api`, otherwise an empty cache.
pub fn read_for(dir: &Path, api: &str) -> ReleaseCache {
    let cache = read(dir);
    if cache.api == api {
        cache
    } else {
        ReleaseCache::default()
    }
}

/// `update`, for a reader of `api`: a file that holds answers of another API is replaced, not added to.
pub fn update_for(dir: &Path, api: &str, change: impl FnOnce(&mut ReleaseCache)) {
    update(dir, |cache| {
        if cache.api != api {
            *cache = ReleaseCache {
                api: api.to_string(),
                ..ReleaseCache::default()
            };
        }
        change(cache);
    });
}

/// Reads the file again, applies `change` to it, and writes it back whole. The read comes just before the write so that what another process wrote in
/// between is kept (two writers at the same instant can still lose one of the changes, which only costs a repeated request). Failing to write, or a
/// directory that cannot be used, says nothing: the answers are still good in this process.
pub fn update(dir: &Path, change: impl FnOnce(&mut ReleaseCache)) {
    let mut cache = read(dir);
    change(&mut cache);
    if private_dir::ensure_nested(dir).is_err() {
        return;
    }
    let _ = serde_json::to_string(&cache.to_json())
        .map_err(std::io::Error::other)
        .and_then(|text| private_dir::replace_file(&file(dir), text.as_bytes()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};

    #[test]
    fn the_file_round_trips_and_leaves_no_staging_file() {
        let scratch = TempDir::new("harness-releases-cache-round-trip-").unwrap();
        let dir = &scratch.path.join("releases");
        assert_eq!(read(dir), ReleaseCache::default());
        update(dir, |cache| {
            cache.last_asked_at_ms = 5;
            cache.releases.insert(
                "owner/name".to_string(),
                Release {
                    latest: "1.2.3".to_string(),
                    fetched_at_ms: 4,
                },
            );
        });
        // A second writer adds to what the first left instead of replacing it.
        update(dir, |cache| cache.blocked_until_ms = 9);
        let cache = read(dir);
        assert_eq!((cache.blocked_until_ms, cache.last_asked_at_ms), (9, 5));
        assert_eq!(cache.releases["owner/name"].latest, "1.2.3");
        let names: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, [FILE_NAME]);
    }

    #[test]
    fn the_answers_of_another_api_are_not_read_and_are_replaced_on_the_next_write() {
        let scratch = TempDir::new("harness-releases-cache-api-").unwrap();
        let dir = &scratch.path.join("releases");
        let release = Release {
            latest: "1.0.0".to_string(),
            fetched_at_ms: 1,
        };
        update_for(dir, "https://api.github.com", |cache| {
            cache.releases.insert("a/b".to_string(), release.clone());
        });
        // Passing example: the same API sees them. Failing example: another API sees an empty cache, and its write replaces the file.
        assert_eq!(read_for(dir, "https://api.github.com").releases["a/b"], release);
        assert_eq!(read_for(dir, "http://127.0.0.1:1"), ReleaseCache::default());
        update_for(dir, "http://127.0.0.1:1", |cache| cache.last_asked_at_ms = 3);
        let theirs = read_for(dir, "http://127.0.0.1:1");
        assert_eq!((theirs.last_asked_at_ms, theirs.releases.len()), (3, 0));
        assert!(read_for(dir, "https://api.github.com").releases.is_empty());
    }

    #[test]
    fn the_directory_is_one_for_the_machine_whatever_the_repository() {
        assert_eq!(dir(), private_dir::user_temp().join("releases"));
    }

    #[test]
    fn a_broken_file_or_a_field_of_the_wrong_type_costs_only_that_much() {
        let scratch = TempDir::new("harness-releases-cache-broken-").unwrap();
        let dir = &scratch.path.join("releases");
        private_dir::ensure_private(dir).unwrap();
        // Failing examples: text that is not JSON, and JSON that is not an object, read as an empty cache.
        for text in ["{", "[]", "7", ""] {
            fs::write(file(dir), text).unwrap();
            assert_eq!(read(dir), ReleaseCache::default(), "{text:?}");
        }
        // Passing example: a bad entry is dropped, the good one and the numbers stay, and a number that is a string is zero.
        fs::write(
            file(dir),
            r#"{"blockedUntilMs":"soon","lastAskedAtMs":7,"releases":{"a/b":{"latest":3,"fetchedAtMs":1},"c/d":{"latest":"2.0.0","fetchedAtMs":2}}}"#,
        )
        .unwrap();
        let cache = read(dir);
        assert_eq!((cache.blocked_until_ms, cache.last_asked_at_ms), (0, 7));
        assert_eq!(cache.releases.keys().collect::<Vec<_>>(), ["c/d"]);
    }

    #[test]
    fn a_directory_that_is_not_this_users_alone_is_neither_read_nor_written() {
        let scratch = TempDir::new("harness-releases-cache-trust-").unwrap();
        let base = &scratch.path;
        let planted = r#"{"api":"a","blockedUntilMs":9,"lastAskedAtMs":1,"releases":{}}"#;
        let made = |name: &str, mode: u32| {
            let dir = base.join(name);
            private_dir::ensure_private(&dir).unwrap();
            fs::write(file(&dir), planted).unwrap();
            fs::set_permissions(&dir, fs::Permissions::from_mode(mode)).unwrap();
            dir
        };
        // Passing: our own 0700 directory is read and written.
        let own = made("own", 0o700);
        assert_eq!(read(&own).blocked_until_ms, 9);
        update(&own, |cache| cache.blocked_until_ms = 10);
        assert_eq!(read(&own).blocked_until_ms, 10);
        // Failing: open to others, readable by them, a link to a good directory, and a good directory under an open parent.
        let target = made("target", 0o700);
        let link = base.join("link");
        symlink(&target, &link).unwrap();
        let open_parent = base.join("open");
        fs::create_dir(&open_parent).unwrap();
        let child = made("open/child", 0o700);
        fs::set_permissions(&open_parent, fs::Permissions::from_mode(0o777)).unwrap();
        for dir in [made("wide", 0o777), made("shown", 0o755), link, child] {
            assert_eq!(read(&dir), ReleaseCache::default(), "{}", dir.display());
            update(&dir, |cache| cache.blocked_until_ms = 11);
            assert_eq!(fs::read_to_string(file(&dir)).unwrap(), planted, "{}", dir.display());
        }
    }
}
