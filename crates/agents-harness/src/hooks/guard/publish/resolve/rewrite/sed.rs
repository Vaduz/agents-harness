//! `sed -i`: the file keeps its content and takes what the script puts in, which has to be readable from the line.

use super::super::{Target, Value, Walk, Written, literal_start};
use crate::hooks::guard::publish::gh::{literal, strip};
use crate::hooks::guard::publish::shell::Word;

/// For a flag of `sed` that gives a script: whether the script is in a file, and the value written with the flag.
fn script_flag(word: &Word, text: &str) -> Option<(bool, Option<Word>)> {
    if let Some(long) = text.strip_prefix("--") {
        let (name, value) = long
            .split_once('=')
            .map_or((long, None), |(name, _)| (name, Some(name.len() + 3)));
        let from_file = match name {
            "expression" => false,
            "file" => true,
            _ => return None,
        };
        return Some((from_file, value.map(|at| strip(word, at))));
    }
    let cluster = text.strip_prefix('-')?;
    for (at, ch) in cluster.char_indices() {
        match ch {
            'e' | 'f' => {
                let rest = strip(word, at + 2);
                let alone = literal(&rest) == Some("");
                return Some((ch == 'f', (!alone).then_some(rest)));
            }
            // The rest of the word is the suffix of the backup.
            'i' => return None,
            _ => {}
        }
    }
    None
}

impl Walk<'_> {
    /// Records the files `sed -i` edits, with their content and what is put in.
    pub(super) fn edited_in_place(&mut self, index: usize, args: &[Word]) {
        let (files, inserted) = self.sed(index, args);
        for word in files {
            let mut value = self.file(&word, index);
            value.add(inserted.clone());
            let path = self.path(&word);
            self.written.push(Written {
                target: Target::File { word, path },
                value,
            });
        }
    }

    /// The files a `sed` edits, and what its scripts hold. A script is the value of `-e` or `-f` (attached or the next
    /// word), else the first argument.
    fn sed(&self, index: usize, args: &[Word]) -> (Vec<Word>, Value) {
        let (mut inserted, mut plain, mut scripted) = (Value::default(), Vec::new(), false);
        let mut args = args.iter();
        while let Some(word) = args.next() {
            let text = literal_start(word).unwrap_or_default();
            let Some((from_file, attached)) = script_flag(word, text) else {
                // BSD `sed -i ''` takes an empty suffix as a word of its own.
                let empty = word.is_empty() || literal(word) == Some("");
                if !(empty || text.starts_with('-') && text.len() > 1) {
                    plain.push(word.clone());
                }
                continue;
            };
            scripted = true;
            let Some(script) = attached.or_else(|| args.next().cloned()) else {
                continue;
            };
            inserted.add(if from_file {
                self.file(&script, index)
            } else {
                self.word(&script)
            });
        }
        if !scripted && !plain.is_empty() {
            inserted.add(self.word(&plain.remove(0)));
        }
        (plain, inserted)
    }
}
