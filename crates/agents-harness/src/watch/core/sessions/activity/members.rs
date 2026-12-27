//! The members of a JSON object, sliced out of one line of a record without building the object.

/// A member of a JSON object: the raw bytes of its key (without the quotes) and of its value.
type Member<'a> = (&'a [u8], &'a [u8]);

/// The members of the JSON object `text` holds at its top level, as the raw bytes of each key and of each value. Not a parser: it finds where each member ends (a string, or a
/// bracket that closes) and builds nothing, which is what makes reading a 47 MB record cheap, where building every reply and tool output would not be. A line that is not an
/// object, or is cut short, gives the members found before the cut.
///
/// The steps, each in a function of its own that reads only its arguments: `skip_space` passes the white space, `string_end` finds the end of a string, `nested_end` the end of an
/// object or an array, `bare_end` the end of a value that is none of those, `value_end` picks among the three by the first byte, and `member` reads one `"key": value`. This
/// function opens the object and reads members while a `,` follows each. Every step returns an index into `text`, so what comes back borrows `text` and copies nothing.
pub(super) fn members(text: &[u8]) -> Vec<Member<'_>> {
    let mut out = Vec::new();
    let mut at = skip_space(text, 0);
    if text.get(at) != Some(&b'{') {
        return out;
    }
    at += 1;
    while let Some((member, end)) = member(text, at) {
        out.push(member);
        at = skip_space(text, end);
        match text.get(at) {
            Some(b',') => at += 1,
            _ => break,
        }
    }
    out
}

/// The index of the first byte at or after `from` that is not white space (the length of `text` if there is none).
fn skip_space(text: &[u8], from: usize) -> usize {
    let mut at = from;
    while text.get(at).is_some_and(u8::is_ascii_whitespace) {
        at += 1;
    }
    at
}

/// The end of the string that opens at `from` (the index after its closing quote). None if the text ends before the string closes.
fn string_end(text: &[u8], from: usize) -> Option<usize> {
    let mut at = from + 1;
    while let Some(byte) = text.get(at) {
        match byte {
            b'\\' => at += 2,
            b'"' => return Some(at + 1),
            _ => at += 1,
        }
    }
    None
}

/// The end of the object or array that opens at `from` (the index after the bracket that closes it), counting brackets and passing over the strings, which may hold brackets.
/// None if the text ends before it closes.
fn nested_end(text: &[u8], from: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut at = from;
    loop {
        match text.get(at)? {
            b'"' => at = string_end(text, at)?,
            b'{' | b'[' => {
                depth += 1;
                at += 1;
            }
            b'}' | b']' => {
                depth -= 1;
                at += 1;
                if depth == 0 {
                    return Some(at);
                }
            }
            _ => at += 1,
        }
    }
}

/// The end of a value that is not a string, an object or an array (a number, `true`, `false`, `null`): the index of the first `,`, `}` or white space at or after `from`, or the
/// length of `text`.
fn bare_end(text: &[u8], from: usize) -> usize {
    let mut at = from;
    while text
        .get(at)
        .is_some_and(|byte| !matches!(byte, b',' | b'}') && !byte.is_ascii_whitespace())
    {
        at += 1;
    }
    at
}

/// The end of the value that starts at `from`, chosen by its first byte. None if there is no byte there, or the value is cut short.
fn value_end(text: &[u8], from: usize) -> Option<usize> {
    match text.get(from)? {
        b'"' => string_end(text, from),
        b'{' | b'[' => nested_end(text, from),
        _ => Some(bare_end(text, from)),
    }
}

/// One member that starts at `from`, as its key and value bytes, and the index after its value. None if the text is cut short before the value ends, or what stands at `from` is
/// not a `"key": value`.
fn member(text: &[u8], from: usize) -> Option<(Member<'_>, usize)> {
    let key_start = skip_space(text, from);
    if text.get(key_start) != Some(&b'"') {
        return None;
    }
    let key_end = string_end(text, key_start)?;
    let key = &text[key_start + 1..key_end - 1];
    let colon = skip_space(text, key_end);
    if text.get(colon) != Some(&b':') {
        return None;
    }
    let start = skip_space(text, colon + 1);
    let end = value_end(text, start)?;
    Some(((key, &text[start..end]), end))
}

/// The contents of a JSON string value that has no escape in it. A value with an escape, or that is not a string, is None: none of the words and times read here has one.
pub(super) fn plain_string(value: &[u8]) -> Option<&str> {
    let inner = value.strip_prefix(b"\"")?.strip_suffix(b"\"")?;
    if inner.contains(&b'\\') {
        return None;
    }
    std::str::from_utf8(inner).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skip_space_passes_white_space_and_stops_at_anything_else() {
        assert_eq!(skip_space(b"  \t\n{", 0), 4);
        assert_eq!(skip_space(b"  x ", 1), 2);
        // Failing examples: no white space to pass, and white space that runs to the end of the text.
        assert_eq!(skip_space(b"{ ", 0), 0);
        assert_eq!(skip_space(b"   ", 0), 3);
    }

    #[test]
    fn string_end_is_after_the_closing_quote_and_none_when_the_text_ends_first() {
        assert_eq!(string_end(br#""ab" x"#, 0), Some(4));
        // An escaped quote does not close the string; an escaped backslash does not escape the quote after it.
        assert_eq!(string_end(br#""a\"b" x"#, 0), Some(6));
        assert_eq!(string_end(br#""a\\" x"#, 0), Some(5));
        // Failing examples: no closing quote, and an escape that is the last byte.
        assert_eq!(string_end(br#""ab"#, 0), None);
        assert_eq!(string_end(br#""ab\"#, 0), None);
    }

    #[test]
    fn nested_end_is_after_the_bracket_that_closes_and_none_when_the_text_ends_first() {
        assert_eq!(nested_end(br#"{"a":[1,{}]} ,"#, 0), Some(12));
        assert_eq!(nested_end(b"[[]] x", 0), Some(4));
        // A bracket inside a string does not count.
        assert_eq!(nested_end(br#"{"a":"}"} x"#, 0), Some(9));
        // Failing examples: a bracket never closed, and a string cut short inside it.
        assert_eq!(nested_end(br#"{"a":[1]"#, 0), None);
        assert_eq!(nested_end(br#"{"a":"x"#, 0), None);
    }

    #[test]
    fn bare_end_stops_at_a_comma_a_closing_brace_or_white_space() {
        assert_eq!(bare_end(b"12,", 0), 2);
        assert_eq!(bare_end(b"true}", 0), 4);
        assert_eq!(bare_end(b"null \n", 0), 4);
        // Failing examples: nothing to read (the value is empty), and a value that runs to the end of the text.
        assert_eq!(bare_end(b",", 0), 0);
        assert_eq!(bare_end(b"-2.5", 0), 4);
    }

    #[test]
    fn value_end_picks_the_end_by_the_first_byte() {
        assert_eq!(value_end(br#""a,b", 1"#, 0), Some(5));
        assert_eq!(value_end(br#"{"a":1}, 1"#, 0), Some(7));
        assert_eq!(value_end(b"[1,2] x", 0), Some(5));
        assert_eq!(value_end(b"12, 1", 0), Some(2));
        // Failing examples: no byte at `from`, a string that does not close, and an object that does not close.
        assert_eq!(value_end(b"1", 1), None);
        assert_eq!(value_end(br#""ab"#, 0), None);
        assert_eq!(value_end(br#"{"a":1"#, 0), None);
    }

    #[test]
    fn member_reads_a_key_and_a_value_and_gives_the_index_after_the_value() {
        let text: &[u8] = br#"  "k" : {"a":"}"} , "n":1"#;
        let (pair, end) = member(text, 0).unwrap();
        assert_eq!(pair, (&b"k"[..], &br#"{"a":"}"}"#[..]));
        assert_eq!(&text[end..], br#" , "n":1"#);
        // Failing examples: what stands there is not a string, the colon is missing, there is no value, and the value is cut short.
        assert_eq!(member(b"1:2", 0), None);
        assert_eq!(member(br#""k" 1"#, 0), None);
        assert_eq!(member(br#""k":"#, 0), None);
        assert_eq!(member(br#""k":"ab"#, 0), None);
    }

    #[test]
    fn members_gives_the_members_found_before_a_cut_and_none_for_a_line_that_is_not_an_object() {
        let line: &[u8] = br#" {"a": "x\"y" , "b" : [1, {"c":"]"}], "d":-1.5, "e":null }"#;
        let whole: Vec<(&[u8], &[u8])> = vec![
            (b"a", br#""x\"y""#),
            (b"b", br#"[1, {"c":"]"}]"#),
            (b"d", b"-1.5"),
            (b"e", b"null"),
        ];
        assert_eq!(members(line), whole);
        // The same line cut inside the key of the third member gives the first two; cut inside a string value gives what came before it.
        let cut = line.windows(3).position(|window| window == br#""d""#).unwrap() + 2;
        assert_eq!(members(&line[..cut]), whole[..2].to_vec());
        assert_eq!(members(br#"{"a":1,"b":"xy"#), vec![(&b"a"[..], &b"1"[..])]);
        // Failing examples: a line that is not an object, an empty object, and a trailing comma.
        assert!(members(b"not json").is_empty());
        assert!(members(br#"["a"]"#).is_empty());
        assert!(members(b"{}").is_empty());
        assert_eq!(members(br#"{"a":1,}"#), vec![(&b"a"[..], &b"1"[..])]);
    }
}
