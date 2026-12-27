//! The redirections of a command, and the bodies of its heredocs.

use super::{Open, Part, Pending, Reader, Redirect, Word, push_text};

impl Reader {
    /// The word after a redirection operator.
    fn target(&mut self) -> Word {
        while matches!(self.peek(0), Some(' ' | '\t')) {
            self.at += 1;
        }
        let mut word = Vec::new();
        while let Some(ch) = self.peek(0).filter(|ch| !" \t\r\n;&|()<>".contains(*ch)) {
            self.at += 1;
            self.word_char(ch, &mut word);
        }
        word
    }

    pub(super) fn redirect(&mut self, op: char, open: &mut Open) {
        // `2>`: the number is not a word of the command.
        let number =
            matches!(open.word.as_deref(), Some([Part::Text(text)]) if text.bytes().all(|b| b.is_ascii_digit()));
        if number {
            open.word = None;
        }
        open.end_word();
        if self.eat('(') {
            self.list(Some(')'));
            open.command.words.push(vec![Part::Unknown]);
            return;
        }
        if op == '>' {
            let append = self.eat('>');
            let copy = !append && self.eat('&');
            self.eat('|');
            let target = self.target();
            if !copy {
                open.command.redirects.push(Redirect::To(target, append));
            }
            return;
        }
        if !self.eat('<') {
            let other = self.eat('&') || self.eat('>');
            let target = self.target();
            if !other {
                open.command.redirects.push(Redirect::From(target));
            }
            return;
        }
        if self.eat('<') {
            let target = self.target();
            open.command.redirects.push(Redirect::Here(target));
            return;
        }
        let tabs = self.eat('-');
        let (end, quoted) = self.delimiter();
        let doc = self.script.docs.len();
        self.script.docs.push(Vec::new());
        self.pending.push(Pending { doc, end, quoted, tabs });
        open.command.redirects.push(Redirect::Doc(doc));
    }

    /// The delimiter of a heredoc, and whether any of it is quoted.
    fn delimiter(&mut self) -> (String, bool) {
        while matches!(self.peek(0), Some(' ' | '\t')) {
            self.at += 1;
        }
        let (mut end, mut quoted) = (String::new(), false);
        while let Some(ch) = self.peek(0).filter(|ch| !" \t\r\n;&|()<>`".contains(*ch)) {
            self.at += 1;
            match ch {
                '\'' | '"' => {
                    quoted = true;
                    while let Some(next) = self.next().filter(|next| *next != ch) {
                        end.push(next);
                    }
                }
                '\\' => {
                    quoted = true;
                    end.extend(self.next());
                }
                _ => end.push(ch),
            }
        }
        (end, quoted)
    }

    /// Reads the bodies of the heredocs opened on the line that has just ended.
    pub(super) fn bodies(&mut self) {
        for pending in std::mem::take(&mut self.pending) {
            let mut body = String::new();
            while self.at < self.chars.len() {
                let length = self.chars[self.at..].iter().position(|ch| *ch == '\n');
                let stop = length.map_or(self.chars.len(), |length| self.at + length);
                let line: String = self.chars[self.at..stop].iter().collect();
                self.at = (stop + 1).min(self.chars.len());
                let line = if pending.tabs {
                    line.trim_start_matches('\t')
                } else {
                    &line
                };
                if line == pending.end {
                    break;
                }
                body.push_str(line);
                body.push('\n');
            }
            let mut word = Vec::new();
            if pending.quoted {
                push_text(&mut word, &body);
            } else {
                push_text(&mut word, "");
                let mut inner = Reader {
                    chars: body.chars().collect(),
                    at: 0,
                    script: std::mem::take(&mut self.script),
                    pending: Vec::new(),
                };
                inner.expanding(&mut word, None);
                self.script = inner.script;
            }
            self.script.docs[pending.doc] = word;
        }
    }
}
