//! The string literals of one Rust source that stand in the message position of a failure: the message arguments of
//! the assertion macros and of `panic!` and its kind, and the argument of `expect` and `expect_err`. Only the position
//! is read, so a string that reaches such a message through a binding is not found.
//!
//! Where the position is not certain, nothing is reported. A string is reported only when it stands in the argument
//! itself, or inside a group or `format!`/`concat!` there: not inside another call, block or array, and not beside `==`
//! or `!=` or before a `.`. A macro is reported only when its first message argument begins with a string literal or
//! `concat!`, as the compiler requires, so that arguments counted wrongly report nothing.

use crate::rustlex::{self, Lexeme};

/// The macros, each with the index of its first message argument.
pub(super) const MACROS: &[(&str, usize)] = &[
    ("assert", 1),
    ("debug_assert", 1),
    ("assert_eq", 2),
    ("assert_ne", 2),
    ("debug_assert_eq", 2),
    ("debug_assert_ne", 2),
    ("panic", 0),
    ("unreachable", 0),
    ("todo", 0),
    ("unimplemented", 0),
];
/// The methods whose one argument is the message.
pub(super) const METHODS: &[&str] = &["expect", "expect_err"];
/// The macros that a message passes through.
const PASSING: &[&str] = &["format", "format_args", "concat"];

/// The content of a string literal as written between its quotes, and the line on which it begins.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Literal {
    pub line: usize,
    pub text: String,
}

/// The pairs of characters that are read as one sign.
const PAIRS: [[char; 2]; 5] = [[':', ':'], ['=', '='], ['!', '='], ['=', '>'], ['-', '>']];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Token<'a> {
    Word(&'a [char]),
    /// One of `PAIRS`.
    Pair(char, char),
    /// One other character of code.
    Sign(char),
    /// A `<` with nothing between it and what follows: the opening of generic arguments, since a formatted comparison
    /// has a space there.
    Angle,
    Str,
    /// A character literal or the `'` of a lifetime.
    Quote,
}

/// The arguments of one macro or method call that has a message.
struct Call {
    /// The index of the first message argument.
    from: usize,
    method: bool,
    /// The index of the argument being read, and whether it holds a token yet.
    argument: usize,
    filled: bool,
    /// How many generic `<` are open in this argument. A comma inside them does not separate arguments.
    angles: usize,
    /// Whether the first message argument begins as a message can.
    begins_well: bool,
    found: Vec<Literal>,
}

impl Call {
    fn new(from: usize, method: bool) -> Self {
        Self {
            from,
            method,
            argument: 0,
            filled: false,
            angles: 0,
            begins_well: method,
            found: Vec::new(),
        }
    }

    fn take(&mut self, token: Token) {
        if token == Token::Sign(',') && self.angles == 0 {
            self.argument += 1;
            self.filled = false;
            return;
        }
        if !self.filled && self.argument == self.from {
            self.begins_well |= token == Token::Str || matches!(token, Token::Word(word) if is(word, "concat"));
        }
        self.filled = true;
        match token {
            Token::Angle => self.angles += 1,
            Token::Sign('>') => self.angles = self.angles.saturating_sub(1),
            _ => {}
        }
    }

    /// The literals of the message, or none if the arguments could not be told apart.
    fn message(self) -> Vec<Literal> {
        let arguments = self.argument + usize::from(self.filled);
        let certain = self.angles == 0 && self.begins_well && (!self.method || arguments == 1);
        if certain { self.found } else { Vec::new() }
    }
}

/// One open bracket.
enum Frame {
    Call(Call),
    /// A group or a macro of `PASSING` inside a message argument: what it holds belongs to the message.
    Passing,
    Other,
}

/// Whether the word is `name`.
fn is(word: &[char], name: &str) -> bool {
    word.iter().copied().eq(name.chars())
}

/// The frame that an opening bracket makes, from the two tokens before it and whether it stands in a message.
fn opened(bracket: char, before: [Token; 2], in_message: bool) -> Frame {
    let [second, last] = before;
    let called = last == Token::Sign('!');
    match (second, last) {
        (Token::Word(name), _) if called => {
            if let Some(&(_, from)) = MACROS.iter().find(|(m, _)| is(name, m)) {
                return Frame::Call(Call::new(from, false));
            }
            if in_message && PASSING.iter().any(|m| is(name, m)) {
                return Frame::Passing;
            }
        }
        (Token::Sign('.'), Token::Word(name)) if bracket == '(' && METHODS.iter().any(|m| is(name, m)) => {
            return Frame::Call(Call::new(0, true));
        }
        _ => {}
    }
    // A bracket after a word, a `>` or a closing bracket calls or indexes something.
    let group = bracket == '(' && !called && !matches!(last, Token::Word(_) | Token::Sign('>' | ')' | ']' | '}'));
    if in_message && group {
        Frame::Passing
    } else {
        Frame::Other
    }
}

/// The call whose message the innermost open bracket belongs to, if it does.
fn message_call(frames: &mut [Frame]) -> Option<&mut Call> {
    let at = frames.iter().rposition(|frame| !matches!(frame, Frame::Passing))?;
    match &mut frames[at] {
        Frame::Call(call) if call.argument >= call.from => Some(call),
        _ => None,
    }
}

/// The text between the quotes of the string literal that stands from `start` to `end`.
fn content(chars: &[char], start: usize, end: usize) -> String {
    let literal = &chars[start..end];
    let Some(open) = literal.iter().position(|&ch| ch == '"') else {
        return String::new();
    };
    let hashes = literal[..open].iter().filter(|&&ch| ch == '#').count();
    let close = literal.len().saturating_sub(1 + hashes).max(open + 1);
    literal[open + 1..close].iter().collect()
}

/// The token of code (not a comment, string or character literal) that starts at `pos`, and the position after it.
fn code_token(chars: &[char], pos: usize) -> (Token<'_>, usize) {
    if rustlex::ident_char(chars[pos]) {
        let end = (pos..chars.len())
            .find(|&i| !rustlex::ident_char(chars[i]))
            .unwrap_or(chars.len());
        return (Token::Word(&chars[pos..end]), end);
    }
    let next = chars.get(pos + 1).copied();
    if chars[pos] == '<' && next.is_some_and(|c| !c.is_whitespace() && c != '=' && c != '<') {
        return (Token::Angle, pos + 1);
    }
    if let Some(&[first, second]) = PAIRS.iter().find(|pair| chars[pos..].starts_with(&pair[..])) {
        return (Token::Pair(first, second), pos + 2);
    }
    (Token::Sign(chars[pos]), pos + 1)
}

pub(super) fn literals(source: &str) -> Vec<Literal> {
    let chars: Vec<char> = source.chars().collect();
    let mut out = Vec::new();
    let mut frames: Vec<Frame> = Vec::new();
    let mut before = [Token::Quote, Token::Quote];
    let (mut pos, mut line) = (0, 1);
    // Whether the last token is a string that was taken as part of a message.
    let mut taken = false;
    while pos < chars.len() {
        if chars[pos].is_whitespace() {
            line += usize::from(chars[pos] == '\n');
            pos += 1;
            continue;
        }
        let start_line = line;
        let mut literal = None;
        let (token, end) = match rustlex::lexeme_at(&chars, pos, &mut line) {
            Some(Lexeme::Comment { end }) => {
                pos = end;
                continue;
            }
            Some(Lexeme::Char { end }) => (Token::Quote, end),
            Some(Lexeme::Str { end, .. }) => {
                literal = Some(Literal {
                    line: start_line,
                    text: content(&chars, pos, end),
                });
                (Token::Str, end)
            }
            None => code_token(&chars, pos),
        };
        pos = end.max(pos + 1);
        // A string that is compared or has a method called on it is data.
        let compares = |token| matches!(token, Token::Pair('=' | '!', '='));
        if taken
            && (token == Token::Sign('.') || compares(token))
            && let Some(call) = message_call(&mut frames)
        {
            call.found.pop();
        }
        taken = false;
        match token {
            Token::Sign(bracket @ ('(' | '[' | '{')) => {
                let in_message = message_call(&mut frames).is_some();
                if let Some(Frame::Call(call)) = frames.last_mut() {
                    call.take(token);
                }
                frames.push(opened(bracket, before, in_message));
            }
            Token::Sign(')' | ']' | '}') => {
                if let Some(Frame::Call(call)) = frames.pop() {
                    out.extend(call.message());
                }
            }
            _ => {
                if let Some(Frame::Call(call)) = frames.last_mut() {
                    call.take(token);
                }
                if let (Some(literal), false, Some(call)) = (literal, compares(before[1]), message_call(&mut frames)) {
                    call.found.push(literal);
                    taken = true;
                }
            }
        }
        before = [before[1], token];
    }
    out
}

#[cfg(test)]
mod tests;
