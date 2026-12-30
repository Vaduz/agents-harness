//! The reasons a file cannot be read or written, in the display language: an OS error (`std::io::Error`), bytes that are not
//! UTF-8, and text that is not TOML or JSON. The text shown as a reason for stopping, as the evidence of a check, and as a
//! failure line is made only here.
//!
//! The text is not the text of an exception of another language (Python's `OSError` and `UnicodeDecodeError`). A reader who does not
//! know the name of the function or exception cannot tell what is wrong from it (→
//! docs/decisions/i18n.md#誤りの文は他の言語の例外の文面を写さず表示の言語で書く).

use std::io::ErrorKind;
use std::path::Path;
use std::str::Utf8Error;

use crate::msg;

/// The reason an operation on `path` failed. The kinds that can happen when a file is read or written have their own sentence. For
/// any other failure the sentence carries only the number the OS gave: the text the OS returns is English and is not translated
/// here, and the number is a clue to look up.
pub fn os_error(err: &std::io::Error, path: &Path) -> String {
    let path = path.display();
    match err.kind() {
        ErrorKind::NotFound => msg!("reason.not_found", "{path} が無い", path = path),
        ErrorKind::PermissionDenied => msg!("reason.permission_denied", "{path} を扱う権限が無い", path = path),
        ErrorKind::AlreadyExists => msg!("reason.already_exists", "{path} が既にある", path = path),
        ErrorKind::IsADirectory => msg!("reason.is_a_directory", "{path} はディレクトリ", path = path),
        ErrorKind::NotADirectory => msg!(
            "reason.not_a_directory",
            "{path} の途中がディレクトリでない",
            path = path
        ),
        ErrorKind::DirectoryNotEmpty => msg!(
            "reason.directory_not_empty",
            "{path} はディレクトリで、中身が残っている",
            path = path
        ),
        ErrorKind::ReadOnlyFilesystem => msg!(
            "reason.read_only",
            "{path} は読み取り専用のファイルシステムにある",
            path = path
        ),
        ErrorKind::StorageFull => msg!("reason.storage_full", "{path} を置く空きが無い", path = path),
        ErrorKind::ResourceBusy => msg!("reason.busy", "{path} は他で使われている", path = path),
        ErrorKind::InvalidFilename => msg!("reason.invalid_filename", "{path} は名前として使えない", path = path),
        _ => match err.raw_os_error() {
            Some(code) => msg!(
                "reason.os_error",
                "{path} を扱えない（OS の誤りの番号 {code}）",
                path = path,
                code = code
            ),
            None => msg!("reason.io_error", "{path} を扱えない", path = path),
        },
    }
}

/// The reason `bytes` are not UTF-8 (`err` is what `std::str::from_utf8` or `String::from_utf8` returned for `bytes`).
/// The position is the number of bytes before the bad part, counted from the head.
pub fn utf8_error(bytes: &[u8], err: Utf8Error) -> String {
    let at = err.valid_up_to();
    match err.error_len() {
        Some(_) => msg!(
            "reason.utf8_invalid",
            "UTF-8 として読めない（先頭から {at} バイトの位置の 0x{byte} が不正）",
            at = at,
            byte = format!("{:02x}", bytes.get(at).copied().unwrap_or(0))
        ),
        None => msg!(
            "reason.utf8_truncated",
            "UTF-8 として読めない（先頭から {at} バイトの位置から後ろが途中で切れている）",
            at = at
        ),
    }
}

/// The reason `bytes` are not UTF-8, or None when they are.
pub fn utf8_error_of(bytes: &[u8]) -> Option<String> {
    std::str::from_utf8(bytes).err().map(|err| utf8_error(bytes, err))
}

/// The reason `text` cannot be read as TOML: the position (line and column, counted in characters) only. The sentence of the `toml`
/// crate is not shown: it changes with the crate's implementation and version and is English in either display language. The line
/// itself is not shown either: it can hold a value such as a token.
pub fn toml_error(err: &toml::de::Error, text: &str) -> String {
    let Some(span) = err.span() else {
        return msg!("reason.toml_invalid", "TOML の書き方が合わない");
    };
    let (line, column) = position(text, span.start);
    msg!(
        "reason.toml_invalid_at",
        "TOML の書き方が合わない（{line} 行 {column} 列）",
        line = line,
        column = column
    )
}

/// The line and column (from 1, counted in characters) of the byte offset `at` in `text`.
fn position(text: &str, at: usize) -> (usize, usize) {
    let mut end = at.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let before = &text[..end];
    let line = before.matches('\n').count() + 1;
    let column = before.rsplit('\n').next().unwrap_or("").chars().count() + 1;
    (line, column)
}

/// The reason `text` cannot be read as JSON (`err` is what `serde_json` returned for it). When Python's reader (`pyjson`) cannot
/// read it either, the sentence is that reader's (`LoadError`), the same as the one `sync` shows. Otherwise (a text that only
/// Python accepts, such as `NaN`) it is the kind `serde_json` classified, with its position. The sentence of the `serde_json`
/// crate is not shown (English, and it changes with the crate's version).
pub fn json_error(text: &str, err: &serde_json::Error) -> String {
    if let Err(loaded) = crate::pyjson::load::loads(text) {
        return loaded.to_string();
    }
    let (line, column) = (err.line(), err.column());
    match err.classify() {
        serde_json::error::Category::Eof => msg!(
            "reason.json_eof",
            "JSON が途中で終わっている（{line} 行 {column} 列）",
            line = line,
            column = column
        ),
        serde_json::error::Category::Data => msg!(
            "reason.json_data",
            "JSON の値が合わない（{line} 行 {column} 列）",
            line = line,
            column = column
        ),
        serde_json::error::Category::Syntax | serde_json::error::Category::Io => msg!(
            "reason.json_invalid",
            "JSON の書き方が合わない（{line} 行 {column} 列）",
            line = line,
            column = column
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_path_is_said_in_japanese_without_the_text_of_python() {
        let path = Path::new("/no/such/file");
        let err = std::fs::read_to_string(path).expect_err("a file that does not exist");
        let said = os_error(&err, path);
        assert_eq!(said, "/no/such/file が無い");
        assert!(!said.contains("Errno") && !said.contains("No such file"), "{said}");
    }

    #[test]
    fn a_failure_without_its_own_sentence_carries_only_the_number_of_the_os() {
        // 5 is EIO, which has no sentence of its own; the text the OS gives for it is not shown.
        let err = std::io::Error::from_raw_os_error(5);
        assert_eq!(os_error(&err, Path::new("/x")), "/x を扱えない（OS の誤りの番号 5）");
        let plain = std::io::Error::other("boom");
        assert_eq!(os_error(&plain, Path::new("/x")), "/x を扱えない");
    }

    #[test]
    fn the_kinds_with_their_own_sentence() {
        let path = Path::new("/p");
        let said = |kind| os_error(&std::io::Error::from(kind), path);
        assert_eq!(said(ErrorKind::PermissionDenied), "/p を扱う権限が無い");
        assert_eq!(said(ErrorKind::AlreadyExists), "/p が既にある");
        assert_eq!(said(ErrorKind::IsADirectory), "/p はディレクトリ");
        assert_eq!(said(ErrorKind::NotADirectory), "/p の途中がディレクトリでない");
        assert_eq!(
            said(ErrorKind::DirectoryNotEmpty),
            "/p はディレクトリで、中身が残っている"
        );
        assert_eq!(
            said(ErrorKind::ReadOnlyFilesystem),
            "/p は読み取り専用のファイルシステムにある"
        );
        assert_eq!(said(ErrorKind::StorageFull), "/p を置く空きが無い");
        assert_eq!(said(ErrorKind::ResourceBusy), "/p は他で使われている");
        assert_eq!(said(ErrorKind::InvalidFilename), "/p は名前として使えない");
    }

    #[test]
    fn bytes_that_are_not_utf8_are_told_by_position() {
        assert_eq!(utf8_error_of("日本".as_bytes()), None);
        assert_eq!(
            utf8_error_of(b"ab\xffc").as_deref(),
            Some("UTF-8 として読めない（先頭から 2 バイトの位置の 0xff が不正）")
        );
        assert_eq!(
            utf8_error_of(b"x\xe3\x81").as_deref(),
            Some("UTF-8 として読めない（先頭から 1 バイトの位置から後ろが途中で切れている）")
        );
        assert_eq!(
            utf8_error_of(b"\xe3\x41").as_deref(),
            Some("UTF-8 として読めない（先頭から 0 バイトの位置の 0xe3 が不正）")
        );
    }

    #[test]
    fn a_toml_error_is_told_by_position_without_the_crate_sentence() {
        let text = "a = 1\n[guard\nx = 1\n";
        let err = text.parse::<toml::Table>().expect_err("broken");
        let said = toml_error(&err, text);
        assert!(
            said.starts_with("TOML の書き方が合わない（") && said.ends_with(" 列）"),
            "{said}"
        );
        for word in ["expected", "unclosed", "invalid", "at line"] {
            assert!(!said.contains(word), "{said}");
        }
        assert!(!said.contains("x = 1"), "{said}");
    }

    #[test]
    fn a_position_counts_lines_and_characters() {
        assert_eq!(position("ab\ncd", 0), (1, 1));
        assert_eq!(position("ab\ncd", 4), (2, 2));
        // The offset inside a multi-byte character is moved back to its head.
        assert_eq!(position("日本", 1), (1, 1));
        assert_eq!(position("日本", 3), (1, 2));
        assert_eq!(position("ab", 99), (1, 3));
    }

    #[test]
    fn a_json_error_is_the_sentence_of_the_python_reader_when_that_cannot_read_it_either() {
        let text = "{ broken";
        let err = serde_json::from_str::<serde_json::Value>(text).expect_err("broken");
        assert_eq!(
            json_error(text, &err),
            "プロパティ名は二重引用符で囲む必要がある（1 行 3 列）"
        );
    }

    #[test]
    fn a_json_that_only_python_reads_is_told_by_the_kind_serde_json_gave() {
        let text = "[NaN]";
        let err = serde_json::from_str::<serde_json::Value>(text).expect_err("serde_json rejects NaN");
        let said = json_error(text, &err);
        assert!(said.starts_with("JSON の") && said.ends_with(" 列）"), "{said}");
        assert!(!said.contains("expected"), "{said}");
    }

    #[test]
    fn a_json_that_python_reads_is_told_by_the_kind_and_the_position_serde_json_gave() {
        // Each text is one that the Python reader accepts, so the sentence comes from the kind of the `serde_json` error.
        let data = serde_json::from_str::<u32>("\"a\"").expect_err("a string is not a number");
        assert_eq!(json_error("\"a\"", &data), "JSON の値が合わない（1 行 3 列）");
        let eof = serde_json::from_str::<serde_json::Value>("[1").expect_err("cut off");
        assert_eq!(json_error("1", &eof), "JSON が途中で終わっている（1 行 2 列）");
        let syntax = serde_json::from_str::<serde_json::Value>("[NaN]").expect_err("serde_json rejects NaN");
        assert_eq!(json_error("[NaN]", &syntax), "JSON の書き方が合わない（1 行 2 列）");
    }

    #[test]
    fn a_toml_error_without_a_position_is_told_without_one() {
        // An error that `toml` raises while deserializing into a type has no span.
        let err = toml::from_str::<std::net::IpAddr>("a = 1").expect_err("not an address");
        if err.span().is_none() {
            assert_eq!(toml_error(&err, "a = 1"), "TOML の書き方が合わない");
        }
    }
}
