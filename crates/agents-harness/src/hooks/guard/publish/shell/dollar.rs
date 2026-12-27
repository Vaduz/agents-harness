//! What follows a `$`: a variable, a substitution, arithmetic, a `$'…'` string.

use super::{Part, Reader, Word, push_char, push_text};

impl Reader {
    /// Skips to the `close` that matches one `open` already read.
    fn skip_past(&mut self, open: char, close: char) {
        let mut depth = 1usize;
        while depth > 0 {
            match self.next() {
                Some(ch) if ch == open => depth += 1,
                Some(ch) if ch == close => depth -= 1,
                Some(_) => {}
                None => break,
            }
        }
    }

    /// What follows a `$`.
    pub(super) fn dollar(&mut self, word: &mut Word, quoted: bool) {
        match self.peek(0) {
            Some('\'') if !quoted => {
                self.at += 1;
                self.ansi(word);
            }
            Some('(') if self.peek(1) == Some('(') => {
                self.at += 1;
                self.skip_past('(', ')');
                word.push(Part::Number);
            }
            Some('(') => {
                self.at += 1;
                self.substitution(')', word);
            }
            Some('{') => {
                self.at += 1;
                let name = self.name();
                if !name.is_empty() && self.eat('}') {
                    word.push(Part::Var(name));
                } else {
                    self.skip_past('{', '}');
                    word.push(Part::Unknown);
                }
            }
            Some(ch) if ch.is_ascii_alphabetic() || ch == '_' => {
                let name = self.name();
                word.push(Part::Var(name));
            }
            Some('?' | '#' | '$' | '!') => {
                self.at += 1;
                word.push(Part::Number);
            }
            Some(ch) if ch.is_ascii_digit() || "@*-".contains(ch) => {
                self.at += 1;
                word.push(Part::Unknown);
            }
            _ => push_char(word, '$'),
        }
    }

    /// `$'…'`: the escapes that make white space are decoded, the others are kept as written.
    fn ansi(&mut self, word: &mut Word) {
        push_text(word, "");
        while let Some(ch) = self.next().filter(|ch| *ch != '\'') {
            if ch != '\\' {
                push_char(word, ch);
                continue;
            }
            match self.next() {
                Some('n') => push_char(word, '\n'),
                Some('t') => push_char(word, '\t'),
                Some('\'') => push_char(word, '\''),
                Some('\\') => push_char(word, '\\'),
                Some(next) => push_text(word, &format!("\\{next}")),
                None => break,
            }
        }
    }
}
