//! How a text is split into the terms that `doc-search` matches: the one function the documents and the query both go
//! through, so that another way of splitting stands beside this one without changing the rest (→
//! docs/decisions/search.md#既定の語は空白で区切る文字の単語とそのほかの文字の-2-gram-にする). Pure.

use std::ops::RangeInclusive;

use super::morphemes::Morphemes;

/// The way of splitting one search uses, for the documents and the query alike.
pub enum Splitter {
    Pairs,
    Morphemes(Box<Morphemes>),
}

impl Splitter {
    pub fn terms(&self, text: &str) -> Vec<String> {
        match self {
            Splitter::Pairs => terms(text),
            Splitter::Morphemes(morphemes) => morphemes.terms(text),
        }
    }
}

/// The characters that are matched by pairs although they are letters: scripts written without spaces between words, and
/// Hangul, where particles are attached to the words.
const PAIRED: &[RangeInclusive<char>] = &[
    '\u{0E00}'..='\u{0FFF}',   // Thai, Lao, Tibetan
    '\u{1000}'..='\u{109F}',   // Myanmar
    '\u{1100}'..='\u{11FF}',   // Hangul jamo
    '\u{1780}'..='\u{17FF}',   // Khmer
    '\u{2E80}'..='\u{9FFF}',   // CJK radicals and punctuation, kana, bopomofo, compatibility jamo, ideographs
    '\u{A000}'..='\u{A4CF}',   // Yi
    '\u{A960}'..='\u{A97F}',   // Hangul jamo extended-A
    '\u{AC00}'..='\u{D7FF}',   // Hangul syllables and jamo extended-B
    '\u{F900}'..='\u{FAFF}',   // CJK compatibility ideographs
    '\u{FF66}'..='\u{FFDC}',   // halfwidth katakana and hangul
    '\u{1AFF0}'..='\u{1B16F}', // kana supplements
    '\u{20000}'..='\u{3FFFF}', // CJK extensions
];

/// Marks that are not alphabetic but stay inside a word: the combining diacritics (a decomposed `é`) and the marks of
/// the Indic scripts such as the virama (without the two danda, which end sentences).
fn joins(ch: char) -> bool {
    matches!(ch, '\u{0300}'..='\u{036F}' | '\u{0900}'..='\u{0963}' | '\u{0966}'..='\u{0DFF}')
}

/// Whether a character belongs to a word that is matched whole: `_`, and the letters and digits of the scripts that put
/// spaces between words.
fn is_word(ch: char) -> bool {
    if ch.is_ascii() {
        return ch.is_ascii_alphanumeric() || ch == '_';
    }
    (ch.is_alphanumeric() || joins(ch)) && !PAIRED.iter().any(|range| range.contains(&ch))
}

/// The terms of a text. A run of word characters is one term in lower case. A run of other characters that are not spaces
/// (kana, kanji, hangul and so on, and punctuation) gives every pair of neighbouring characters; a run of one character
/// gives nothing.
pub fn terms(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for run in text.split(char::is_whitespace) {
        let mut rest = run;
        while let Some(first) = rest.chars().next() {
            let word = is_word(first);
            let end = rest.find(|ch| is_word(ch) != word).unwrap_or(rest.len());
            let (piece, tail) = rest.split_at(end);
            if word {
                out.push(piece.to_lowercase());
            } else {
                let starts: Vec<usize> = piece.char_indices().map(|(at, _)| at).chain([piece.len()]).collect();
                out.extend(starts.windows(3).map(|window| piece[window[0]..window[2]].to_string()));
            }
            rest = tail;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::terms;

    #[test]
    fn ascii_runs_are_words_and_japanese_runs_are_pairs_of_characters() {
        assert_eq!(terms("Disk の空き"), ["disk", "の空", "空き"]);
        assert_eq!(terms("adr_dir=v2"), ["adr_dir", "v2"]);
        // A symbol run of 2 or more gives pairs; the space and the ASCII word cut the runs.
        assert_eq!(terms("。（x）\u{3000}節"), ["。（", "x"]);
    }

    #[test]
    fn letters_outside_ascii_of_spaced_scripts_stay_in_their_word() {
        assert_eq!(terms("Café ÜBER naïve"), ["café", "über", "naïve"]);
        assert_eq!(terms("Привет, ΜΙΑ λέξη"), ["привет", "μια", "λέξη"]);
        // A decomposed accent and a virama do not cut the word.
        assert_eq!(terms("cafe\u{301}"), ["cafe\u{301}"]);
        assert_eq!(terms("हिन्दी।"), ["हिन्दी"]);
        // Failing example of a word: kanji next to an accented letter is not part of it.
        assert_eq!(terms("é空き"), ["é", "空き"]);
    }

    #[test]
    fn hangul_chinese_and_thai_are_pairs_of_characters() {
        assert_eq!(terms("검색어"), ["검색", "색어"]);
        assert_eq!(terms("磁盘空间"), ["磁盘", "盘空", "空间"]);
        assert_eq!(terms("ดิสก์").len(), 4);
        assert_eq!(terms("ﾃﾞｨ"), ["ﾃﾞ", "ﾞｨ"]);
    }

    #[test]
    fn one_paired_character_alone_is_not_a_term() {
        assert!(terms("鍵").is_empty());
        assert!(terms(" - ").is_empty());
        assert!(terms("").is_empty());
        // Passing examples: two characters are one term, and one letter is a word.
        assert_eq!(terms("鍵盤"), ["鍵盤"]);
        assert_eq!(terms("é"), ["é"]);
    }
}
