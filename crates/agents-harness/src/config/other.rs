//! The settings of a repository other than the one this process runs in (the watch serves every repository on the machine).
//!
//! `load` caches the one file of the repository the process runs in. A reader that has to look at another repository's settings goes through here instead of parsing a TOML itself, so the settings file is
//! still read by `config` only. It reads the file anew each time and never caches, because the file of another repository changes while the process runs.

use std::fs;
use std::path::Path;

use super::load::CONFIG_REL;

/// The table of `section` in the settings of the repository at `root`, as written. An empty table when the file or the section is missing; the reason as Err when the file cannot be read or is not TOML (so that
/// a reader does not take a broken file for "nothing written").
pub fn section_at(root: &Path, section: &str) -> Result<toml::Table, String> {
    let path = root.join(CONFIG_REL);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(toml::Table::new()),
        Err(err) => return Err(crate::reasons::os_error(&err, &path)),
    };
    section_of_text(&text, section, &path.display().to_string())
}

/// The value of `key` in `section` of the settings of the repository at `root`, as written; None when anything is in the way: no file, a file that cannot be read, a file that is not TOML, a section that is not a table, or no such key.
/// For a reader that falls back to a default in all of those cases; a reader that has to tell a broken file from "nothing written" uses `section_at`.
pub fn written_key_at(root: &Path, section: &str, key: &str) -> Option<toml::Value> {
    section_at(root, section).ok()?.remove(key)
}

/// The table of `section` in the settings text `text`, which was read from `source` (named in the reason when the text is not TOML).
pub(super) fn section_of_text(text: &str, section: &str, source: &str) -> Result<toml::Table, String> {
    let table: toml::Table = text.parse().map_err(|err| {
        crate::msg!(
            "config.unreadable",
            "{path} を読めない（{why}）",
            path = source,
            why = crate::reasons::toml_error(&err, text)
        )
    })?;
    Ok(table
        .get(section)
        .and_then(|value| value.as_table())
        .cloned()
        .unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;

    fn write(root: &Path, text: &str) {
        fs::create_dir_all(root.join(".config")).unwrap();
        fs::write(root.join(CONFIG_REL), text).unwrap();
    }

    #[test]
    fn a_missing_file_and_a_missing_section_read_empty_and_a_broken_file_is_an_error() {
        let scratch = TempDir::new("config-other-").unwrap();
        // Passing: no file, and a file without the section, are "nothing written". Failing: a file that is not TOML is a reason, not an empty table.
        assert_eq!(section_at(&scratch.path, "schedule").unwrap(), toml::Table::new());
        write(&scratch.path, "[watch]\ntasks = false\n");
        assert_eq!(section_at(&scratch.path, "schedule").unwrap(), toml::Table::new());
        assert_eq!(section_at(&scratch.path, "watch").unwrap().len(), 1);
        write(&scratch.path, "[schedule\n");
        assert!(section_at(&scratch.path, "schedule").is_err());
    }

    #[test]
    fn a_key_is_read_only_when_every_step_to_it_is_sound() {
        let scratch = TempDir::new("config-other-key-").unwrap();
        let key = |root: &Path| written_key_at(root, "launch", "max_workers");
        // Failing examples: no file, a directory in place of the file, a file that is not UTF-8, broken TOML, a section that is not a table, no such key: each is None.
        assert_eq!(key(&scratch.path), None);
        fs::create_dir_all(scratch.path.join(CONFIG_REL)).unwrap();
        assert_eq!(key(&scratch.path), None);
        fs::remove_dir(scratch.path.join(CONFIG_REL)).unwrap();
        fs::write(scratch.path.join(CONFIG_REL), [0xff, 0xfe, b'\n']).unwrap();
        assert_eq!(key(&scratch.path), None);
        write(&scratch.path, "[launch\n");
        assert_eq!(key(&scratch.path), None);
        write(&scratch.path, "launch = 3\n");
        assert_eq!(key(&scratch.path), None);
        write(&scratch.path, "[launch]\nother = 1\n");
        assert_eq!(key(&scratch.path), None);
        // Passing examples: the value is returned as written, whatever its type (the caller reduces it).
        write(&scratch.path, "[launch]\nmax_workers = 4\n");
        assert_eq!(key(&scratch.path), Some(toml::Value::Integer(4)));
        write(&scratch.path, "[launch]\nmax_workers = \"four\"\n");
        assert_eq!(key(&scratch.path), Some(toml::Value::String("four".into())));
    }
}
