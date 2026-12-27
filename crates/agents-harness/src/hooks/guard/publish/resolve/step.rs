//! What a command does to the state of the line: assignments, `cd`, and the files it writes.

use std::path::PathBuf;

use super::{Target, Value, Walk, Why, Written, literal_start};
use crate::hooks::guard::publish::gh::{literal, strip};
use crate::hooks::guard::publish::shell::{Command, Part, Redirect, Word};

impl Walk<'_> {
    /// Takes in what the command at `index` does to the variables, the directory and the files.
    pub fn step(&mut self, index: usize) {
        let script = self.script;
        let command = &script.commands[index];
        self.rewrites(index, command);
        self.writes(index, command);
        let Some(first) = command.words.first() else {
            return;
        };
        match literal(first) {
            Some("cd" | "pushd") => {
                let target = command.words[1..]
                    .iter()
                    .find(|word| !literal(word).is_some_and(|text| text.starts_with('-') && text.len() > 1));
                self.cwd = match target {
                    Some(word) => self.path(word),
                    None => self.home.as_ref().map(PathBuf::from),
                };
            }
            Some("popd") => self.cwd = None,
            Some("export" | "local" | "readonly" | "declare" | "typeset") => {
                for word in &command.words[1..] {
                    self.assign(word);
                }
            }
            Some("read" | "for" | "unset") => {
                let names = command.words[1..].iter().filter_map(|word| literal(word));
                for name in names.take_while(|name| *name != "in") {
                    self.vars.insert(name.to_string(), Value::hidden(Why::Dynamic));
                }
            }
            // Assignments in front of a command are only for that command.
            _ if command.words.iter().all(|word| assignment(word).is_some()) => {
                for word in &command.words {
                    self.assign(word);
                }
            }
            _ => {}
        }
    }

    fn assign(&mut self, word: &[Part]) {
        let Some((name, skip)) = assignment(word) else {
            return;
        };
        let rest = strip(word, skip);
        let mut value = self.word(&rest);
        let tilde = literal_start(&rest).is_some_and(|text| text.starts_with("~/"));
        if let (true, Some(home)) = (tilde, &self.home) {
            value.text.replace_range(..1, home);
        }
        if name.ends_with('+') {
            value = Value::hidden(Why::Dynamic);
        }
        self.vars.insert(name.trim_end_matches('+').to_string(), value);
    }

    /// Records the files the command writes: its redirections, and the arguments of `tee`.
    fn writes(&mut self, index: usize, command: &Command) {
        let mut targets: Vec<(Word, bool)> = command
            .redirects
            .iter()
            .filter_map(|redirect| match redirect {
                Redirect::To(word, append) => Some((word.clone(), *append)),
                _ => None,
            })
            .collect();
        let tee = command.words.first().and_then(|word| literal(word)) == Some("tee");
        if tee {
            let args = command.words[1..].iter();
            let append = command
                .words
                .iter()
                .any(|word| matches!(literal(word), Some("-a" | "--append")));
            targets.extend(
                args.filter(|word| !literal(word).is_some_and(|text| text.starts_with('-')))
                    .map(|word| (word.clone(), append)),
            );
        }
        for (word, append) in targets {
            if literal(&word) == Some("/dev/null") {
                continue;
            }
            let mut value = Value::default();
            if append {
                value = self.file(&word, index);
                value.files.iter_mut().for_each(|file| file.required = false);
            }
            value.add(self.output(index));
            let path = self.path(&word);
            self.written.push(Written {
                target: Target::File { word, path },
                value,
            });
        }
    }
}

/// `name=…`: the name, and where the value begins.
fn assignment(word: &[Part]) -> Option<(&str, usize)> {
    let text = literal_start(word)?;
    let (name, _) = text.split_once('=')?;
    let plain = name.trim_end_matches('+');
    let valid = plain.starts_with(|ch: char| ch.is_ascii_alphabetic() || ch == '_')
        && plain.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_');
    valid.then_some((name, name.len() + 1))
}
