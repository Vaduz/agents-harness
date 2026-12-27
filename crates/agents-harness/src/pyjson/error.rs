//! The error `json.loads` raises (`LoadError`), and the text shown for it in the display language.

use super::load::MAX_DEPTH;
use crate::msg;

/// The error `json.loads` raises (the message, and the position, line and column counted in characters). `msg` is the message of
/// Python's JSONDecodeError, kept as it is so that the result is the same as Python's (what the checks compare and the tests of
/// this module read). It is not shown as it is: the text shown is `Display`, which is made in the display language.
#[derive(Debug, PartialEq)]
pub struct LoadError {
    pub msg: String,
    pub pos: usize,
    pub lineno: usize,
    pub colno: usize,
}

impl LoadError {
    /// What is wrong, in the display language (without the position).
    pub fn describe(&self) -> String {
        match self.msg.as_str() {
            "Expecting value" => msg!("json.expecting_value", "値が要る"),
            "Expecting ',' delimiter" => msg!("json.expecting_comma", "区切りの , が要る"),
            "Expecting ':' delimiter" => msg!("json.expecting_colon", "区切りの : が要る"),
            "Expecting property name enclosed in double quotes" => msg!(
                "json.expecting_property_name",
                "プロパティ名は二重引用符で囲む必要がある"
            ),
            "Extra data" => msg!("json.extra_data", "値の後ろに余りがある"),
            "Unterminated string starting at" => {
                msg!("json.unterminated_string", "文字列がここから始まって閉じていない")
            }
            "Invalid control character at" => {
                msg!("json.control_character", "文字列の中に制御文字がそのまま入っている")
            }
            "Invalid \\escape" => msg!("json.invalid_escape", "文字列の中のバックスラッシュの後ろの文字が不正"),
            "Invalid \\uXXXX escape" => msg!(
                "json.invalid_unicode_escape",
                "文字列の中の、16 進数 4 桁で書く文字が不正"
            ),
            "Unexpected UTF-8 BOM (decode using utf-8-sig)" => {
                msg!("json.bom", "先頭に UTF-8 の BOM がある（BOM を付けずに保存し直す）")
            }
            text if text.starts_with("maximum recursion depth exceeded") => {
                msg!("json.too_deep", "入れ子が深すぎる（上限 {limit}）", limit = MAX_DEPTH)
            }
            other => other.to_string(),
        }
    }

    /// The error as Python's `str(err)` writes it (`<message>: line L column C (char P)`). Only for comparing with the answers
    /// measured in Python.
    #[cfg(test)]
    pub(super) fn python_text(&self) -> String {
        format!(
            "{}: line {} column {} (char {})",
            self.msg, self.lineno, self.colno, self.pos
        )
    }
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}",
            msg!(
                "json.error_at",
                "{why}（{line} 行 {column} 列）",
                why = self.describe(),
                line = self.lineno,
                column = self.colno
            )
        )
    }
}

#[cfg(test)]
mod tests {
    use super::super::load::loads;
    use super::*;

    fn error(msg: &str) -> LoadError {
        LoadError {
            msg: msg.to_string(),
            pos: 2,
            lineno: 1,
            colno: 3,
        }
    }

    #[test]
    fn every_message_python_gives_is_told_in_japanese() {
        // (Python's message, what is shown). The shown text has no English of Python's.
        let rows = [
            ("Expecting value", "値が要る"),
            ("Expecting ',' delimiter", "区切りの , が要る"),
            ("Expecting ':' delimiter", "区切りの : が要る"),
            (
                "Expecting property name enclosed in double quotes",
                "プロパティ名は二重引用符で囲む必要がある",
            ),
            ("Extra data", "値の後ろに余りがある"),
            (
                "Unterminated string starting at",
                "文字列がここから始まって閉じていない",
            ),
            (
                "Invalid control character at",
                "文字列の中に制御文字がそのまま入っている",
            ),
            ("Invalid \\escape", "文字列の中のバックスラッシュの後ろの文字が不正"),
            ("Invalid \\uXXXX escape", "文字列の中の、16 進数 4 桁で書く文字が不正"),
            (
                "Unexpected UTF-8 BOM (decode using utf-8-sig)",
                "先頭に UTF-8 の BOM がある（BOM を付けずに保存し直す）",
            ),
            (
                "maximum recursion depth exceeded while decoding a JSON array from a unicode string",
                "入れ子が深すぎる（上限 1000）",
            ),
            (
                "maximum recursion depth exceeded while decoding a JSON object from a unicode string",
                "入れ子が深すぎる（上限 1000）",
            ),
        ];
        for (python, want) in rows {
            assert_eq!(error(python).describe(), want, "{python}");
            assert_eq!(error(python).to_string(), format!("{want}（1 行 3 列）"), "{python}");
        }
    }

    #[test]
    fn a_message_without_its_own_sentence_is_shown_as_it_is() {
        assert_eq!(error("something else").describe(), "something else");
    }

    #[test]
    fn the_python_form_is_only_for_comparison() {
        assert_eq!(
            error("Extra data").python_text(),
            "Extra data: line 1 column 3 (char 2)"
        );
    }

    #[test]
    fn what_the_reader_returns_always_has_its_own_sentence() {
        let deep = format!("{}{}", "[".repeat(MAX_DEPTH + 1), "]".repeat(MAX_DEPTH + 1));
        for text in [
            "",
            "{\"a\": 1,}",
            "{\"a\" 1}",
            "[1 2]",
            "\"abc",
            "\"a\nb\"",
            "\"\\q\"",
            "\"\\u12G4\"",
            "{} x",
            "\u{feff}{}",
            deep.as_str(),
        ] {
            let err = loads(text).expect_err(text);
            assert_ne!(err.describe(), err.msg, "{text:?}: no dedicated message");
        }
    }
}
