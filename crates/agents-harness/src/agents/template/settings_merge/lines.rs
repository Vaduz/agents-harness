//! A settings file as a list of items: table headings and keys, each commented or not, and the other lines. A key whose
//! value is written over several lines is one item.
//!
//! `config::commented` reads commented lines of the same files for another purpose (which key has a line). The test
//! below ties the two: what it reads as a commented key, this reads as a key.

use std::sync::LazyLock;

use regex::Regex;

/// What a line is found by in another version of the file.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Slot {
    /// A table heading (the path of the table).
    Head(Vec<String>),
    /// A key (the path of the table it stands under, followed by the path of the key).
    Key(Vec<String>),
}

/// A heading, a key, or one other line. `text` keeps the newlines.
#[derive(Debug)]
pub(super) struct Item<'a> {
    pub(super) slot: Option<Slot>,
    pub(super) text: &'a str,
}

impl Item<'_> {
    /// Whether the line is a comment (a commented heading or key included).
    pub(super) fn commented(&self) -> bool {
        self.text.trim_start().starts_with('#')
    }
}

/// `key =` at the head of a line: bare, quoted and dotted keys.
static KEY: LazyLock<Regex> = LazyLock::new(|| {
    let part = r#"(?:"(?:[^"\\]|\\.)*"|'[^']*'|[A-Za-z0-9_-]+)"#;
    Regex::new(&format!(r"^({part}(?:\s*\.\s*{part})*)\s*=")).expect("regex")
});

/// The items of `text`. None if a line that is not a comment is neither a heading nor a key with a value.
pub(super) fn items(text: &str) -> Option<Vec<Item<'_>>> {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let mut reader = Reader::default();
    let mut out = Vec::new();
    let (mut index, mut start) = (0, 0);
    while index < lines.len() {
        let (slot, used) = reader.read(&lines[index..])?;
        let end = start + lines[index..index + used].iter().map(|line| line.len()).sum::<usize>();
        out.push(Item {
            slot,
            text: &text[start..end],
        });
        (index, start) = (index + used, end);
    }
    Some(out)
}

/// What is carried from one line to the next.
#[derive(Default)]
struct Reader {
    /// The table the last heading names, commented or not.
    table: Vec<String>,
    /// How many array-of-tables headings have been read, to tell their entries apart.
    entries: usize,
}

impl Reader {
    /// The slot of the item at the head of `lines`, and how many lines it takes.
    fn read(&mut self, lines: &[&str]) -> Option<(Option<Slot>, usize)> {
        let line = lines[0].trim();
        let (commented, body) = match line.strip_prefix('#') {
            Some(rest) => (true, rest.strip_prefix(' ').unwrap_or(rest)),
            None => (false, line),
        };
        if let Some((path, array)) = heading(body) {
            self.table.clone_from(&path);
            if array {
                self.entries += 1;
                self.table.push(format!("[{}]", self.entries));
            }
            return Some((Some(Slot::Head(self.table.clone())), 1));
        }
        if let Some(found) = KEY.captures(body) {
            // A commented key is one line; a value written over several lines is read until it parses.
            let used = if commented {
                usize::from(parses(body))
            } else {
                (1..=lines.len()).find(|used| parses(&lines[..*used].concat()))?
            };
            if used > 0 {
                let mut path = self.table.clone();
                path.extend(key_path(&found[1])?);
                return Some((Some(Slot::Key(path)), used));
            }
        }
        (commented || line.is_empty()).then_some((None, 1))
    }
}

fn parses(text: &str) -> bool {
    text.parse::<toml::Table>().is_ok()
}

/// The path of a `[table]` or `[[table]]` heading, and whether it is the second form.
fn heading(body: &str) -> Option<(Vec<String>, bool)> {
    if !body.starts_with('[') {
        return None;
    }
    let mut table = body.parse::<toml::Table>().ok()?;
    let mut path = Vec::new();
    loop {
        let (name, value) = table.into_iter().next()?;
        path.push(name);
        match value {
            toml::Value::Table(inner) if inner.is_empty() => return Some((path, false)),
            toml::Value::Table(inner) => table = inner,
            _ => return Some((path, true)),
        }
    }
}

/// The path of a key as written (`a`, `"a.b"`, `a.b`).
fn key_path(key: &str) -> Option<Vec<String>> {
    let mut table = format!("{key} = 0").parse::<toml::Table>().ok()?;
    let mut path = Vec::new();
    loop {
        let (name, value) = table.into_iter().next()?;
        path.push(name);
        match value {
            toml::Value::Table(inner) => table = inner,
            _ => return Some(path),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slots(text: &str) -> Option<Vec<Option<Slot>>> {
        Some(items(text)?.into_iter().map(|item| item.slot).collect())
    }

    fn head(path: &[&str]) -> Option<Slot> {
        Some(Slot::Head(path.iter().map(ToString::to_string).collect()))
    }

    fn key(path: &[&str]) -> Option<Slot> {
        Some(Slot::Key(path.iter().map(ToString::to_string).collect()))
    }

    #[test]
    fn headings_and_keys_are_read_commented_or_not() {
        // Passing examples: a heading names the table of the keys under it, and quoted and dotted keys keep their path.
        assert_eq!(
            slots("# [git.pre_commit]\n#steps = []\n[\"a b\"]\n\"x.y\" = 1\nc.d = 2\n").unwrap(),
            [
                head(&["git", "pre_commit"]),
                key(&["git", "pre_commit", "steps"]),
                head(&["a b"]),
                key(&["a b", "x.y"]),
                key(&["a b", "c", "d"]),
            ]
        );
        // Failing examples: prose, an indented example and a value that is not TOML are other lines.
        assert_eq!(
            slots("# [schedule] has no requests.\n#     [[config]]\n# docs_only = true runs it too.\n\n").unwrap(),
            [None, None, None, None]
        );
    }

    #[test]
    fn a_value_over_several_lines_is_one_item() {
        // Passing example: the lines up to the closing bracket, a comment inside included.
        let text = "steps = [\n  # why\n  \"a\",\n]\nnext = 1\n";
        let found = items(text).unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].text, "steps = [\n  # why\n  \"a\",\n]\n");
        // Failing examples: a value that never closes and a line that is nothing of the form give no items.
        assert!(items("steps = [\n  \"a\",\n").is_none());
        assert!(items("just words\n").is_none());
    }

    #[test]
    fn the_entries_of_an_array_of_tables_are_told_apart() {
        let found = slots("[[config]]\nexpect = \"ask\"\n[[config]]\nexpect = \"ask\"\n").unwrap();
        assert_eq!(found[1], key(&["config", "[1]", "expect"]));
        assert_eq!(found[3], key(&["config", "[2]", "expect"]));
    }

    // The two readers of commented lines agree on the bundled seeds: every row that T09 reads as a commented key is a
    // key here, in both languages.
    #[test]
    fn every_commented_row_of_the_seeds_is_read_as_a_key() {
        for seed in [
            include_str!("../../../../../../src/agents_harness/template/.config/agent-harness.toml.seed"),
            include_str!("../../../../../../src/agents_harness/locales/en/template/.config/agent-harness.toml.seed"),
        ] {
            let rows: usize = crate::config::commented::commented_tables(seed)
                .iter()
                .map(|(_, rows)| rows.len())
                .sum();
            let keys = items(seed)
                .unwrap()
                .iter()
                .filter(|item| matches!(item.slot, Some(Slot::Key(_))) && item.text.starts_with('#'))
                .count();
            assert_eq!(keys, rows);
        }
    }
}
