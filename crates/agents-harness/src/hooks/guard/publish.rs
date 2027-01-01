//! Stops a `gh` command that would send a name that must not be published, and a push that skips the hook which checks
//! the commits (→ docs/decisions/guard.md#公開しない名前を含む-gh-の書き込みは実行の前に止める). It applies with `[guard]
//! private_names = true` on a machine that has the list, and the override does not lift it.
//!
//! `plan` reads the command line only. The list and the files the command sends are read by `worktree::read`, and
//! `check` decides from those facts.

pub mod gh;
pub mod resolve;
pub mod shell;

#[cfg(test)]
mod tests;

use super::common::{self, Guard, Verdict};
use super::{git, wrappers};
use crate::msg;
use crate::private_names::{self, List, Name};
use gh::Item;
use resolve::{FileRef, Value, Walk, Why};
use shell::{Part, Script, Word};

/// The number of places a reason lists.
const PLACES: usize = 10;

/// What a command line says about what it publishes.
#[derive(Debug, Default)]
pub struct Plan {
    /// The line has a `gh` command that writes.
    sends: bool,
    /// The line has `git push --no-verify`.
    skips_push_hook: bool,
    values: Vec<Value>,
    emails: Vec<Value>,
    /// Some command takes its text from an editor or a draft.
    unseen: bool,
}

impl Plan {
    /// What is known of each text the line sends.
    pub fn sent(&self) -> &[Value] {
        &self.values
    }

    /// The files to read before deciding.
    pub fn files(&self) -> Vec<FileRef> {
        let mut files: Vec<FileRef> = Vec::new();
        for file in self.values.iter().flat_map(|value| &value.files) {
            match files.iter_mut().find(|known| known.path == file.path) {
                Some(known) => {
                    known.required |= file.required;
                    known.json |= file.json;
                }
                None => files.push(file.clone()),
            }
        }
        files
    }
}

/// The list of the machine, and the content of the files of a plan (None for one that cannot be read).
#[derive(Debug)]
pub struct Published {
    pub names: Result<List, String>,
    pub files: Vec<(FileRef, Option<String>)>,
}

/// None when the line writes nothing the rule is about.
pub fn plan(command: &str, cwd: &str, home: Option<String>) -> Option<Plan> {
    let script = shell::read(command);
    let mut walk = Walk::new(&script, cwd, home);
    let mut plan = Plan::default();
    for index in 0..script.commands.len() {
        inspect(&mut plan, &script, &walk, index);
        walk.step(index);
    }
    (plan.sends || plan.skips_push_hook).then_some(plan)
}

/// A word as the other rules read it: what is filled in by the shell is one mark.
fn cook(word: &[Part]) -> String {
    word.iter()
        .map(|part| match part {
            Part::Text(text) => text.as_str(),
            _ => "\u{1}",
        })
        .collect()
}

/// The program a command runs (never empty), as the other rules read it, and the words of its arguments.
fn program(words: &[Word]) -> Option<(Vec<String>, &[Word])> {
    let cooked: Vec<String> = words.iter().map(|word| cook(word)).collect();
    let skip = cooked
        .iter()
        .take_while(|word| common::CONTROL_WORDS.contains(&word.as_str()))
        .count();
    let program = common::peel(&cooked[skip..]).program;
    let xargs = program.last().map(String::as_str) == Some(wrappers::XARGS_ARGUMENT);
    let count = program.len().saturating_sub(usize::from(xargs));
    (count > 0).then(|| (program, &words[words.len() - count + 1..]))
}

fn inspect(plan: &mut Plan, script: &Script, walk: &Walk, index: usize) {
    let Some((program, args)) = program(&script.commands[index].words) else {
        return;
    };
    match wrappers::name(&program[0]) {
        "gh" => {
            if let Some(write) = gh::write(args) {
                send(plan, walk, index, write);
            }
        }
        "git" => {
            let (sub, args) = git::git_subcommand(&program);
            plan.skips_push_hook |= sub == "push" && args.iter().any(|arg| arg.starts_with("--no-veri"));
        }
        _ => {}
    }
}

/// Adds what one writing command sends.
fn send(plan: &mut Plan, walk: &Walk, index: usize, write: gh::Write) {
    let mut items = write.items;
    if let Some(query) = write.query {
        let value = match &query {
            Item::File(word) => walk.file(word, index),
            Item::Text(word) => walk.word(word),
            _ => Value::hidden(Why::Dynamic),
        };
        // A query without a mutation reads.
        if value.whole().is_some_and(|text| !text.contains("mutation")) {
            return;
        }
        items.push(query);
    }
    plan.sends = true;
    for item in items {
        match item {
            Item::Text(word) => plan.values.push(walk.word(&word)),
            Item::File(word) => plan.values.push(walk.file(&word, index)),
            Item::Input(word) => {
                let mut value = walk.file(&word, index);
                value.files.iter_mut().for_each(|file| file.json = true);
                plan.values.push(value);
            }
            Item::Email(word) => plan.emails.push(walk.word(&word)),
            Item::Unseen => plan.unseen = true,
        }
    }
}

/// Every string of a JSON text, one on a line (the escapes are decoded).
fn strings(json: &str) -> String {
    json_strings(json)
        .iter()
        .flat_map(|text| [text.as_str(), "\n"])
        .collect()
}

/// Every string of a JSON text.
pub fn json_strings(json: &str) -> Vec<String> {
    fn collect(value: &serde_json::Value, out: &mut Vec<String>) {
        match value {
            serde_json::Value::String(text) => out.push(text.clone()),
            serde_json::Value::Array(items) => items.iter().for_each(|item| collect(item, out)),
            serde_json::Value::Object(map) => map.values().for_each(|item| collect(item, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    if let Ok(value) = serde_json::from_str(json) {
        collect(&value, &mut out);
    }
    out
}

/// Where a name was found. The name itself is never written.
fn places(command: &str, plan: &Plan, published: &Published, names: &[Name]) -> Vec<String> {
    let mut places: Vec<String> = private_names::hits(command, names)
        .into_iter()
        .map(|(line, entry)| {
            msg!(
                "guard.publish.place_command",
                "コマンドの {line} 行目（一覧の {entry} 行目）",
                line = line,
                entry = entry
            )
        })
        .collect();
    // A name that only appears once variables are filled in or quoted pieces are joined.
    if places.is_empty() {
        let built = plan.values.iter().chain(&plan.emails);
        places.extend(
            built
                .flat_map(|value| private_names::hits(&value.text, names))
                .map(|(_, entry)| {
                    msg!(
                        "guard.publish.place_built",
                        "コマンドが組み立てる文（一覧の {entry} 行目）",
                        entry = entry
                    )
                }),
        );
    }
    for (file, content) in &published.files {
        let Some(content) = content else { continue };
        let path = private_names::masked(&file.path.display().to_string(), names);
        let found = private_names::hits(content, names);
        places.extend(found.iter().map(|(line, entry)| {
            msg!(
                "guard.publish.place_file",
                "{path} の {line} 行目（一覧の {entry} 行目）",
                path = path,
                line = line,
                entry = entry
            )
        }));
        if found.is_empty() && file.json {
            places.extend(
                private_names::hits(&strings(content), names)
                    .into_iter()
                    .map(|(_, entry)| {
                        msg!(
                            "guard.publish.place_json",
                            "{path} の JSON の文字列（一覧の {entry} 行目）",
                            path = path,
                            entry = entry
                        )
                    }),
            );
        }
    }
    places.dedup();
    places
}

/// Why something that would be sent cannot be read before the command runs.
fn unreadable(plan: &Plan, published: &Published, names: &[Name]) -> Option<String> {
    let hidden = plan.values.iter().chain(&plan.emails).find_map(|value| value.hidden);
    let why = hidden.or_else(|| plan.unseen.then_some(Why::Editor));
    if let Some(why) = why {
        return Some(match why {
            Why::Dynamic => msg!(
                "guard.publish.why_dynamic",
                "コマンドの出力か、コマンドの行で値を与えていない変数を使っている"
            ),
            Why::Path => msg!("guard.publish.why_path", "本文のファイルのパスを決められない"),
            Why::Written => msg!(
                "guard.publish.why_written",
                "本文のファイルを同じ行の別のコマンドや script が書くか書き換えるので、送る中身を読めない。\
                 ファイルを書くほうを先に単独の呼び出しで実行し、その後の呼び出しで gh を実行する"
            ),
            Why::Stdin => msg!("guard.publish.why_stdin", "標準入力の中身がコマンドの行に無い"),
            Why::Editor => msg!(
                "guard.publish.why_editor",
                "エディタか、保存した下書きから文を取る指定がある"
            ),
        });
    }
    let missing = published
        .files
        .iter()
        .find(|(file, content)| file.required && content.is_none())?;
    Some(msg!(
        "guard.publish.why_missing",
        "本文のファイル {path} を読めない",
        path = private_names::masked(&missing.0.path.display().to_string(), names)
    ))
}

pub fn check(guard: &Guard, command: &str, plan: &Plan) -> Verdict {
    let Some(published) = guard.facts.published() else {
        return Ok(());
    };
    let names = match &published.names {
        Err(why) => return guard.deny(why.clone()),
        Ok(List::Nothing(_)) => return Ok(()),
        Ok(List::Names(names)) => names,
    };
    if plan.skips_push_hook {
        return guard.deny(msg!(
            "guard.publish.no_verify",
            "`git push --no-verify` は、公開しない名前とアドレスを確認する pre-push のフックが実行されないので止めた。\
             `--no-verify` を付けずに `git push` を実行する。"
        ));
    }
    if !plan.sends {
        return Ok(());
    }
    let found = places(command, plan, published, names);
    if !found.is_empty() {
        let mut listed = found.iter().take(PLACES).cloned().collect::<Vec<_>>().join(", ");
        if found.len() > PLACES {
            listed.push_str(&msg!(
                "guard.publish.more",
                " ほか {count} か所",
                count = found.len() - PLACES
            ));
        }
        return guard.deny(msg!(
            "guard.publish.found",
            "GitHub へ送る文に、公開しない名前の一覧に当たる語があるので止めた: {places}。語は表示しない。該当の行を書き直してから、もう一度実行する。",
            places = listed
        ));
    }
    if let Some(why) = unreadable(plan, published, names) {
        return guard.deny(msg!(
            "guard.publish.unreadable",
            "GitHub へ送る文を実行の前に読めないので止めた: {why}。\
             本文は先にファイルに書き、`--body-file <パス>`（release は `--notes-file`、`gh api` は `-F <キー>=@<パス>`）で、パスをそのまま書いて渡す。",
            why = why
        ));
    }
    let address = plan.emails.iter().filter_map(Value::whole);
    if address.into_iter().any(|text| !private_names::is_noreply(text)) {
        return guard.deny(msg!(
            "guard.publish.email",
            "`--author-email` に指定できるのは GitHub の noreply のアドレス（`<ID>+<ユーザ名>@users.noreply.github.com`）だけなので止めた。\
             そのアドレスを指定して実行する。"
        ));
    }
    Ok(())
}
