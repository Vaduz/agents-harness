//! The merge of the two settings files by their table headings and keys, for a file that `git merge-file` cannot merge.
//!
//! In these files a comment stands directly above its key, so a change of the template to the comment and a value the
//! repository wrote are neighbouring lines, which `git merge-file` joins into one conflict. Here each heading and each
//! key, commented or not, is merged on its own, and so is the text between two of them (→
//! docs/decisions/template.md#設定ファイルの衝突は見出しとキーごとのマージで解く).
//!
//! It works on text only: no git and no files. It returns None for everything it is not certain of, and the caller then
//! keeps what `git merge-file` returned, a conflict that writes nothing.
//!
//! - `lines` — splits a text into headings, keys, and the other lines.
//! - `replay` — the rules that apply what the repository did to the base onto the new template.
//! - `values` — checks the values of the result as TOML.

mod lines;
mod replay;
mod values;

use crate::agents::guard_cases::CASES_REL;
use crate::config::load::CONFIG_REL;

/// Whether the file `rel` of a derived repository is merged here after a conflict.
pub(super) fn covers(rel: &str) -> bool {
    rel == CONFIG_REL || rel == CASES_REL
}

/// The merge of `ours` (the file of the repository) and `theirs` (the new template) over `base`. None if any step is
/// not certain.
pub(super) fn merge(ours: &[u8], base: &[u8], theirs: &[u8]) -> Option<Vec<u8>> {
    let text = |bytes| std::str::from_utf8(bytes).ok();
    let (ours, base, theirs) = (text(ours)?, text(base)?, text(theirs)?);
    let sides = replay::Sides::new(lines::items(base)?, lines::items(ours)?, lines::items(theirs)?)?;
    let merged = sides.replay()?;
    values::hold(&sides, [ours, base, theirs, &merged]).then(|| merged.into_bytes())
}

#[cfg(test)]
mod tests;
