//! Reads a Bash command line far enough to know what text each word will hold. The word splitter of the other rules
//! drops the quoting, so it cannot tell a literal from a `$(…)`, and a heredoc inside `"$(cat <<'EOF' … EOF)"` breaks it.
//!
//! It never fails: what is not closed is read to the end (the shell would refuse such a line anyway). The commands come
//! out in the order they are completed, so the commands of a substitution come before the command that holds it.
//! The modules below read what follows a `$`, and the redirections and heredoc bodies.

mod dollar;
mod redirect;

use std::ops::Range;

/// A piece of a word.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    /// Written as it is.
    Text(String),
    /// `$name` or `${name}`.
    Var(String),
    /// `$(…)` or backticks: the commands it runs, as indices into `Script::commands`.
    Sub(Range<usize>),
    /// `$((…))`, `$?`, `$#`, `$$`, `$!`: a number.
    Number,
    /// Anything else the shell fills in.
    Unknown,
}

pub type Word = Vec<Part>;

#[derive(Debug)]
pub enum Redirect {
    /// `< file`
    From(Word),
    /// `> file` and, with `true`, `>> file`
    To(Word, bool),
    /// `<<< word`
    Here(Word),
    /// `<< WORD`: an index into `Script::docs`.
    Doc(usize),
}

#[derive(Debug, Default)]
pub struct Command {
    pub words: Vec<Word>,
    pub redirects: Vec<Redirect>,
    /// The command whose output is piped into this one.
    pub piped_from: Option<usize>,
}

#[derive(Debug, Default)]
pub struct Script {
    pub commands: Vec<Command>,
    /// The bodies of the heredocs, as words (a quoted delimiter gives one literal).
    pub docs: Vec<Word>,
}

struct Pending {
    doc: usize,
    end: String,
    quoted: bool,
    tabs: bool,
}

struct Reader {
    chars: Vec<char>,
    at: usize,
    script: Script,
    pending: Vec<Pending>,
}

/// The command being read.
#[derive(Default)]
struct Open {
    command: Command,
    word: Option<Word>,
}

impl Open {
    fn word(&mut self) -> &mut Word {
        self.word.get_or_insert_with(Vec::new)
    }

    fn end_word(&mut self) {
        if let Some(word) = self.word.take() {
            self.command.words.push(word);
        }
    }
}

fn push_char(word: &mut Word, ch: char) {
    match word.last_mut() {
        Some(Part::Text(text)) => text.push(ch),
        _ => word.push(Part::Text(ch.to_string())),
    }
}

fn push_text(word: &mut Word, text: &str) {
    if word.is_empty() {
        word.push(Part::Text(String::new()));
    }
    text.chars().for_each(|ch| push_char(word, ch));
}

pub fn read(text: &str) -> Script {
    let mut reader = Reader {
        chars: text.chars().collect(),
        at: 0,
        script: Script::default(),
        pending: Vec::new(),
    };
    reader.list(None);
    reader.script
}

impl Reader {
    fn peek(&self, ahead: usize) -> Option<char> {
        self.chars.get(self.at + ahead).copied()
    }

    fn next(&mut self) -> Option<char> {
        let ch = self.peek(0);
        self.at += usize::from(ch.is_some());
        ch
    }

    fn eat(&mut self, ch: char) -> bool {
        let found = self.peek(0) == Some(ch);
        self.at += usize::from(found);
        found
    }

    /// Ends the command, and gives its index (None when it is empty).
    fn finish(&mut self, open: &mut Open) -> Option<usize> {
        open.end_word();
        let command = std::mem::take(&mut open.command);
        if command.words.is_empty() && command.redirects.is_empty() {
            open.command.piped_from = command.piped_from;
            return None;
        }
        self.script.commands.push(command);
        Some(self.script.commands.len() - 1)
    }

    /// Reads commands up to `closer`, or to the end.
    fn list(&mut self, closer: Option<char>) {
        let mut open = Open::default();
        while let Some(ch) = self.next() {
            if Some(ch) == closer {
                break;
            }
            match ch {
                ' ' | '\t' | '\r' => open.end_word(),
                '\\' if self.eat('\n') => {}
                '#' if open.word.is_none() => {
                    while self.peek(0).is_some_and(|next| next != '\n') {
                        self.at += 1;
                    }
                }
                '\n' => {
                    self.finish(&mut open);
                    self.bodies();
                }
                ';' | ')' => {
                    self.finish(&mut open);
                }
                '&' if self.peek(0) != Some('>') => {
                    self.eat('&');
                    self.finish(&mut open);
                }
                '&' => {}
                '|' => {
                    let either = self.eat('|');
                    self.eat('&');
                    let done = self.finish(&mut open);
                    open.command.piped_from = done.filter(|_| !either);
                }
                '(' if open.word.is_none() => {
                    self.finish(&mut open);
                    self.list(Some(')'));
                }
                // `name=(…)` and `name()`: the parentheses belong to the word.
                '(' => {
                    self.list(Some(')'));
                    open.word().push(Part::Unknown);
                }
                '<' | '>' => self.redirect(ch, &mut open),
                _ => self.word_char(ch, open.word()),
            }
        }
        self.finish(&mut open);
    }

    /// One unquoted character of a word, with what it opens.
    fn word_char(&mut self, ch: char, word: &mut Word) {
        match ch {
            '\'' => {
                push_text(word, "");
                while let Some(next) = self.next().filter(|next| *next != '\'') {
                    push_char(word, next);
                }
            }
            '"' => {
                push_text(word, "");
                self.expanding(word, Some('"'));
            }
            '\\' => {
                if let Some(next) = self.next() {
                    push_char(word, next);
                }
            }
            '$' => self.dollar(word, false),
            '`' => self.substitution('`', word),
            _ => push_char(word, ch),
        }
    }

    /// Text in which `$` and backticks are expanded: inside double quotes, or the body of an unquoted heredoc.
    fn expanding(&mut self, word: &mut Word, closer: Option<char>) {
        while let Some(ch) = self.next() {
            if Some(ch) == closer {
                break;
            }
            match ch {
                '\\' => match self.next() {
                    Some('\n') => {}
                    Some(next) if "$`\"\\".contains(next) => push_char(word, next),
                    Some(next) => push_text(word, &format!("\\{next}")),
                    None => push_char(word, '\\'),
                },
                '$' => self.dollar(word, true),
                '`' => self.substitution('`', word),
                _ => push_char(word, ch),
            }
        }
    }

    fn substitution(&mut self, closer: char, word: &mut Word) {
        let start = self.script.commands.len();
        self.list(Some(closer));
        word.push(Part::Sub(start..self.script.commands.len()));
    }

    fn name(&mut self) -> String {
        let mut name = String::new();
        while let Some(ch) = self.peek(0).filter(|ch| ch.is_ascii_alphanumeric() || *ch == '_') {
            name.push(ch);
            self.at += 1;
        }
        name
    }
}
