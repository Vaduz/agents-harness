//! What each word of a command line will hold, as far as the line itself says: literal variables, `cd`, the files the
//! line writes before it reads them, and the standard input. No file is read here; a file that has to be read is named
//! in the answer.

mod rewrite;
mod step;

use std::collections::HashMap;
use std::ops::Range;
use std::path::PathBuf;

use super::gh::{literal, strip};
use super::shell::{Part, Redirect, Script, Word};

/// Why a text cannot be seen before the command runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// A command or a variable the line does not spell out makes the text.
    Dynamic,
    /// The path of a file cannot be told.
    Path,
    /// The line writes the file by a command whose output it does not spell out.
    Written,
    /// The standard input is not on the line.
    Stdin,
    /// An editor or a saved draft gives the text.
    Editor,
}

/// A file to read before the command runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileRef {
    pub path: PathBuf,
    /// False for a file the line appends to: it may not be there yet.
    pub required: bool,
    /// The content of `--input`: the strings of the JSON are compared too.
    pub json: bool,
}

/// What is known of a text: the part the line spells out, the files that hold the rest, and whether something is missing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Value {
    pub text: String,
    pub files: Vec<FileRef>,
    pub hidden: Option<Why>,
}

impl Value {
    pub fn known(text: impl Into<String>) -> Value {
        Value {
            text: text.into(),
            ..Value::default()
        }
    }

    pub fn hidden(why: Why) -> Value {
        Value {
            hidden: Some(why),
            ..Value::default()
        }
    }

    fn add(&mut self, more: Value) {
        self.text.push_str(&more.text);
        self.files.extend(more.files);
        self.hidden = self.hidden.or(more.hidden);
    }

    /// The text when the line spells all of it out.
    pub fn whole(&self) -> Option<&str> {
        (self.hidden.is_none() && self.files.is_empty()).then_some(&self.text)
    }
}

/// What a command of the line has done to files so far.
struct Written {
    target: Target,
    value: Value,
}

enum Target {
    /// A file, as the line wrote it and as a path.
    File { word: Word, path: Option<PathBuf> },
    /// Any file whose name appears in this script.
    Named(String),
}

impl Target {
    fn is(&self, word: &[Part], path: Option<&PathBuf>) -> bool {
        match self {
            Target::File {
                word: written,
                path: at,
            } => written == word || (path.is_some() && at.as_ref() == path),
            Target::Named(script) => path
                .and_then(|path| path.file_name())
                .is_some_and(|name| script.contains(name.to_string_lossy().as_ref())),
        }
    }
}

pub struct Walk<'a> {
    pub script: &'a Script,
    vars: HashMap<String, Value>,
    cwd: Option<PathBuf>,
    home: Option<String>,
    written: Vec<Written>,
}

impl<'a> Walk<'a> {
    pub fn new(script: &'a Script, cwd: &str, home: Option<String>) -> Walk<'a> {
        Walk {
            script,
            vars: HashMap::new(),
            cwd: Some(PathBuf::from(cwd)).filter(|path| path.is_absolute()),
            home,
            written: Vec::new(),
        }
    }

    pub fn word(&self, word: &[Part]) -> Value {
        let mut value = Value::default();
        for part in word {
            value.add(match part {
                Part::Text(text) => Value::known(text.as_str()),
                Part::Var(name) => self.var(name),
                Part::Sub(range) => self.substitution(range.clone()),
                Part::Number => Value::known("0"),
                Part::Unknown => Value::hidden(Why::Dynamic),
            });
        }
        value
    }

    fn var(&self, name: &str) -> Value {
        if let Some(value) = self.vars.get(name) {
            return value.clone();
        }
        let given = match name {
            "HOME" => self.home.clone(),
            "PWD" => self.cwd.as_ref().map(|path| path.display().to_string()),
            _ => None,
        };
        given.map_or(Value::hidden(Why::Dynamic), Value::known)
    }

    /// `$(…)`: `cat` of what the line spells out or of a file, `< file`, `echo`, `printf`, and what cannot be a name:
    /// `date`, and `git rev-parse` of revisions written as they are (a hash, or the word itself). `pwd` is `$PWD`.
    fn substitution(&self, range: Range<usize>) -> Value {
        if range.len() != 1 {
            return Value::hidden(Why::Dynamic);
        }
        let command = &self.script.commands[range.start];
        match command.words.first().and_then(|word| literal(word)) {
            Some("date") => Value::known("0"),
            Some("pwd") if command.words.len() == 1 => self.var("PWD"),
            Some("git") if hashes(&command.words) => Value::known("0"),
            None if command.words.is_empty() => self.stdin(range.start),
            _ => {
                let mut value = self.output(range.start);
                value.hidden = value
                    .hidden
                    .map(|why| if why == Why::Written { Why::Dynamic } else { why });
                let end = value.text.trim_end_matches('\n').len();
                value.text.truncate(end);
                value
            }
        }
    }

    /// What a command writes to its standard output.
    fn output(&self, index: usize) -> Value {
        let command = &self.script.commands[index];
        let args = command.words.get(1..).unwrap_or_default();
        match command.words.first().and_then(|word| literal(word)) {
            Some("cat" | "tee") => {
                let files: Vec<&Word> = args
                    .iter()
                    .filter(|word| !literal(word).is_some_and(|text| text.starts_with('-')))
                    .collect();
                if command.words[0] == [Part::Text("tee".to_string())] || files.is_empty() {
                    return self.stdin(index);
                }
                let mut value = Value::default();
                for file in files {
                    value.add(self.file(file, index));
                }
                value
            }
            Some("echo" | "printf") => {
                let mut value = Value::default();
                for word in args
                    .iter()
                    .skip_while(|word| matches!(literal(word), Some("-n" | "-e")))
                {
                    value.add(self.word(word));
                    value.text.push('\n');
                }
                value
            }
            _ => Value::hidden(Why::Written),
        }
    }

    /// The standard input of a command, when the line spells it out.
    pub fn stdin(&self, index: usize) -> Value {
        let command = &self.script.commands[index];
        let input = command
            .redirects
            .iter()
            .rev()
            .find(|redirect| !matches!(redirect, Redirect::To(..)));
        match (input, command.piped_from) {
            (Some(Redirect::Doc(doc)), _) => self.word(&self.script.docs[*doc]),
            (Some(Redirect::Here(word)), _) => self.word(word),
            (Some(Redirect::From(word)), _) => self.file(word, index),
            (_, Some(from)) => {
                let mut value = self.output(from);
                value.hidden = value.hidden.map(|_| Why::Stdin);
                value
            }
            _ => Value::hidden(Why::Stdin),
        }
    }

    /// The path a word names, made absolute with the directory the line is in.
    fn path(&self, word: &[Part]) -> Option<PathBuf> {
        let tilde = literal_start(word).filter(|text| *text == "~" || text.starts_with("~/"));
        let text = match (tilde, &self.home) {
            (Some(_), Some(home)) => format!("{home}{}", self.word(&strip(word, 1)).whole()?),
            _ => self.word(word).whole()?.to_string(),
        };
        let path = PathBuf::from(&text);
        if text.is_empty() {
            None
        } else if path.is_absolute() {
            Some(path)
        } else {
            self.cwd.as_ref().map(|cwd| cwd.join(path))
        }
    }

    /// The content of the file `word` names, as a command of the line at `index` reads it.
    pub fn file(&self, word: &[Part], index: usize) -> Value {
        if matches!(literal(word), Some("-" | "/dev/stdin")) {
            // `cat - > f` and `--body-file -` read the input of the command that names them.
            return self.stdin(index);
        }
        let path = self.path(word);
        if literal(word) == Some("/dev/null") {
            return Value::default();
        }
        let written = self
            .written
            .iter()
            .rev()
            .find(|written| written.target.is(word, path.as_ref()));
        match (written, path) {
            (Some(written), _) => written.value.clone(),
            (None, Some(path)) => Value {
                files: vec![FileRef {
                    path,
                    required: true,
                    json: false,
                }],
                ..Value::default()
            },
            (None, None) => Value::hidden(Why::Path),
        }
    }
}

/// Whether the words are a `git rev-parse` that prints only hashes, or the words the line already holds.
fn hashes(words: &[Word]) -> bool {
    let mut rest = words.iter().skip(1).map(|word| literal(word));
    let mut sub = rest.next();
    if sub == Some(Some("-C")) {
        rest.next();
        sub = rest.next();
    }
    sub == Some(Some("rev-parse"))
        && rest.all(|word| {
            word.is_some_and(|text| {
                !text.starts_with('-')
                    || matches!(text, "--short" | "--verify" | "-q" | "--quiet")
                    || text.starts_with("--short=")
            })
        })
}

/// The literal text a word starts with.
fn literal_start(word: &[Part]) -> Option<&str> {
    match word.first() {
        Some(Part::Text(text)) => Some(text),
        _ => None,
    }
}
