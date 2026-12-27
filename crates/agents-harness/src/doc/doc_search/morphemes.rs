//! The terms of a text by morphological analysis with Sudachi, for a clone that chose it (→
//! docs/decisions/search.md#sudachi-の語は内容語にし動詞と形容詞は辞書形にする). The dictionary is a file given by the
//! caller; the settings are the ones built into the crate, so no file of the searched repository is read for them.

use std::path::Path;

use sudachi::analysis::stateless_tokenizer::StatelessTokenizer;
use sudachi::analysis::{Mode, Tokenize};
use sudachi::config::Config;
use sudachi::dic::dictionary::JapaneseDictionary;

use super::tokens;

/// The parts of speech whose morphemes are terms (the content words, as measured).
const CONTENT: [&str; 8] = ["名詞", "動詞", "形容詞", "副詞", "接頭辞", "感動詞", "連体詞", "接続詞"];
/// The parts of speech whose term is the dictionary form, so that the inflected forms match.
const INFLECTED: [&str; 2] = ["動詞", "形容詞"];
/// The bytes passed to one analysis. The crate refuses an input of about 49 kB.
const PIECE_BYTES: usize = 16 * 1024;

pub struct Morphemes {
    dictionary: JapaneseDictionary,
}

impl Morphemes {
    /// Opens the dictionary file with the built-in settings. The error is the reason.
    pub fn open(dictionary: &Path) -> Result<Morphemes, String> {
        let config = Config::new_embedded().map_err(|err| err.to_string())?;
        Morphemes::with(&config.with_system_dic(dictionary))
    }

    fn with(config: &Config) -> Result<Morphemes, String> {
        let dictionary = JapaneseDictionary::from_cfg(config).map_err(|err| err.to_string())?;
        Ok(Morphemes { dictionary })
    }

    /// The terms of one line, in lower case. A piece that cannot be analysed is split into pairs instead, so that no text
    /// is left unsearchable.
    pub fn terms(&self, line: &str) -> Vec<String> {
        let tokenizer = StatelessTokenizer::new(&self.dictionary);
        let mut out = Vec::new();
        for piece in pieces(line, PIECE_BYTES) {
            let Ok(found) = tokenizer.tokenize(piece, Mode::B, false) else {
                out.extend(tokens::terms(piece));
                continue;
            };
            for morpheme in found.iter() {
                let Some(class) = morpheme.part_of_speech().first() else {
                    continue;
                };
                if !CONTENT.contains(&class.as_str()) {
                    continue;
                }
                let term = if INFLECTED.contains(&class.as_str()) {
                    morpheme.dictionary_form().to_lowercase()
                } else {
                    morpheme.surface().to_lowercase()
                };
                out.push(term);
            }
        }
        out
    }
}

/// `line` cut at character boundaries into pieces of at most `bytes` bytes (`bytes` is 4 or more).
fn pieces(line: &str, bytes: usize) -> impl Iterator<Item = &str> {
    let mut rest = line;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let (piece, tail) = rest.split_at(rest.floor_char_boundary(bytes));
        rest = tail;
        Some(piece)
    })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use sudachi::config::{Config, PathResolver};
    use sudachi::dic::build::DictBuilder;

    use super::{Morphemes, pieces};
    use crate::tempdir::TempDir;

    /// A dictionary of 4 words and 1 connection, written in `dir`.
    fn tiny(dir: &TempDir) -> Morphemes {
        // surface, left, right, cost, display, 6 parts of speech, reading, normalized, dictionary form id, split type,
        // 2 splits, unused.
        let lexicon = "\
空き,0,0,0,空き,名詞,普通名詞,一般,*,*,*,アキ,空き,*,A,*,*,*,*
の,0,0,0,の,助詞,格助詞,*,*,*,*,ノ,の,*,A,*,*,*,*
知る,0,0,0,知る,動詞,一般,*,*,五段-ラ行,終止形-一般,シル,知る,*,A,*,*,*,*
知ら,0,0,0,知ら,動詞,一般,*,*,五段-ラ行,未然形-一般,シラ,知る,2,A,*,*,*,*
";
        let mut builder = DictBuilder::new_system();
        builder.read_conn("1 1\n0 0 0\n".as_bytes()).expect("matrix");
        builder.read_lexicon(lexicon.as_bytes()).expect("lexicon");
        builder.resolve().expect("resolve");
        let mut bytes = Vec::new();
        builder.compile(&mut bytes).expect("compile");
        let file = dir.path.join("tiny.dic");
        fs::write(&file, bytes).expect("dictionary");
        // The built-in settings need a dictionary of the full size, so the test uses the minimal ones.
        let config = Config::minimal_at(PathResolver::from_embedded()).with_system_dic(file);
        Morphemes::with(&config).expect("open")
    }

    #[test]
    fn content_words_are_terms_and_a_verb_is_its_dictionary_form() {
        let dir = TempDir::new("sudachi-dic-").expect("tmp");
        let morphemes = tiny(&dir);
        assert_eq!(morphemes.terms("空きの知ら"), ["空き", "知る"]);
        // A particle alone gives nothing.
        assert!(morphemes.terms("の").is_empty());
        assert!(morphemes.terms("").is_empty());
    }

    #[test]
    fn a_file_that_is_not_a_dictionary_is_an_error() {
        let dir = TempDir::new("sudachi-dic-").expect("tmp");
        let file = dir.path.join("broken.dic");
        fs::write(&file, "not a dictionary").expect("write");
        assert!(Morphemes::open(&file).is_err());
        assert!(Morphemes::open(&dir.path.join("absent.dic")).is_err());
    }

    #[test]
    fn a_long_line_is_cut_at_character_boundaries() {
        assert_eq!(pieces("空き容量", 7).collect::<Vec<_>>(), ["空き", "容量"]);
        assert_eq!(pieces("abc", 4).collect::<Vec<_>>(), ["abc"]);
        assert!(pieces("", 4).next().is_none());
    }
}
