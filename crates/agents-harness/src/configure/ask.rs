//! `harness config` without arguments: asks about the keys of `keys::ASKED` one by one and writes the answers.
//!
//! It asks only when standard input is a terminal, so that nothing waits for an answer where an agent or CI runs it (the same rule as
//! `init`; → docs/decisions/template.md#init-は段階ごとに印をつけて出し基点の無い-seed-は端末でだけ聞く). Each key is shown with the value in
//! effect, the default and what the key means; an empty answer keeps the value in effect. The answers are applied to the text one after
//! another, the changed lines are shown, and the file is written once, after the person confirms (`--check` shows and stops).

use std::io::{BufRead, Write};
use std::path::Path;

use super::keys::{self, ASKED, Key};
use super::plan::{self, Plan};
use super::run::{done_line, read_file, refuse, show_diff, shown, unchanged_line, write_file};
use super::value;
use crate::config::load::CONFIG_REL;
use crate::config::value::Value;
use crate::msg;

/// Reads one line of the answer. None at the end of the input.
fn read_line(input: &mut dyn BufRead) -> Option<String> {
    let mut line = String::new();
    match input.read_line(&mut line) {
        Ok(count) if count > 0 => Some(line.trim().to_string()),
        _ => None,
    }
}

/// The answer as the text of a value: a bool key also takes `y` / `n` and `yes` / `no`.
fn answer_text(key: &Key, answer: &str) -> String {
    if matches!(key.default, Value::Bool(_)) {
        match answer.to_lowercase().as_str() {
            "y" | "yes" => return "true".to_string(),
            "n" | "no" => return "false".to_string(),
            _ => {}
        }
    }
    answer.to_string()
}

/// Shows a key: what it means, the value in effect and the default.
fn show_key(key: &Key, text: &str, number: usize, total: usize, out: &mut dyn Write) {
    let table: toml::Table = text.parse().unwrap_or_default();
    let source = if plan::written(&table, key).is_some() {
        msg!("configure.source_written", "設定に書かれた値")
    } else {
        msg!("configure.source_default", "既定値")
    };
    let _ = writeln!(out);
    let _ = writeln!(out, "[{number}/{total}] {}", key.spec());
    let _ = writeln!(out, "  {}", keys::meaning(&key.spec()));
    let _ = writeln!(
        out,
        "  {}",
        msg!(
            "configure.current",
            "現在の値: {value}（{source}）",
            value = shown(&plan::effective(&table, key)),
            source = source
        )
    );
    let _ = writeln!(
        out,
        "  {}",
        msg!("configure.default", "既定値: {value}", value = shown(&key.default))
    );
}

/// Asks about one key until the answer is empty, is understood, or the input ends. Returns the text after the answer, and whether the
/// input ended.
fn ask_key(key: &Key, text: &str, declined: bool, input: &mut dyn BufRead, out: &mut dyn Write) -> (String, bool) {
    loop {
        let _ = write!(
            out,
            "{}",
            msg!("configure.prompt", "新しい値（空なら現在の値のまま）: ")
        );
        let _ = out.flush();
        let Some(answer) = read_line(input) else {
            let _ = writeln!(out);
            return (text.to_string(), true);
        };
        if answer.is_empty() {
            return (text.to_string(), false);
        }
        let decided =
            value::parse(key, &answer_text(key, &answer)).and_then(|new| plan::plan(text, key, &new, declined));
        match decided {
            Ok(Plan::Unchanged(why)) => {
                let _ = writeln!(out, "{}", unchanged_line(key, why));
                return (text.to_string(), false);
            }
            Ok(Plan::Changed { text: next, how }) => {
                let _ = writeln!(out, "{}", done_line(key, how));
                return (next, false);
            }
            Err(why) => {
                let _ = writeln!(out, "{why}");
            }
        }
    }
}

/// Runs the dialogue on the file at `path`. `terminal` is whether standard input is a terminal; `check` shows the changed lines and
/// writes nothing. `declined` is whether the clone declined the settings unit.
pub fn run(
    path: &Path,
    terminal: bool,
    check: bool,
    declined: bool,
    input: &mut dyn BufRead,
    out: &mut dyn Write,
) -> i32 {
    if !terminal {
        return refuse(&msg!(
            "configure.not_terminal",
            "標準入力がターミナルでないので、聞かない（エージェントや CI が実行したときに、答えを待って停止しないようにするため）。1 つのキーは harness config get <節>.<キー> で読み、harness config set <節>.<キー> <値> で書く"
        ));
    }
    let original = match read_file(path) {
        Ok(text) => text,
        Err(why) => return refuse(&why),
    };
    if let Err(err) = original.parse::<toml::Table>() {
        return refuse(&crate::reasons::toml_error(&err, &original));
    }
    let _ = writeln!(
        out,
        "{}",
        msg!(
            "configure.intro",
            "設定ファイル（{path}）を書く。キーごとに、現在の値・既定値・意味を表示する。空の答えは現在の値のまま",
            path = CONFIG_REL
        )
    );
    let mut text = original.clone();
    for (index, spec) in ASKED.iter().enumerate() {
        let Ok(key) = keys::resolve(spec) else { continue };
        show_key(&key, &text, index + 1, ASKED.len(), out);
        let (next, ended) = ask_key(&key, &text, declined, input, out);
        text = next;
        if ended {
            let _ = writeln!(
                out,
                "{}",
                msg!("configure.input_ended", "入力が終わったので、ここまでの答えで進める")
            );
            break;
        }
    }
    finish(path, &original, &text, check, input, out)
}

/// Shows the changed lines and, after the confirmation, writes the file.
fn finish(path: &Path, original: &str, text: &str, check: bool, input: &mut dyn BufRead, out: &mut dyn Write) -> i32 {
    let _ = writeln!(out);
    if text == original {
        let _ = writeln!(
            out,
            "{}",
            msg!("configure.nothing_changed", "変更なし。ファイルは書かない")
        );
        return 0;
    }
    show_diff(original, text, out);
    if check {
        let _ = writeln!(out, "{}", msg!("configure.check_only", "--check のため、書かない"));
        return 0;
    }
    let _ = write!(out, "{}", msg!("configure.confirm", "この変更を書く [Y/n]: "));
    let _ = out.flush();
    match read_line(input).map(|answer| answer.to_lowercase()) {
        Some(answer) if answer.is_empty() || answer == "y" || answer == "yes" => match write_file(path, text) {
            Ok(()) => {
                let _ = writeln!(out, "{}", msg!("configure.wrote", "書いた: {path}", path = CONFIG_REL));
                0
            }
            Err(why) => refuse(&why),
        },
        Some(_) => {
            let _ = writeln!(out, "{}", msg!("configure.declined", "書かない"));
            0
        }
        None => {
            let _ = writeln!(
                out,
                "{}",
                msg!("configure.confirm_ended", "\n入力が終わって確認できないので、書かない")
            );
            0
        }
    }
}

#[cfg(test)]
mod tests;
