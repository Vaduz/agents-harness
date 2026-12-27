//! The parts of a pair that a generator writes from the source in each language. The pair check leaves them to the
//! generator: the hashes of the table cover only the rest of a section, so that "only the original changed" is still
//! reported for the prose when the generated lines of both languages changed with it.

use crate::cli::Group;
use crate::devtools::doctor_doc;
use crate::doc::slug;
use crate::i18n::Lang;
use crate::i18n::sections::Part;

/// What of a pair is generated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::devtools) enum Generated {
    /// Nothing: the whole translation is written by hand.
    Nothing,
    /// The whole of both documents (`commands-doc`). The translation leaves out the sections of the developer subcommands,
    /// which are the last group of the original.
    CommandReference,
    /// The lines of the conditions of each item (`doctor-doc`).
    ConditionLines,
}

impl Generated {
    /// The part of a section's body that the hash of the table covers.
    pub(super) fn hand_written(self, lang: Lang, part: &Part) -> Part {
        let body = match self {
            Generated::Nothing => part.body.clone(),
            Generated::CommandReference => String::new(),
            Generated::ConditionLines => doctor_doc::without_condition_lines(lang, &part.body),
        };
        Part { body, ..part.clone() }
    }

    /// Removes from the original the sections that the translation does not have: from the heading of the developer group
    /// to the end. Every other difference of the headings stays a mismatch.
    pub(super) fn cut(self, original: &mut Vec<Part>) {
        if self != Generated::CommandReference {
            return;
        }
        let first = slug::slugify_heading(&Group::Develop.name_in(Lang::Ja));
        if let Some(at) = original.iter().position(|part| part.level == 2 && part.slug == first) {
            original.truncate(at);
        }
    }
}
