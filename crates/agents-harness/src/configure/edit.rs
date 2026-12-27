//! Editing the text of the settings file: replacing, adding or removing the line of one key, and nothing else.
//!
//! The editor reads lines, not TOML, so that every other byte of the file (comments, the order, the spacing, the line ending, the
//! last newline) stays as it was. It knows the shape the template produces (`[section]` headings, `key = value` lines, `#` comments) and
//! the multi-line array. What it does not know (an inline table, a dotted key written under another heading, a quoted key) is not guessed:
//! the result is read back with the `toml` crate and compared with the old text (`verify`), and anything but "only that key changed" is
//! refused, with nothing written (→ docs/decisions/config.md#harness-config-は設定を対話と-get--set-で書き聞くキーはコードの-1-か所に置く).

use regex::Regex;

use super::keys::Key;
use super::value;
use crate::msg;

/// What to do with the line of the key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// Write this value (the TOML text, as `value::literal` makes it).
    Set(String),
    /// Remove the line, so that the key falls back to its default.
    Remove,
}

/// The patterns that tell the lines apart, built once for a run.
struct Shapes {
    header: Regex,
    array_header: Regex,
    commented_header: Regex,
    key: Regex,
    commented_key: Regex,
}

impl Shapes {
    fn new() -> Shapes {
        let name = r"[A-Za-z0-9_\-]+(?:\s*\.\s*[A-Za-z0-9_\-]+)*";
        let build = |pattern: String| Regex::new(&pattern).expect("regex");
        Shapes {
            header: build(r"^\s*\[\s*([^\[\]]+?)\s*\]\s*(?:#.*)?$".to_string()),
            array_header: build(r"^\s*\[\[".to_string()),
            commented_header: build(r"^\s*#\s*\[\s*([^\[\]=]+?)\s*\]\s*$".to_string()),
            key: build(format!(r"^(\s*)({name})(\s*=\s*)(.*)$")),
            commented_key: build(format!(r"^\s*#\s*({name})\s*=")),
        }
    }
}

/// The text without spaces (`git . pre_commit` → `git.pre_commit`), the form names are compared in.
fn squeeze(text: &str) -> String {
    text.chars().filter(|ch| !ch.is_whitespace()).collect()
}

/// The line without its line ending.
fn body(line: &str) -> &str {
    line.trim_end_matches(['\n', '\r'])
}

/// Whether `text` is a TOML value.
fn is_value(text: &str) -> bool {
    toml::from_str::<toml::Table>(&format!("x = {text}")).is_ok()
}

/// The last line of the value that starts on line `start` (after `offset` bytes of that line), which may continue on the next lines
/// (a multi-line array or string).
fn value_end(lines: &[String], start: usize, offset: usize) -> Option<usize> {
    let mut joined = lines[start][offset..].to_string();
    for (end, line) in lines.iter().enumerate().skip(start).take(200) {
        if end > start {
            joined.push_str(line);
        }
        if is_value(&joined) {
            return Some(end);
        }
    }
    None
}

/// Where the line of a key is.
struct Found {
    start: usize,
    end: usize,
    /// The bytes of the first line up to the value (the indent, the key as written, ` = `).
    prefix: String,
    /// From the value to the end of the last line, with the line endings.
    rest: String,
}

/// What the scan found in the file.
#[derive(Default)]
struct Scan {
    /// The key's own line, if it is written.
    written: Option<Found>,
    /// The line of the heading of the key's table, if it is written (not commented).
    heading: Option<usize>,
    /// The last line of the last key written in that table.
    last_key: Option<usize>,
    /// The commented line of the key, if there is one (`# max_workers = 4`).
    commented: Option<usize>,
}

fn scan(lines: &[String], key: &Key, shapes: &Shapes) -> Result<Scan, String> {
    let (table, name) = key.place();
    let (mut current, mut current_any): (Option<String>, Option<String>) = (None, None);
    let mut found = Scan::default();
    let mut index = 0;
    while index < lines.len() {
        let line = body(&lines[index]);
        if shapes.array_header.is_match(line) {
            current = Some("[[".to_string());
            current_any.clone_from(&current);
        } else if let Some(caps) = shapes.header.captures(line) {
            current = Some(squeeze(&caps[1]));
            current_any.clone_from(&current);
            if current.as_deref() == Some(table.as_str()) && found.heading.is_none() {
                found.heading = Some(index);
            }
        } else if let Some(caps) = shapes.commented_header.captures(line) {
            current_any = Some(squeeze(&caps[1]));
        } else if let Some(caps) = shapes.key.captures(line) {
            let (written, offset) = (squeeze(&caps[2]), caps[1].len() + caps[2].len() + caps[3].len());
            let mine = (current.as_deref() == Some(table.as_str()) && written == name)
                || (current.as_deref() == Some(key.section) && written == key.path);
            let end = match value_end(lines, index, offset) {
                Some(end) => end,
                None if mine => {
                    return Err(msg!(
                        "configure.unreadable_line",
                        "{line} 行目の値を読めない。設定のファイルを手で直す",
                        line = index + 1
                    ));
                }
                None => index,
            };
            if current.as_deref() == Some(table.as_str()) {
                found.last_key = Some(end);
            }
            if mine && found.written.is_none() {
                found.written = Some(Found {
                    start: index,
                    end,
                    prefix: lines[index][..offset].to_string(),
                    rest: format!("{}{}", &lines[index][offset..], lines[index + 1..=end].concat()),
                });
            }
            index = end;
        } else if let Some(caps) = shapes.commented_key.captures(line) {
            let written = squeeze(&caps[1]);
            let mine = written == name || written == key.path;
            if mine && current_any.as_deref() == Some(table.as_str()) && found.commented.is_none() {
                found.commented = Some(index);
            }
        }
        index += 1;
    }
    Ok(found)
}

/// The line `existing` with its value replaced by `literal`. A comment after the value is kept as it was.
fn replaced(existing: &Found, literal: &str) -> String {
    let rest = existing.rest.as_str();
    let value_end = rest
        .char_indices()
        .map(|(at, _)| at)
        .chain(std::iter::once(rest.len()))
        .filter(|at| {
            let after = rest[*at..].trim_start();
            after.is_empty() || after.starts_with('#')
        })
        .find(|at| is_value(&rest[..*at]))
        .map_or(rest.len(), |at| rest[..at].trim_end().len());
    format!("{}{literal}{}", existing.prefix, &rest[value_end..])
}

/// Makes sure the last line ends with the line ending, so that a line can be added after it.
fn end_with_eol(lines: &mut [String], eol: &str) {
    if let Some(last) = lines.last_mut()
        && !last.ends_with('\n')
    {
        last.push_str(eol);
    }
}

/// The new lines of the file after `change`, or the reason the shape of the file cannot be edited.
fn edited(text: &str, key: &Key, change: &Change) -> Result<Vec<String>, String> {
    let mut lines: Vec<String> = text.split_inclusive('\n').map(str::to_string).collect();
    let eol = if lines.first().is_some_and(|line| line.ends_with("\r\n")) {
        "\r\n"
    } else {
        "\n"
    };
    let (table, name) = key.place();
    let found = scan(&lines, key, &Shapes::new())?;
    match (change, found.written) {
        (Change::Remove, None) => {}
        (Change::Remove, Some(existing)) => {
            lines.drain(existing.start..=existing.end);
        }
        (Change::Set(literal), Some(existing)) => {
            let line = replaced(&existing, literal);
            lines.splice(existing.start..=existing.end, [line]);
        }
        (Change::Set(literal), None) => {
            end_with_eol(&mut lines, eol);
            let line = format!("{name} = {literal}{eol}");
            match (found.heading, found.commented) {
                (Some(heading), _) => {
                    let at = found.last_key.unwrap_or(heading) + 1;
                    lines.insert(at, line);
                }
                (None, Some(commented)) => {
                    lines.splice(commented + 1..commented + 1, [format!("[{table}]{eol}"), line]);
                }
                (None, None) => {
                    if lines.last().is_some_and(|last| !body(last).trim().is_empty()) {
                        lines.push(eol.to_string());
                    }
                    lines.push(format!("[{table}]{eol}"));
                    lines.push(line);
                }
            }
        }
    }
    Ok(lines)
}

/// The table without the tables that hold nothing (a heading with no key and a dotted key's table are the same thing once read).
fn pruned(table: &toml::Table) -> toml::Table {
    let mut out = toml::Table::new();
    for (key, value) in table {
        match value {
            toml::Value::Table(inner) => {
                let inner = pruned(inner);
                if !inner.is_empty() {
                    out.insert(key.clone(), toml::Value::Table(inner));
                }
            }
            other => {
                out.insert(key.clone(), other.clone());
            }
        }
    }
    out
}

/// Reads the new text back and checks that only the key changed: the text is TOML, and it holds what the old text held with that
/// key set to the new value (or removed). Anything else is refused with the reason.
pub fn verify(old: &str, new: &str, key: &Key, change: &Change) -> Result<(), String> {
    let old_table: toml::Table = old.parse().map_err(|err| crate::reasons::toml_error(&err, old))?;
    let new_table: toml::Table = new.parse().map_err(|err| {
        msg!(
            "configure.result_not_toml",
            "書いた結果が TOML として読めない（{why}）。設定のファイルを手で直す",
            why = crate::reasons::toml_error(&err, new)
        )
    })?;
    let mut expected = old_table;
    let path = format!("{}.{}", key.section, key.path);
    match change {
        Change::Set(literal) => {
            let set = toml::from_str::<toml::Table>(&format!("x = {literal}"))
                .ok()
                .and_then(|mut table| table.remove("x"))
                .ok_or_else(|| literal.clone())?;
            value::insert_path(&mut expected, &path, set);
        }
        Change::Remove => value::remove_path(&mut expected, &path),
    }
    if pruned(&expected) == pruned(&new_table) {
        Ok(())
    } else {
        Err(msg!(
            "configure.not_only_the_key",
            "{spec} の行だけを変える形にならない（インライン表・別の見出しの下のドットつきのキー・引用符つきのキーなど、手で書かれた形のため）。何も書かない。設定のファイルを手で直す",
            spec = key.spec()
        ))
    }
}

/// The text of the file after `change` to `key`, with every other byte as it was. Fails with the reason, and writes nothing, when the
/// file cannot be edited in that shape.
pub fn apply(text: &str, key: &Key, change: &Change) -> Result<String, String> {
    let new = edited(text, key, change)?.concat();
    verify(text, &new, key, change)?;
    Ok(new)
}

#[cfg(test)]
mod tests;
