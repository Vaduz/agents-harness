//! The list of names that must not be published, and the one way of finding them in a text. The list is **not in any
//! repository**: it is a file of the machine (→ docs/decisions/checks.md#公開しない名前の一覧はリポジトリの外に置いて照らす).
//! Three callers compare with it: the devtool `private-names` (tracked files), the guard (text sent to GitHub) and
//! `publish-check` (commits and pushes, from the git hooks). None prints a name. The git hooks look for the list in sh
//! before they start the harness (`src/agents_harness/githooks/names-list`); `crates/agents-harness/tests/publish_check.rs` ties the two.

use std::ffi::OsString;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use regex::Regex;

use crate::msg;

/// The variable that names the list in place of the default place. The decision tables use it, so that they never read
/// the list of the machine.
pub const LIST_ENV: &str = "AGENTS_HARNESS_PRIVATE_NAMES";

/// The default place of the list, under the configuration directory of the user.
pub const LIST_REL: &str = "agents-harness/private-names";

/// What a name in a path is replaced with in the output.
const MASK: &str = "***";

/// The list to read: the path, and whether the variable named it (then a missing file is a failure).
pub fn list_path(var: impl Fn(&str) -> Option<OsString>) -> Option<(PathBuf, bool)> {
    let set = |name: &str| var(name).filter(|value| !value.is_empty());
    if let Some(named) = set(LIST_ENV) {
        return Some((PathBuf::from(named), true));
    }
    let config = set("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .or_else(|| set("HOME").map(|home| Path::new(&home).join(".config")))?;
    Some((config.join(LIST_REL), false))
}

/// What the list of this machine says.
#[derive(Debug)]
pub enum List {
    /// There is no list, or it has no name: nothing is compared. The path is where it was looked for.
    Nothing(PathBuf),
    Names(Vec<Name>),
}

/// Reads the list of this machine. `Err` is the one line that says why a list that is there cannot be used.
pub fn load() -> Result<List, String> {
    read(list_path(|name| std::env::var_os(name)))
}

fn read(place: Option<(PathBuf, bool)>) -> Result<List, String> {
    let Some((path, named)) = place else {
        return Ok(List::Nothing(PathBuf::from(LIST_REL)));
    };
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(why) if why.kind() == ErrorKind::NotFound && !named => return Ok(List::Nothing(path)),
        Err(why) => {
            return Err(msg!(
                "private_names.unread_list",
                "private-names: 一覧を読めない: {path}（{why}）",
                path = path.display().to_string(),
                why = why.kind().to_string()
            ));
        }
    };
    let names = names(&text).map_err(|line| {
        msg!(
            "private_names.bad_entry",
            "private-names: 一覧の {entry} 行目は照らせない（語が無いか長すぎる）",
            entry = line
        )
    })?;
    Ok(if names.is_empty() {
        List::Nothing(path)
    } else {
        List::Names(names)
    })
}

/// One name of the list: its line number there, and the pattern that finds it.
#[derive(Debug)]
pub struct Name {
    pub line: usize,
    pattern: Regex,
}

/// The names of the list. `Err` holds the number of a line that cannot be compared (no word, or too long to compile), so
/// that such a line is not silently skipped.
pub fn names(list: &str) -> Result<Vec<Name>, usize> {
    let mut out = Vec::new();
    for (index, raw) in list.lines().enumerate() {
        let entry = raw.trim();
        if entry.is_empty() || entry.starts_with('#') {
            continue;
        }
        let line = index + 1;
        let words: Vec<String> = entry
            .split(|c: char| c.is_whitespace() || c == '-' || c == '_')
            .filter(|word| !word.is_empty())
            .map(regex::escape)
            .collect();
        if words.is_empty() {
            return Err(line);
        }
        // `\b` is not used: it counts `_` and Japanese letters as parts of a word.
        let pattern = format!("(^|[^A-Za-z])((?i:{}))($|[^A-Za-z])", words.join("[ _-]?"));
        out.push(Name {
            line,
            pattern: Regex::new(&pattern).map_err(|_| line)?,
        });
    }
    Ok(out)
}

/// `text` with every name in it masked.
pub fn masked(text: &str, names: &[Name]) -> String {
    let mut out = text.to_string();
    for name in names {
        // The neighbours are part of a match, so two names one character apart need a second pass.
        while name.pattern.is_match(&out) {
            out = name.pattern.replace(&out, format!("${{1}}{MASK}${{3}}")).into_owned();
        }
    }
    out
}

impl Name {
    /// Whether the name is in `text`, as written or with the escapes of white space read as white space (`\nname`
    /// in a `$'…'`, a `printf` format or a JSON string has a letter in front of the name).
    pub fn is_in(&self, text: &str) -> bool {
        self.pattern.is_match(text)
            || (text.contains('\\') && {
                let spaced = text.replace("\\n", " ").replace("\\t", " ").replace("\\r", " ");
                self.pattern.is_match(&spaced)
            })
    }
}

/// Whether an address is one GitHub made to be shown: the noreply address of an account, or of GitHub itself.
pub fn is_noreply(address: &str) -> bool {
    let address = address.trim().to_ascii_lowercase();
    address == "noreply@github.com"
        || address
            .strip_suffix("@users.noreply.github.com")
            .is_some_and(|local| !local.is_empty() && !local.contains(['@', ' ']))
}

/// The names found in `text`, as (line of the text, line of the list), both counted from 1.
pub fn hits(text: &str, names: &[Name]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for (index, line) in text.lines().enumerate() {
        for name in names.iter().filter(|name| name.is_in(line)) {
            out.push((index + 1, name.line));
        }
    }
    out
}

#[cfg(test)]
mod tests;
