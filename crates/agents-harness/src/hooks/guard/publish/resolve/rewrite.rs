//! Commands of the line that change a file which a later command sends. The guard reads files before the line runs, so
//! what such a command leaves in one cannot be compared, except what `sed -i` puts in from the line itself.

use std::path::PathBuf;

use super::{Target, Value, Walk, Why, Written, literal_start};
use crate::hooks::guard::git;
use crate::hooks::guard::publish::gh::{literal, strip};
use crate::hooks::guard::publish::program;
use crate::hooks::guard::publish::shell::{Command, Word};

mod script;
mod sed;

/// Commands that only read the files they are given. `tee` is followed as a writer of its own.
const READERS: &[&str] = &[
    ":",
    "[",
    "[[",
    "base64",
    "basename",
    "cat",
    "cd",
    "chmod",
    "cksum",
    "cmp",
    "column",
    "comm",
    "cut",
    "date",
    "declare",
    "diff",
    "dirname",
    "du",
    "echo",
    "egrep",
    "export",
    "false",
    "fgrep",
    "file",
    "for",
    "grep",
    "head",
    "jq",
    "less",
    "local",
    "ls",
    "md5sum",
    "mkdir",
    "more",
    "nl",
    "od",
    "popd",
    "printf",
    "pushd",
    "read",
    "readlink",
    "readonly",
    "realpath",
    "rg",
    "rm",
    "set",
    "sha1sum",
    "sha256sum",
    "sleep",
    "stat",
    "tail",
    "tee",
    "test",
    "touch",
    "tr",
    "true",
    "typeset",
    "unset",
    "wc",
    "which",
];

/// Subcommands of git that leave the files of the working tree as they are.
const GIT_READERS: &[&str] = &[
    "add",
    "blame",
    "cat-file",
    "commit",
    "diff",
    "fetch",
    "grep",
    "hash-object",
    "log",
    "ls-files",
    "push",
    "rev-list",
    "rev-parse",
    "show",
    "status",
];

/// The flags of `args` that are written as they are.
fn flags(args: &[Word]) -> impl Iterator<Item = &str> {
    args.iter()
        .filter_map(|word| literal_start(word))
        .filter(|text| text.starts_with('-') && text.len() > 1)
}

/// Whether one of `args` is the short flag `short` (alone or in a cluster) or the long flag `long`.
fn has(args: &[Word], short: char, long: &str) -> bool {
    flags(args).any(|flag| {
        if flag.starts_with("--") {
            flag.split('=').next() == Some(long)
        } else {
            let cluster = flag[1..].chars().take_while(char::is_ascii_alphabetic);
            cluster.into_iter().any(|ch| ch == short)
        }
    })
}

fn only_reads(name: &str, program: &[String], args: &[Word]) -> bool {
    match name {
        "awk" => !has(args, 'i', "--include"),
        "sort" => !has(args, 'o', "--output"),
        "uniq" => args.len() - flags(args).count() < 2,
        "gh" => !args
            .iter()
            .any(|word| matches!(literal(word), Some("clone" | "download"))),
        "git" => {
            let (sub, _) = git::git_subcommand(program);
            GIT_READERS.contains(&sub.as_str()) && !flags(args).any(|flag| flag.starts_with("--output"))
        }
        _ => READERS.contains(&name),
    }
}

/// The word of an argument that may name a file: the argument itself, or what follows `=` or `-o`.
fn operands(word: &Word) -> Vec<Word> {
    let Some(text) = literal_start(word) else {
        return vec![word.clone()];
    };
    let attached = text.find('=').map(|at| strip(word, at + 1));
    if !text.starts_with('-') {
        return std::iter::once(word.clone()).chain(attached).collect();
    }
    let output = (text.starts_with("-o") && text.len() > 2).then(|| strip(word, 2));
    attached.or(output).into_iter().collect()
}

impl Walk<'_> {
    /// Records what the command may change among the files it is given.
    pub(super) fn rewrites(&mut self, index: usize, command: &Command) {
        let Some((program, args)) = program(&command.words) else {
            return;
        };
        let name = program[0].rsplit('/').next().unwrap_or_default();
        if name == "sed" {
            if has(args, 'i', "--in-place") {
                self.edited_in_place(index, args);
            }
            return;
        }
        if only_reads(name, &program, args) {
            return;
        }
        // A script of the line that only reads leaves the files it is given as they are.
        if self.inline_script(index, command, &program, args) == Some(false) {
            return;
        }
        if matches!(name, "cp" | "install" | "ln" | "mv" | "rsync") {
            self.destinations(args);
            return;
        }
        // The value of `--body-file` and `--notes-file` is read by whatever command takes it (`harness message send`,
        // `harness tasks report`), never written.
        let after_input = |at: usize| at > 0 && matches!(literal(&args[at - 1]), Some("--body-file" | "--notes-file"));
        let outputs = args
            .iter()
            .enumerate()
            .filter(|(at, word)| {
                let attached = literal_start(word)
                    .is_some_and(|text| text.starts_with("--body-file=") || text.starts_with("--notes-file="));
                !after_input(*at) && !attached
            })
            .map(|(_, word)| word);
        for word in outputs.flat_map(operands) {
            self.hide(word);
        }
    }

    fn hide(&mut self, word: Word) {
        let path = self.path(&word);
        self.written.push(Written {
            target: Target::File { word, path },
            value: Value::hidden(Why::Written),
        });
    }

    /// A copy or a move writes its last argument, or the sources under it when it is a directory. `-t` names it first.
    fn destinations(&mut self, args: &[Word]) {
        let mut operands: Vec<&Word> = Vec::new();
        let mut directory = None;
        let mut at = 0;
        while at < args.len() {
            match literal_start(&args[at]) {
                Some("-t" | "--target-directory") => {
                    directory = args.get(at + 1);
                    at += 1;
                }
                Some(flag) if flag.starts_with('-') && flag.len() > 1 => {}
                _ => operands.push(&args[at]),
            }
            at += 1;
        }
        let Some(last) = directory.or_else(|| operands.pop()) else {
            return;
        };
        let under: Vec<PathBuf> = self.path(last).map_or_else(Vec::new, |dir| {
            let names = operands.iter().filter_map(|source| self.path(source));
            names
                .filter_map(|source| source.file_name().map(|name| dir.join(name)))
                .collect()
        });
        self.hide(last.clone());
        for path in under {
            self.written.push(Written {
                target: Target::File {
                    word: Word::new(),
                    path: Some(path),
                },
                value: Value::hidden(Why::Written),
            });
        }
    }
}
