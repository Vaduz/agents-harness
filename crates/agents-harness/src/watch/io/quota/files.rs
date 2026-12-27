//! The two cache files of the Claude quota under the temp directory.
//!
//! They live under the temp directory because the figures are worth minutes at most and belong in no repository. The directory is named after the application
//! (`<appName>-cache`), and the names of the files are an agreement with the other programs that read the same quota, so they do not change:
//!
//! The path is shared with other programs, so it cannot move to a place of the harness's own. It is used only as a directory of this user's that the group and others
//! cannot write (`private_dir::tighten_owned`), and only regular files of this user's are read from it
//! (→ docs/decisions/architecture.md#temp-の下の置き場は持ち主とディレクトリの形を確認してから使う).
//!
//! - claude-quota (a JSON file): the copy every program on this machine shares. **The watcher only reads it.**
//! - next-watch-claude-quota (a JSON file): where the watcher puts what it fetched itself.

use std::fs;
use std::path::{Path, PathBuf};

use crate::private_dir::{self, own_uid};
use crate::watch::core::quota::cache::{CachedClaudeQuota, parse_cached_quota, safe_app_name};

/// The name the application goes by: the `name` of `package.json` at the root when there is one, otherwise the name of the root directory.
pub fn app_name(root: &Path) -> String {
    let from_package = fs::read_to_string(root.join("package.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|value| value.get("name")?.as_str().map(str::to_string))
        .filter(|name| !name.is_empty());
    let name = from_package.unwrap_or_else(|| {
        root.file_name()
            .map_or_default(|name| name.to_string_lossy().into_owned())
    });
    safe_app_name(&name)
}

/// Where both files live: `<base>/<appName>-cache`, with `base` the temp directory.
pub fn cache_dir(base: &Path, app_name: &str) -> PathBuf {
    base.join(format!("{app_name}-cache"))
}

fn shared_file(base: &Path, app_name: &str) -> PathBuf {
    cache_dir(base, app_name).join("claude-quota.json")
}

fn own_file(base: &Path, app_name: &str) -> PathBuf {
    cache_dir(base, app_name).join("next-watch-claude-quota.json")
}

/// Why the cache directory is not used, when it is there and is not this user's to use. An absent directory is no problem: the write makes it.
pub fn cache_problem(base: &Path, app_name: &str) -> Option<String> {
    let dir = cache_dir(base, app_name);
    fs::symlink_metadata(&dir).ok()?;
    private_dir::tighten_owned(&dir, own_uid()).err()
}

fn read_file(file: &Path) -> Option<CachedClaudeQuota> {
    let dir = file.parent()?;
    private_dir::tighten_owned(dir, own_uid()).ok()?;
    let text = private_dir::read_own_file(file, own_uid())?;
    parse_cached_quota(&serde_json::from_str(&text).ok()?)
}

/// The shared copy. Missing, broken, and older shapes read as nothing.
pub fn read_shared(base: &Path, app_name: &str) -> Option<CachedClaudeQuota> {
    read_file(&shared_file(base, app_name))
}

/// The copy the watcher wrote itself.
pub fn read_own(base: &Path, app_name: &str) -> Option<CachedClaudeQuota> {
    read_file(&own_file(base, app_name))
}

/// Writes the watcher's own copy (never the shared one). Failing to write, or a directory that cannot be used, still leaves the figures usable in this process. The
/// file is written whole under another name and renamed (`private_dir::replace_file`), so a reader never sees half of it.
pub fn write_own(base: &Path, app_name: &str, value: &CachedClaudeQuota) {
    let file = own_file(base, app_name);
    let Some(dir) = file.parent() else { return };
    if private_dir::make_dir(dir).is_err() || private_dir::tighten_owned(dir, own_uid()).is_err() {
        return;
    }
    let _ = serde_json::to_string(&value.to_json())
        .map_err(std::io::Error::other)
        .and_then(|text| private_dir::replace_file(&file, text.as_bytes()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;
    use crate::watch::core::types::quota::QuotaWindowView;
    use std::os::unix::fs::{PermissionsExt, symlink};

    fn quota() -> CachedClaudeQuota {
        CachedClaudeQuota {
            fetched_at_ms: 1_000,
            plan: Some("Max 5x".to_string()),
            windows: vec![QuotaWindowView {
                name: "5h".to_string(),
                used_percent: 3.0,
                resets_at_ms: Some(2_000),
            }],
        }
    }

    #[test]
    fn the_app_is_named_from_package_json_or_the_directory() {
        let scratch = TempDir::new("harness-quota-files-name-").unwrap();
        let dir = &scratch.path;
        assert!(app_name(dir).starts_with("harness-quota-files-name-"));
        fs::write(dir.join("package.json"), r#"{"name":"@acme/site"}"#).unwrap();
        assert_eq!(app_name(dir), "acme-site");
        // Failing examples: a package.json with no name or that is not JSON falls back to the directory.
        for text in ["{}", "not json", r#"{"name":""}"#] {
            fs::write(dir.join("package.json"), text).unwrap();
            assert!(app_name(dir).starts_with("harness-quota-files-name-"), "{text}");
        }
    }

    #[test]
    fn the_own_file_round_trips_and_the_shared_one_is_only_read() {
        let scratch = TempDir::new("harness-quota-files-round-trip-").unwrap();
        let base = &scratch.path;
        let app = "site";
        let dir = cache_dir(base, app);
        assert_eq!((read_shared(base, app), read_own(base, app)), (None, None));
        write_own(base, app, &quota());
        assert_eq!(read_own(base, app), Some(quota()));
        // The write went to the watcher's own file: the shared copy is still absent, and no staging file is left behind.
        assert_eq!(read_shared(base, app), None);
        let names: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["next-watch-claude-quota.json"]);
        // Another program's copy is read as it is, and a broken one reads as nothing.
        fs::write(dir.join("claude-quota.json"), quota().to_json().to_string()).unwrap();
        assert_eq!(read_shared(base, app), Some(quota()));
        fs::write(dir.join("claude-quota.json"), "{").unwrap();
        assert_eq!(read_shared(base, app), None);
    }

    fn set_mode(path: &Path, mode: u32) {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    }

    fn mode_of(path: &Path) -> u32 {
        fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn a_directory_of_ones_own_is_used_after_the_write_bits_of_others_are_taken_away() {
        // The directory may be 0755 (an earlier version) or 0775 and 0777 (umask 002, another program). All are used; the open ones are closed first.
        for (mode, after) in [(0o700, 0o700), (0o755, 0o755), (0o775, 0o755), (0o777, 0o755)] {
            let scratch = TempDir::new("harness-quota-files-mode-").unwrap();
            let base = &scratch.path;
            let dir = cache_dir(base, "site");
            fs::create_dir(&dir).unwrap();
            fs::write(dir.join("claude-quota.json"), quota().to_json().to_string()).unwrap();
            set_mode(&dir, mode);
            assert_eq!(cache_problem(base, "site"), None, "{mode:o}");
            assert_eq!(read_shared(base, "site"), Some(quota()), "{mode:o}");
            assert_eq!(mode_of(&dir), after, "{mode:o}");
            write_own(base, "site", &quota());
            assert_eq!(read_own(base, "site"), Some(quota()), "{mode:o}");
        }
    }

    #[test]
    fn a_linked_directory_and_a_linked_file_are_neither_read_nor_written_through() {
        let scratch = TempDir::new("harness-quota-files-link-").unwrap();
        let base = &scratch.path;
        // Someone else's place for the cache directory is a link to a directory holding a file of ours.
        let mine = base.join("mine");
        fs::create_dir(&mine).unwrap();
        for name in ["claude-quota.json", "next-watch-claude-quota.json"] {
            fs::write(mine.join(name), quota().to_json().to_string()).unwrap();
        }
        symlink(&mine, cache_dir(base, "site")).unwrap();
        let before = fs::read_to_string(mine.join("next-watch-claude-quota.json")).unwrap();
        assert!(cache_problem(base, "site").is_some());
        assert_eq!((read_shared(base, "site"), read_own(base, "site")), (None, None));
        let mut other = quota();
        other.fetched_at_ms = 2_000;
        write_own(base, "site", &other);
        assert_eq!(
            fs::read_to_string(mine.join("next-watch-claude-quota.json")).unwrap(),
            before
        );
        // A linked file inside a good directory is not read, and writing replaces the link without touching its target.
        let dir = cache_dir(base, "other");
        fs::create_dir(&dir).unwrap();
        let target = mine.join("claude-quota.json");
        symlink(&target, dir.join("next-watch-claude-quota.json")).unwrap();
        assert_eq!(read_own(base, "other"), None);
        write_own(base, "other", &other);
        assert_eq!(read_own(base, "other"), Some(other));
        assert_eq!(fs::read_to_string(&target).unwrap(), quota().to_json().to_string());
    }
}
