//! An implementation that behaves as Python 3.12's shlex does.
//!
//! Origin: the lexer follows CPython's `shlex.read_token()` (Lib/shlex.py), rewritten in Rust. Copyright (c) 2001, 2002, 2003, 2004, 2005, 2006, 2007, 2008, 2009, 2010, 2011, 2012, 2013, 2014, 2015, 2016, 2017, 2018, 2019, 2020, 2021, 2022, 2023 Python Software Foundation; All Rights Reserved. The PSF licence is in
//! `src/devtools/release_assets/license_texts/cpython-LICENSE`, and is shipped in each Release archive.
//!
//! - `split`: the word sequence when running `shlex.shlex(text, posix=True, punctuation_chars=True)` with `whitespace_split = True`
//!   (the form the guard uses to separate commands). Even a 1-character difference in how it separates changes the guard's decisions, so
//!   the state transitions of Python's `shlex.read_token()` are reproduced as they are. The default `commenters` (`#`) also take effect (a `#` in the middle of a word
//!   also discards up to the end of the line). The separator punctuation is `();<>|&`, and consecutive punctuation forms 1 word (`&&`, `>&`, `;;`).
//! - `split_plain`: `shlex.split(text)` (posix, `whitespace_split`, empty `commenters`, no separator punctuation). restart uses it
//!   to split the flags of `[launch]` in the settings.
//! - `quote`, `join`: `shlex.quote`, `shlex.join`.
//!
//! Whitespace is only ` \t\r\n`. The 2 cases where Python raises ValueError (an unclosed quote, a final `\`) are returned as Err.

const PUNCTUATION: &[char] = &['(', ')', ';', '<', '>', '|', '&'];

fn is_space(ch: char) -> bool {
    matches!(ch, ' ' | '\t' | '\r' | '\n')
}

fn is_punctuation(ch: char) -> bool {
    PUNCTUATION.contains(&ch)
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum State {
    /// Between words (Python's `' '`).
    Space,
    /// Inside a word (`'a'`).
    Word,
    /// Inside separator punctuation (`'c'`).
    Punct,
    /// Inside quotes (`"'"` or `'"'`).
    Quote(char),
    /// Immediately after `\`.
    Escape,
    /// End of input (`None`).
    End,
}

struct Lexer {
    chars: Vec<char>,
    pos: usize,
    pushback: Option<char>,
    state: State,
    /// The guard form (separator punctuation and `#` comments take effect). If false, the `shlex.split` form.
    guard: bool,
}

/// What `read_token` carries across the turns of one word (the local variables of Python's `read_token()`).
struct Scan {
    /// The text of the word so far (Python's `token`).
    token: String,
    /// Whether a quote was seen, so that an empty `''` is still a word (Python's `quoted`).
    quoted: bool,
    /// Whether the word began in separator punctuation (an unquoted word made only of `();<>|&`).
    punct: bool,
    /// The state to return to after an escape (Python's `escapedstate`).
    escaped_state: State,
}

impl Scan {
    /// For a space or a comment that ends a stretch: the word is complete when it has a text or a quote was seen; otherwise it goes on.
    fn step_on_space(&self) -> Step {
        if !self.token.is_empty() || self.quoted {
            Step::Done
        } else {
            Step::More
        }
    }
}

/// What a state's function tells `read_token` after one character.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Step {
    /// Read the next character.
    More,
    /// The word is complete (or the input has ended).
    Done,
}

impl Lexer {
    fn punctuation(&self, ch: char) -> bool {
        self.guard && is_punctuation(ch)
    }

    fn read(&mut self) -> Option<char> {
        if let Some(ch) = self.pushback.take() {
            return Some(ch);
        }
        let ch = self.chars.get(self.pos).copied();
        if ch.is_some() {
            self.pos += 1;
        }
        ch
    }

    /// Reads and discards up to the end of the line (including `\n`) (Python's `instream.readline()`. Pushed-back characters are not looked at).
    fn skip_line(&mut self) {
        while let Some(&ch) = self.chars.get(self.pos) {
            self.pos += 1;
            if ch == '\n' {
                break;
            }
        }
    }

    /// The next word. Ok(None) at the end of input.
    ///
    /// Reads one character per turn of the loop and hands it to the function of the current state (the branches of Python's `read_token()`):
    /// [`Lexer::end`] (`None`) / [`Lexer::between_words`] (`' '`) / [`Lexer::in_quote`] (`"'"`, `'"'`) / [`Lexer::after_escape`] (an escape state) /
    /// [`Lexer::in_word_or_punct`] (`'a'`, `'c'`). Each function returns whether the word is complete. What is carried across turns of one word
    /// (the text so far, whether a quote was seen, where to go after an escape) is in [`Scan`]; the state itself is in `self.state`.
    fn read_token(&mut self) -> Result<Option<(String, bool)>, String> {
        let mut scan = Scan {
            token: String::new(),
            quoted: false,
            punct: false,
            escaped_state: State::Word,
        };
        loop {
            let next = self.read();
            let step = match self.state {
                State::End => self.end(&mut scan),
                State::Space => self.between_words(&mut scan, next),
                State::Quote(quote) => self.in_quote(&mut scan, quote, next)?,
                State::Escape => self.after_escape(&mut scan, next)?,
                State::Word | State::Punct => self.in_word_or_punct(&mut scan, next),
            };
            if step == Step::Done {
                break;
            }
        }
        Ok(if scan.token.is_empty() && !scan.quoted {
            None
        } else {
            Some((scan.token, scan.punct))
        })
    }

    /// The state `None` (after the end of input): nothing is returned any more.
    fn end(&mut self, scan: &mut Scan) -> Step {
        scan.token.clear();
        Step::Done
    }

    /// The state `' '` (between words): decides which state the next character starts.
    fn between_words(&mut self, scan: &mut Scan, next: Option<char>) -> Step {
        match next {
            None => {
                self.state = State::End;
                Step::Done
            }
            Some(ch) if is_space(ch) => scan.step_on_space(),
            Some('#') if self.guard => {
                self.skip_line();
                Step::More
            }
            Some('\\') => {
                self.escape_from(scan, State::Word);
                Step::More
            }
            Some(ch) if self.punctuation(ch) => {
                scan.token.push(ch);
                scan.punct = true;
                self.state = State::Punct;
                Step::More
            }
            Some(ch @ ('\'' | '"')) => {
                self.state = State::Quote(ch);
                Step::More
            }
            Some(ch) => {
                scan.token.push(ch);
                self.state = State::Word;
                Step::More
            }
        }
    }

    /// The state `"'"` / `'"'` (inside quotes): an unclosed quote at the end of input is an error.
    fn in_quote(&mut self, scan: &mut Scan, quote: char, next: Option<char>) -> Result<Step, String> {
        scan.quoted = true;
        match next {
            None => return Err("No closing quotation".to_string()),
            Some(ch) if ch == quote => self.state = State::Word,
            Some('\\') if quote == '"' => self.escape_from(scan, State::Quote(quote)),
            Some(ch) => scan.token.push(ch),
        }
        Ok(Step::More)
    }

    /// The escape state (immediately after `\`): a `\` at the end of input is an error. Returns to the state the `\` was written in.
    fn after_escape(&mut self, scan: &mut Scan, next: Option<char>) -> Result<Step, String> {
        let Some(ch) = next else {
            return Err("No escaped character".to_string());
        };
        // Inside quotes only that quote and `\` can be escaped (otherwise the `\` is kept as well).
        if let State::Quote(quote) = scan.escaped_state
            && ch != '\\'
            && ch != quote
        {
            scan.token.push('\\');
        }
        scan.token.push(ch);
        self.state = scan.escaped_state;
        Ok(Step::More)
    }

    /// The states `'a'` (inside a word) and `'c'` (inside separator punctuation), which Python writes as one branch. The end of input, a space and a comment
    /// end the word the same way in both; what is left is [`Lexer::in_punct`] or [`Lexer::in_word`].
    fn in_word_or_punct(&mut self, scan: &mut Scan, next: Option<char>) -> Step {
        match next {
            None => {
                self.state = State::End;
                Step::Done
            }
            Some(ch) if is_space(ch) => {
                self.state = State::Space;
                scan.step_on_space()
            }
            Some('#') if self.guard => {
                self.skip_line();
                self.state = State::Space;
                scan.step_on_space()
            }
            Some(ch) if self.state == State::Punct => self.in_punct(scan, ch),
            Some(ch) => self.in_word(scan, ch),
        }
    }

    /// The state `'c'` (inside separator punctuation), for a character that is not the end, a space or a comment: punctuation continues the word;
    /// any other character is pushed back and ends it.
    fn in_punct(&mut self, scan: &mut Scan, ch: char) -> Step {
        if self.punctuation(ch) {
            scan.token.push(ch);
            Step::More
        } else {
            self.pushback = Some(ch);
            self.state = State::Space;
            Step::Done
        }
    }

    /// The state `'a'` (inside a word), for a character that is not the end, a space or a comment: a quote or `\` goes to its state, a separator
    /// punctuation is pushed back and ends the word (when the word has a text), and any other character is added.
    fn in_word(&mut self, scan: &mut Scan, ch: char) -> Step {
        match ch {
            '\'' | '"' => {
                self.state = State::Quote(ch);
                Step::More
            }
            '\\' => {
                self.escape_from(scan, State::Word);
                Step::More
            }
            _ if !self.punctuation(ch) => {
                scan.token.push(ch);
                Step::More
            }
            _ => {
                self.pushback = Some(ch);
                self.state = State::Space;
                scan.step_on_space()
            }
        }
    }

    /// Moves to the escape state after a `\` written in `back_to`, and remembers `back_to` to return to.
    fn escape_from(&mut self, scan: &mut Scan, back_to: State) {
        scan.escaped_state = back_to;
        self.state = State::Escape;
    }
}

fn tokens(text: &str, guard: bool) -> Result<Vec<(String, bool)>, String> {
    let mut lexer = Lexer {
        chars: text.chars().collect(),
        pos: 0,
        pushback: None,
        state: State::Space,
        guard,
    };
    let mut out = Vec::new();
    while let Some(token) = lexer.read_token()? {
        out.push(token);
    }
    Ok(out)
}

/// The word sequence in the guard form. An unclosed quote or a final `\` is Err (the message of Python's ValueError).
pub fn split(text: &str) -> Result<Vec<String>, String> {
    split_marked(text).map(|tokens| tokens.into_iter().map(|(token, _)| token).collect())
}

/// [`split`] with, for each word, whether it is unquoted separator punctuation (`);`, `&&(`, `|&` …). A quoted `');'` is a
/// word of the same text but is not marked.
pub fn split_marked(text: &str) -> Result<Vec<(String, bool)>, String> {
    tokens(text, true)
}

/// The word sequence of `shlex.split(text)`. Errors are the same as `split`.
pub fn split_plain(text: &str) -> Result<Vec<String>, String> {
    tokens(text, false).map(|tokens| tokens.into_iter().map(|(token, _)| token).collect())
}

/// `shlex.quote(text)`. `''` if empty; unchanged if only safe characters (ASCII alphanumerics and `_@%+=:,./-`); otherwise enclosed in `'`.
pub fn quote(text: &str) -> String {
    if text.is_empty() {
        return "''".to_string();
    }
    let safe = |ch: char| ch.is_ascii_alphanumeric() || "_@%+=:,./-".contains(ch);
    if text.chars().all(safe) {
        return text.to_string();
    }
    format!("'{}'", text.replace('\'', "'\"'\"'"))
}

/// `shlex.join(args)`.
pub fn join<S: AsRef<str>>(args: &[S]) -> String {
    args.iter().map(|arg| quote(arg.as_ref())).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(text: &str) -> Vec<String> {
        split(text).unwrap()
    }

    fn lexer(rest: &str, guard: bool, state: State) -> Lexer {
        Lexer {
            chars: rest.chars().collect(),
            pos: 0,
            pushback: None,
            state,
            guard,
        }
    }

    fn scan(token: &str) -> Scan {
        Scan {
            token: token.to_string(),
            quoted: false,
            punct: false,
            escaped_state: State::Word,
        }
    }

    #[test]
    fn marks_only_unquoted_punctuation_words() {
        // The pair: the same text `);` is marked outside quotes and not marked inside them.
        assert_eq!(
            split_marked("a); b ');'").unwrap(),
            vec![
                ("a".to_string(), false),
                (");".to_string(), true),
                ("b".to_string(), false),
                (");".to_string(), false)
            ]
        );
    }

    // The functions of the states are covered as a whole by `matches_python_shlex` and `plain_matches_python_shlex_split` (the answers of Python's
    // shlex). The tests below pair one case that takes a branch with one that does not, for the branches whose edge decides a word.

    #[test]
    fn step_on_space_completes_only_a_word_with_a_text_or_a_quote() {
        assert_eq!(scan("a").step_on_space(), Step::Done);
        assert_eq!(scan("").step_on_space(), Step::More);
        let quoted = Scan {
            quoted: true,
            ..scan("")
        };
        assert_eq!(quoted.step_on_space(), Step::Done);
    }

    #[test]
    fn end_discards_the_text() {
        let mut scan = scan("abc");
        assert_eq!(lexer("", true, State::End).end(&mut scan), Step::Done);
        assert_eq!(scan.token, "");
    }

    #[test]
    fn between_words_skips_a_space_and_starts_a_state() {
        let mut scan = scan("");
        let mut lexer = lexer("", true, State::Space);
        assert_eq!(lexer.between_words(&mut scan, Some(' ')), Step::More);
        assert_eq!(lexer.state, State::Space);
        assert_eq!(lexer.between_words(&mut scan, Some('a')), Step::More);
        assert_eq!((lexer.state, scan.token.as_str()), (State::Word, "a"));
        assert_eq!(lexer.between_words(&mut scan, None), Step::Done);
        assert_eq!(lexer.state, State::End);
    }

    #[test]
    fn between_words_starts_punctuation_and_comments_only_in_the_guard_form() {
        let mut scan = scan("");
        let mut guard = lexer("x\ny", true, State::Space);
        assert_eq!(guard.between_words(&mut scan, Some(';')), Step::More);
        assert_eq!((guard.state, scan.token.as_str()), (State::Punct, ";"));
        let mut plain = lexer("", false, State::Space);
        let mut scan = self::scan("");
        assert_eq!(plain.between_words(&mut scan, Some(';')), Step::More);
        assert_eq!((plain.state, scan.token.as_str()), (State::Word, ";"));
        // `#` discards up to the end of the line in the guard form, and is a word character in the plain form.
        let mut scan = self::scan("");
        let mut guard = lexer("xx\nrest", true, State::Space);
        assert_eq!(guard.between_words(&mut scan, Some('#')), Step::More);
        assert_eq!(
            (guard.state, scan.token.as_str(), guard.read()),
            (State::Space, "", Some('r'))
        );
        let mut scan = self::scan("");
        let mut plain = lexer("xx", false, State::Space);
        assert_eq!(plain.between_words(&mut scan, Some('#')), Step::More);
        assert_eq!((plain.state, scan.token.as_str()), (State::Word, "#"));
    }

    #[test]
    fn in_quote_closes_on_the_same_quote_only() {
        let mut scan = scan("");
        let mut lexer = lexer("", true, State::Quote('"'));
        assert_eq!(lexer.in_quote(&mut scan, '"', Some('\'')), Ok(Step::More));
        assert_eq!(
            (lexer.state, scan.token.as_str(), scan.quoted),
            (State::Quote('"'), "'", true)
        );
        assert_eq!(lexer.in_quote(&mut scan, '"', Some('"')), Ok(Step::More));
        assert_eq!(lexer.state, State::Word);
    }

    #[test]
    fn in_quote_escapes_only_in_double_quotes_and_fails_at_the_end() {
        let mut scan = scan("");
        let mut double = lexer("", true, State::Quote('"'));
        assert_eq!(double.in_quote(&mut scan, '"', Some('\\')), Ok(Step::More));
        assert_eq!((double.state, scan.escaped_state), (State::Escape, State::Quote('"')));
        let mut scan = self::scan("");
        let mut single = lexer("", true, State::Quote('\''));
        assert_eq!(single.in_quote(&mut scan, '\'', Some('\\')), Ok(Step::More));
        assert_eq!((single.state, scan.token.as_str()), (State::Quote('\''), "\\"));
        assert_eq!(
            single.in_quote(&mut scan, '\'', None),
            Err("No closing quotation".to_string())
        );
    }

    #[test]
    fn after_escape_keeps_the_backslash_only_for_other_characters_in_quotes() {
        let mut scan = Scan {
            escaped_state: State::Quote('"'),
            ..scan("")
        };
        let mut lexer = lexer("", true, State::Escape);
        assert_eq!(lexer.after_escape(&mut scan, Some('n')), Ok(Step::More));
        assert_eq!((lexer.state, scan.token.as_str()), (State::Quote('"'), "\\n"));
        lexer.state = State::Escape;
        assert_eq!(lexer.after_escape(&mut scan, Some('"')), Ok(Step::More));
        assert_eq!(scan.token, "\\n\"");
        // Outside quotes the `\` is always dropped.
        let mut scan = self::scan("");
        lexer.state = State::Escape;
        assert_eq!(lexer.after_escape(&mut scan, Some('n')), Ok(Step::More));
        assert_eq!((lexer.state, scan.token.as_str()), (State::Word, "n"));
        assert_eq!(
            lexer.after_escape(&mut scan, None),
            Err("No escaped character".to_string())
        );
    }

    #[test]
    fn in_word_or_punct_ends_the_word_on_a_space_only_when_it_has_a_text() {
        let mut word = scan("a");
        let mut lexer = lexer("", true, State::Word);
        assert_eq!(lexer.in_word_or_punct(&mut word, Some(' ')), Step::Done);
        assert_eq!(lexer.state, State::Space);
        let mut empty = scan("");
        lexer.state = State::Word;
        assert_eq!(lexer.in_word_or_punct(&mut empty, Some(' ')), Step::More);
        assert_eq!(lexer.state, State::Space);
    }

    #[test]
    fn in_punct_continues_on_punctuation_and_pushes_back_anything_else() {
        let mut scan = scan(";");
        let mut lexer = lexer("", true, State::Punct);
        assert_eq!(lexer.in_punct(&mut scan, '&'), Step::More);
        assert_eq!((scan.token.as_str(), lexer.pushback), (";&", None));
        assert_eq!(lexer.in_punct(&mut scan, 'a'), Step::Done);
        assert_eq!((lexer.state, lexer.pushback), (State::Space, Some('a')));
    }

    #[test]
    fn in_word_ends_at_punctuation_and_takes_other_characters() {
        let mut scan = scan("a");
        let mut lexer = lexer("", true, State::Word);
        assert_eq!(lexer.in_word(&mut scan, 'b'), Step::More);
        assert_eq!(scan.token, "ab");
        assert_eq!(lexer.in_word(&mut scan, ';'), Step::Done);
        assert_eq!(
            (lexer.state, lexer.pushback, scan.token.as_str()),
            (State::Space, Some(';'), "ab")
        );
        // Punctuation at the start of a word that has no text yet does not end it (it only pushes the character back).
        let mut empty = self::scan("");
        lexer.state = State::Word;
        assert_eq!(lexer.in_word(&mut empty, ';'), Step::More);
        assert_eq!((lexer.state, lexer.pushback), (State::Space, Some(';')));
        // A quote and `\` go to their states.
        assert_eq!(lexer.in_word(&mut empty, '\''), Step::More);
        assert_eq!(lexer.state, State::Quote('\''));
        assert_eq!(lexer.in_word(&mut empty, '\\'), Step::More);
        assert_eq!((lexer.state, empty.escaped_state), (State::Escape, State::Word));
    }

    #[test]
    fn matches_python_shlex() {
        // The answers from running shlex.shlex(s, posix=True, punctuation_chars=True) with whitespace_split = True in .venv/bin/python.
        assert_eq!(ok("a#b c"), ["a"]);
        assert_eq!(ok("a;#x\ny"), ["a", ";", "y"]);
        assert_eq!(ok("2>&1"), ["2", ">&", "1"]);
        assert_eq!(ok("echo \"\" x"), ["echo", "", "x"]);
        assert_eq!(ok("echo '' x"), ["echo", "", "x"]);
        assert_eq!(ok("x \"a\\\"b\" c"), ["x", "a\"b", "c"]);
        assert_eq!(ok("&&||;;"), ["&&||;;"]);
        assert_eq!(ok("echo a&&b"), ["echo", "a", "&&", "b"]);
        assert_eq!(ok("a(b)c"), ["a", "(", "b", ")", "c"]);
        assert_eq!(ok("é ü"), ["é", "ü"]);
        assert_eq!(ok("a\\ b"), ["a b"]);
        assert_eq!(ok("\"a\\nb\" 'c\\d'"), ["a\\nb", "c\\d"]);
        assert_eq!(split("a\\"), Err("No escaped character".to_string()));
        assert_eq!(split("\"unterminated"), Err("No closing quotation".to_string()));
        assert!(ok("   ").is_empty());
    }

    #[test]
    fn plain_matches_python_shlex_split() {
        // The answers from running shlex.split(s) in .venv/bin/python (neither separator punctuation nor `#` comments take effect).
        let plain = |text: &str| split_plain(text).unwrap();
        assert_eq!(plain("--model 'a b' --x"), ["--model", "a b", "--x"]);
        assert_eq!(plain("a#b c"), ["a#b", "c"]);
        assert_eq!(plain("a;b&&c"), ["a;b&&c"]);
        assert_eq!(plain("\"a\\nb\" x\\ y"), ["a\\nb", "x y"]);
        assert_eq!(plain("a(b)"), ["a(b)"]);
        assert_eq!(plain("--name foo#S"), ["--name", "foo#S"]);
        assert!(plain("").is_empty());
        assert_eq!(split_plain("'x"), Err("No closing quotation".to_string()));
    }

    #[test]
    fn quote_matches_python() {
        // The answers from running shlex.quote(s) in .venv/bin/python.
        assert_eq!(quote(""), "''");
        assert_eq!(quote("abc"), "abc");
        assert_eq!(quote("a b"), "'a b'");
        assert_eq!(quote("it's"), "'it'\"'\"'s'");
        assert_eq!(quote("a#S"), "'a#S'");
        assert_eq!(quote("é"), "'é'");
        assert_eq!(quote("日本語.md"), "'日本語.md'");
        assert_eq!(quote("a/b-c_d.toml"), "a/b-c_d.toml");
        assert_eq!(quote("@%+=:,./-_x"), "@%+=:,./-_x");
        assert_eq!(quote("$(cat x)"), "'$(cat x)'");
        assert_eq!(join(&["a b", "c"]), "'a b' c");
    }
}
