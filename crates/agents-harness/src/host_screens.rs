//! The screens of the hosts (Claude Code and Codex) that the unit tests read, kept as files under `tests/host_screens/<host>/<version>/<name>.txt` (compiled only for tests). A file is a screen that `tmux capture-pane` gave in an
//! isolated pane, with a header that says which host version and which day it was taken on. The code that reads a host screen or sends keys to it depends on texts and key orders that the hosts do not promise; when a host
//! is updated, the files of older versions show which screens are to be taken again. The procedure is in docs/host-measurement.md#ホストの画面のサンプルを取り直す.
//!
//! A test names the version it reads (`screen("claude", "2.1.332", "model-picker")`), so the version a test relies on is in the test. A screen made up by hand for a decision table is not a sample: it stays in the test that uses it.

use std::fs;
use std::path::{Path, PathBuf};

/// The line that ends the header of a sample file and starts the screen. A screen does not hold this line.
const SEPARATOR: &str = "--- screen ---";

/// The directory of the sample files.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("host_screens")
}

/// A sample file read: the header's `key: value` lines and the screen.
struct Sample {
    header: Vec<(String, String)>,
    screen: String,
}

fn read(path: &Path) -> Sample {
    let text = fs::read_to_string(path).unwrap_or_else(|why| panic!("{}: {why}", path.display()));
    let (head, screen) = text
        .split_once(&format!("\n{SEPARATOR}\n"))
        .unwrap_or_else(|| panic!("{}: no `{SEPARATOR}` line", path.display()));
    let header = head
        .lines()
        .filter_map(|line| line.split_once(": "))
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect();
    Sample {
        header,
        screen: screen.to_string(),
    }
}

/// The screen of the sample `<host>/<version>/<name>`, as `tmux capture-pane` gave it (the lines that were cut are said in its header, `abridged`).
pub fn screen(host: &str, version: &str, name: &str) -> String {
    read(&root().join(host).join(version).join(format!("{name}.txt"))).screen
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every sample file: its path under the root as `<host>/<version>/<name>`, and its content.
    fn files() -> Vec<(String, Sample)> {
        let mut found = Vec::new();
        for host in fs::read_dir(root()).expect("the sample directory").flatten() {
            // The notice about the samples is the one file that is not a host directory.
            if host.file_name() == "README.md" {
                continue;
            }
            for version in fs::read_dir(host.path()).expect("a host directory").flatten() {
                for file in fs::read_dir(version.path()).expect("a version directory").flatten() {
                    let path = file.path();
                    let name = format!(
                        "{}/{}/{}",
                        host.file_name().to_string_lossy(),
                        version.file_name().to_string_lossy(),
                        path.file_stem().unwrap().to_string_lossy()
                    );
                    found.push((name, read(&path)));
                }
            }
        }
        found.sort_by(|left, right| left.0.cmp(&right.0));
        found
    }

    fn value<'a>(sample: &'a Sample, key: &str) -> Option<&'a str> {
        sample
            .header
            .iter()
            .find(|(each, _)| each == key)
            .map(|(_, value)| value.as_str())
    }

    #[test]
    fn every_sample_says_the_host_version_and_the_day_it_was_taken_and_matches_its_path() {
        let files = files();
        assert!(!files.is_empty());
        for (name, sample) in &files {
            let (host, version) = name
                .split_once('/')
                .map(|(host, rest)| (host, rest.split('/').next().unwrap()))
                .unwrap();
            // `host: Claude Code 2.1.332` / `host: codex-cli 0.171.0`: the version in the header is the directory the file is in.
            let said = value(sample, "host").unwrap_or_else(|| panic!("{name}: no `host:` line"));
            let product = if host == "claude" { "Claude Code" } else { "codex-cli" };
            assert_eq!(said, format!("{product} {version}"), "{name}");
            let day = value(sample, "date").unwrap_or_else(|| panic!("{name}: no `date:` line"));
            let digits: Vec<&str> = day.split('-').collect();
            assert!(
                digits.len() == 3
                    && digits[0].len() == 4
                    && digits[1].len() == 2
                    && digits[2].len() == 2
                    && digits.iter().all(|part| part.chars().all(|ch| ch.is_ascii_digit())),
                "{name}: date `{day}` is not YYYY-MM-DD"
            );
            assert!(value(sample, "taken").is_some(), "{name}: no `taken:` line");
            assert!(!sample.screen.trim().is_empty(), "{name}: an empty screen");
        }
    }

    #[test]
    fn a_sample_holds_no_user_name_real_path_or_session_id() {
        // The home of the user and the directories of a session are what a capture leaks: only the placeholder `/home/u` and `/tmp/…` of the isolated work directory may stay.
        for (name, sample) in files() {
            let text = format!("{:?}{}", sample.header, sample.screen);
            for forbidden in ["/Users/", "scratchpad", "/claude-1000", "\\home\\"] {
                assert!(!text.contains(forbidden), "{name}: `{forbidden}`");
            }
            for (at, _) in text.match_indices("/home/") {
                assert!(
                    text[at..].starts_with("/home/u/") || text[at..].starts_with("/home/u\""),
                    "{name}: a home path"
                );
            }
        }
    }

    #[test]
    fn every_sample_is_read_by_a_test() {
        // A file no test names is a screen nobody checks: the consumers of a sample are found by its path in the sources.
        let mut sources = String::new();
        let mut stack = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
        while let Some(dir) = stack.pop() {
            for entry in fs::read_dir(dir).expect("src").flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|extension| extension == "rs")
                    && !path.ends_with("host_screens.rs")
                {
                    sources.push_str(&fs::read_to_string(&path).unwrap());
                }
            }
        }
        for (name, _) in files() {
            let parts: Vec<&str> = name.split('/').collect();
            let call = format!("screen(\"{}\", \"{}\", \"{}\")", parts[0], parts[1], parts[2]);
            assert!(sources.contains(&call), "{name}: no test reads it ({call})");
        }
    }
}
