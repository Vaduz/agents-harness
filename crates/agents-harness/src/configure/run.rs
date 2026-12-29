//! `harness config get` and `harness config set`: reading and writing one key of the settings file.
//!
//! The functions take the path of the file and the writer for the output, so the decision table runs them on a temporary file without
//! a process of its own. The exit codes: 0 when the command did what it was asked to (a write, a `--check`, or a value that needed no
//! write), 1 when it stopped with the reason and wrote nothing.

use std::fs;
use std::io::Write;
use std::path::Path;

use super::diff;
use super::keys::{self, Key};
use super::plan::{self, How, Plan, Why};
use super::value;
use crate::config::load::CONFIG_REL;
use crate::config::value::Value;
use crate::msg;

/// The text of the settings file. Fails with the reason when it is missing (the template is placed by `harness init`, not here) or cannot be
/// read.
pub fn read_file(path: &Path) -> Result<String, String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Err(msg!(
            "configure.no_file",
            "{path} が無い。harness init でテンプレートを置いてから書く",
            path = CONFIG_REL
        )),
        Err(err) => Err(crate::reasons::os_error(&err, path)),
    }
}

/// How a value is shown: the TOML text.
pub fn shown(value: &Value) -> String {
    value.toml_inline()
}

/// The sentence of `harness config get`: the value in effect, and whether it is written in the settings or is the default.
pub fn describe(text: &str, key: &Key) -> Result<String, String> {
    let table: toml::Table = text.parse().map_err(|err| crate::reasons::toml_error(&err, text))?;
    let effective = shown(&plan::effective(&table, key));
    Ok(match plan::written(&table, key) {
        None => msg!(
            "configure.get_default",
            "{spec} = {value}（既定値）",
            spec = key.spec(),
            value = effective
        ),
        Some(raw) => match value::check(key, &raw) {
            Ok(()) => msg!(
                "configure.get_written",
                "{spec} = {value}（設定に書かれた値）",
                spec = key.spec(),
                value = effective
            ),
            Err(why) => msg!(
                "configure.get_ignored",
                "{spec} = {value}（既定値。設定に書かれた値 {written} は読まれない: {why}）",
                spec = key.spec(),
                value = effective,
                written = value::literal(&raw),
                why = why
            ),
        },
    })
}

/// `harness config get <spec>`.
pub fn get(path: &Path, spec: &str, out: &mut dyn Write) -> i32 {
    let key = match keys::resolve(spec) {
        Ok(key) => key,
        Err(why) => return refuse(&why),
    };
    // A missing file reads as the defaults: the question has an answer.
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(err) => return refuse(&crate::reasons::os_error(&err, path)),
    };
    match describe(&text, &key) {
        Ok(line) => {
            let _ = writeln!(out, "{line}");
            0
        }
        Err(why) => refuse(&why),
    }
}

/// Prints the reason on standard error, and the exit code 1.
pub fn refuse(why: &str) -> i32 {
    eprintln!("{why}");
    1
}

/// The sentence for a value that needs no write.
pub fn unchanged_line(key: &Key, why: Why) -> String {
    match why {
        Why::SameAsWritten => msg!(
            "configure.unchanged_written",
            "変更なし: {spec} はすでにこの値で書かれている",
            spec = key.spec()
        ),
        Why::SameAsDefault => msg!(
            "configure.unchanged_default",
            "変更なし: {spec} は書かれていないが、この値は既定値（{default}）と同じ。既定値は設定ファイルのコメントの行にある",
            spec = key.spec(),
            default = shown(&key.default)
        ),
    }
}

/// The sentence for what was done to the line of a key.
pub fn done_line(key: &Key, how: How) -> String {
    match how {
        How::Added => msg!("configure.done_added", "{spec}: 行を追加する", spec = key.spec()),
        How::Replaced => msg!("configure.done_replaced", "{spec}: 値を置き換える", spec = key.spec()),
        How::Removed => msg!(
            "configure.done_removed",
            "{spec}: 既定値にするので、行を削除する（行が無ければ既定値になる）",
            spec = key.spec()
        ),
    }
}

/// Prints the changed lines between two texts, under the path of the file.
pub fn show_diff(old: &str, new: &str, out: &mut dyn Write) {
    let _ = writeln!(out, "--- {CONFIG_REL}");
    for line in diff::lines(old, new) {
        let _ = writeln!(out, "{} {:>4}  {}", line.mark, line.number, line.text);
    }
}

/// Writes the settings file.
pub fn write_file(path: &Path, text: &str) -> Result<(), String> {
    fs::write(path, text).map_err(|err| crate::reasons::os_error(&err, path))
}

/// `harness config set <spec> <text> [--check]`. `declined` is whether the clone declined the settings unit (`plan::declined`).
pub fn set(path: &Path, spec: &str, text: &str, check: bool, declined: bool, out: &mut dyn Write) -> i32 {
    let outcome = keys::resolve(spec)
        .and_then(|key| value::parse(&key, text).map(|new| (key, new)))
        .and_then(|(key, new)| {
            let old = read_file(path)?;
            let plan = plan::plan(&old, &key, &new, declined)?;
            Ok((key, old, plan))
        });
    let (key, old, decided) = match outcome {
        Ok(found) => found,
        Err(why) => return refuse(&why),
    };
    match decided {
        Plan::Unchanged(why) => {
            let _ = writeln!(out, "{}", unchanged_line(&key, why));
            0
        }
        Plan::Changed { text: new, how } => {
            let _ = writeln!(out, "{}", done_line(&key, how));
            show_diff(&old, &new, out);
            if check {
                let _ = writeln!(out, "{}", msg!("configure.check_only", "--check のため、書かない"));
                return 0;
            }
            match write_file(path, &new) {
                Ok(()) => {
                    let _ = writeln!(out, "{}", msg!("configure.wrote", "書いた: {path}", path = CONFIG_REL));
                    0
                }
                Err(why) => refuse(&why),
            }
        }
    }
}

#[cfg(test)]
mod tests;
