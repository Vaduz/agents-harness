//! Which way of splitting this clone's search uses, and the line that says why another one is used instead (→
//! docs/decisions/search.md#辞書が使えないときは文字-2-gram-で探し1-行で伝える).

use std::path::Path;

use super::morphemes::Morphemes;
use super::tokens::Splitter;
use crate::msg;
use crate::sudachi_dict::{self, Choice};

/// The way of splitting the clone chose, and the line that says why another one is used instead.
pub fn splitter(root: &Path) -> (Splitter, Option<String>) {
    match sudachi_dict::choice() {
        Choice::Bigram => (Splitter::Pairs, None),
        Choice::Unknown(value) => (
            Splitter::Pairs,
            Some(msg!(
                "doc_search.unknown_tokenizer",
                "[docs] search_tokenizer の値 {value} は使えないので、2 文字ずつの語で検索した（bigram か sudachi を指定する）",
                value = value
            )),
        ),
        Choice::Sudachi => sudachi(sudachi_dict::installed(root).as_deref()),
    }
}

/// Sudachi with the dictionary file, or the pairs and the line that says why when it is absent or cannot be loaded.
fn sudachi(dictionary: Option<&Path>) -> (Splitter, Option<String>) {
    let Some(file) = dictionary else {
        let line = msg!(
            "doc_search.no_dictionary",
            "Sudachi の辞書が無いので、2 文字ずつの語で検索した。辞書をインストールする: harness install"
        );
        return (Splitter::Pairs, Some(line));
    };
    match Morphemes::open(file) {
        Ok(morphemes) => (Splitter::Morphemes(Box::new(morphemes)), None),
        Err(why) => {
            let line = msg!(
                "doc_search.broken_dictionary",
                "Sudachi の辞書を読めないので、2 文字ずつの語で検索した（{why}）。",
                why = why
            );
            (Splitter::Pairs, Some(line))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Splitter, sudachi};

    #[test]
    fn without_a_usable_dictionary_the_pairs_are_used_and_a_line_says_why() {
        let (splitter, note) = sudachi(None);
        assert!(matches!(splitter, Splitter::Pairs));
        assert!(note.expect("a line with the reason").contains("harness install"));
        let (splitter, note) = sudachi(Some(std::path::Path::new("/no/such/system_small.dic")));
        assert!(matches!(splitter, Splitter::Pairs));
        assert!(!note.expect("a line with the reason").contains("harness install"));
    }
}
