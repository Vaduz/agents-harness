//! Turns the bytes a terminal in raw mode sends into keys. Pure: the reading itself (`read` on stdin, and the wait that tells a lone Esc from the
//! first byte of an escape sequence) is in `crates/agents-harness/src/watch/io/terminal.rs`.
//!
//! The keys are the ones the dashboard uses, and no others: Ctrl-C, Enter, Tab, Shift-Tab, the arrows, PageUp and PageDown, Esc, Backspace,
//! and a printable character. Every other key (Home, End, Delete, function keys, the other control characters, Alt with a character)
//! is dropped, so that the bytes of an unsupported key do not arrive as typed characters.

/// A key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// In raw mode Ctrl-C is not SIGINT but the byte `0x03`, so it is a key like any other.
    CtrlC,
    Enter,
    Tab,
    ShiftTab,
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    Esc,
    Backspace,
    /// A printable character (a space is one too).
    Char(char),
}

/// A decoder that keeps the bytes of a sequence that has not finished arriving.
#[derive(Debug, Default)]
pub struct Decoder {
    pending: Vec<u8>,
}

impl Decoder {
    pub fn new() -> Decoder {
        Decoder::default()
    }

    /// Whether bytes are held back: a lone Esc, or the start of an escape sequence or of a multi-byte character. The reader waits a short time
    /// for more bytes and then calls `flush`.
    pub fn has_pending(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Takes the next bytes and returns the keys they complete. A sequence that is not complete stays held.
    pub fn push(&mut self, bytes: &[u8]) -> Vec<Key> {
        self.pending.extend_from_slice(bytes);
        let mut keys = Vec::new();
        loop {
            match self.next_key() {
                Step::Key(key, used) => {
                    keys.push(key);
                    self.pending.drain(..used);
                }
                Step::Skip(used) => {
                    self.pending.drain(..used);
                }
                Step::NeedMore => break,
            }
        }
        keys
    }

    /// Settles what is held when no more bytes came in time: a lone Esc is the Esc key, and anything else that is incomplete is dropped.
    pub fn flush(&mut self) -> Vec<Key> {
        let keys = if self.pending == [0x1b] {
            vec![Key::Esc]
        } else {
            Vec::new()
        };
        self.pending.clear();
        keys
    }

    fn next_key(&self) -> Step {
        let bytes = &self.pending[..];
        let Some(&first) = bytes.first() else {
            return Step::NeedMore;
        };
        match first {
            0x1b => escape(bytes),
            0x03 => Step::Key(Key::CtrlC, 1),
            b'\r' | b'\n' => Step::Key(Key::Enter, 1),
            b'\t' => Step::Key(Key::Tab, 1),
            0x7f | 0x08 => Step::Key(Key::Backspace, 1),
            0x00..=0x1f => Step::Skip(1),
            _ => character(bytes),
        }
    }
}

enum Step {
    Key(Key, usize),
    Skip(usize),
    NeedMore,
}

/// A sequence that starts with Esc.
fn escape(bytes: &[u8]) -> Step {
    let Some(&second) = bytes.get(1) else {
        return Step::NeedMore;
    };
    match second {
        b'[' => {
            // CSI: parameter bytes 0x30..=0x3f, intermediate bytes 0x20..=0x2f, then a final byte 0x40..=0x7e.
            let mut at = 2;
            while let Some(&byte) = bytes.get(at) {
                if (0x40..=0x7e).contains(&byte) {
                    let params = &bytes[2..at];
                    return match csi_key(params, byte) {
                        Some(key) => Step::Key(key, at + 1),
                        None => Step::Skip(at + 1),
                    };
                }
                if !(0x20..=0x3f).contains(&byte) {
                    // Not a CSI after all: drop the Esc and read the rest as it comes.
                    return Step::Skip(1);
                }
                at += 1;
            }
            Step::NeedMore
        }
        b'O' => match bytes.get(2) {
            None => Step::NeedMore,
            Some(&byte) => match arrow(byte) {
                Some(key) => Step::Key(key, 3),
                None => Step::Skip(3),
            },
        },
        // Esc then something else: a lone Esc, and the next byte is read as its own key.
        _ => Step::Key(Key::Esc, 1),
    }
}

fn arrow(final_byte: u8) -> Option<Key> {
    match final_byte {
        b'A' => Some(Key::Up),
        b'B' => Some(Key::Down),
        b'C' => Some(Key::Right),
        b'D' => Some(Key::Left),
        _ => None,
    }
}

/// The key of a CSI sequence. A modifier parameter (`ESC [ 1 ; 2 A`) is ignored: the arrow is still the arrow.
fn csi_key(params: &[u8], final_byte: u8) -> Option<Key> {
    match final_byte {
        b'Z' => Some(Key::ShiftTab),
        b'~' => match params.split(|byte| *byte == b';').next() {
            Some(b"5") => Some(Key::PageUp),
            Some(b"6") => Some(Key::PageDown),
            _ => None,
        },
        other => arrow(other),
    }
}

/// A printable character in UTF-8, from a first byte that is not a control character.
fn character(bytes: &[u8]) -> Step {
    let width = match bytes[0] {
        0x20..=0x7e => 1,
        0xc2..=0xdf => 2,
        0xe0..=0xef => 3,
        0xf0..=0xf4 => 4,
        // 0x7f is handled by the caller; a continuation byte or an invalid first byte has no character.
        _ => return Step::Skip(1),
    };
    if bytes.len() < width {
        // A continuation byte that cannot continue ends the wait at once.
        return if bytes[1..].iter().all(|byte| (0x80..=0xbf).contains(byte)) {
            Step::NeedMore
        } else {
            Step::Skip(1)
        };
    }
    match std::str::from_utf8(&bytes[..width])
        .ok()
        .and_then(|text| text.chars().next())
    {
        Some(ch) if !ch.is_control() => Step::Key(Key::Char(ch), width),
        Some(_) => Step::Skip(width),
        None => Step::Skip(1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(bytes: &[u8]) -> Vec<Key> {
        let mut decoder = Decoder::new();
        let mut keys = decoder.push(bytes);
        keys.extend(decoder.flush());
        keys
    }

    #[test]
    fn the_supported_keys() {
        for (bytes, key) in [
            (&b"\x03"[..], Key::CtrlC),
            (b"\r", Key::Enter),
            (b"\n", Key::Enter),
            (b"\t", Key::Tab),
            (b"\x1b[Z", Key::ShiftTab),
            (b"\x1b[A", Key::Up),
            (b"\x1b[B", Key::Down),
            (b"\x1b[C", Key::Right),
            (b"\x1b[D", Key::Left),
            (b"\x1bOA", Key::Up),
            (b"\x1bOD", Key::Left),
            (b"\x1b[5~", Key::PageUp),
            (b"\x1b[6~", Key::PageDown),
            (b"\x1b", Key::Esc),
            (b"\x7f", Key::Backspace),
            (b"\x08", Key::Backspace),
            (b"a", Key::Char('a')),
            (b" ", Key::Char(' ')),
            (b"~", Key::Char('~')),
            ("あ".as_bytes(), Key::Char('あ')),
            ("😀".as_bytes(), Key::Char('😀')),
        ] {
            assert_eq!(decode(bytes), [key], "{bytes:?}");
        }
    }

    #[test]
    fn a_modifier_parameter_does_not_change_the_key() {
        assert_eq!(decode(b"\x1b[1;2A"), [Key::Up]);
        assert_eq!(decode(b"\x1b[5;5~"), [Key::PageUp]);
    }

    #[test]
    fn keys_the_dashboard_does_not_use_are_dropped_not_typed() {
        // Home, End, Delete, F1, F5, Insert, a mouse report, Ctrl-D, Alt-x. None leaves a stray character behind.
        for bytes in [
            &b"\x1b[H"[..],
            b"\x1b[F",
            b"\x1b[3~",
            b"\x1bOP",
            b"\x1b[15~",
            b"\x1b[2~",
            b"\x1b[<0;10;5M",
            b"\x04",
            b"\x00",
        ] {
            assert_eq!(decode(bytes), Vec::<Key>::new(), "{bytes:?}");
        }
        // Alt-x arrives as Esc then x: the Esc is a key of its own and the x is typed.
        assert_eq!(decode(b"\x1bx"), [Key::Esc, Key::Char('x')]);
    }

    #[test]
    fn several_keys_in_one_read_and_a_sequence_split_across_reads() {
        assert_eq!(
            decode(b"ab\x1b[A\r\x1b[6~"),
            [Key::Char('a'), Key::Char('b'), Key::Up, Key::Enter, Key::PageDown]
        );
        let mut decoder = Decoder::new();
        assert_eq!(decoder.push(b"\x1b"), []);
        assert!(decoder.has_pending());
        assert_eq!(decoder.push(b"["), []);
        assert_eq!(decoder.push(b"5"), []);
        assert_eq!(decoder.push(b"~"), [Key::PageUp]);
        assert!(!decoder.has_pending());
        let bytes = "あ".as_bytes();
        assert_eq!(decoder.push(&bytes[..1]), []);
        assert_eq!(decoder.push(&bytes[1..2]), []);
        assert_eq!(decoder.push(&bytes[2..]), [Key::Char('あ')]);
    }

    #[test]
    fn flush_settles_a_lone_esc_and_drops_an_unfinished_sequence() {
        let mut decoder = Decoder::new();
        assert_eq!(decoder.push(b"\x1b"), []);
        assert_eq!(decoder.flush(), [Key::Esc]);
        assert!(!decoder.has_pending());
        assert_eq!(decoder.push(b"\x1b[1;"), []);
        assert_eq!(decoder.flush(), []);
        assert!(!decoder.has_pending());
        assert_eq!(decoder.push("あ".as_bytes().get(..2).unwrap()), []);
        assert_eq!(decoder.flush(), []);
    }

    #[test]
    fn a_broken_utf8_byte_does_not_swallow_the_next_key() {
        // A continuation byte on its own, and a lead byte followed by an ASCII byte.
        assert_eq!(decode(b"\x80a"), [Key::Char('a')]);
        assert_eq!(decode(b"\xe3a"), [Key::Char('a')]);
    }
}
