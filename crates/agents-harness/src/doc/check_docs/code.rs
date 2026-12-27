//! References from code and config files to documents (③④⑤⑥ of the check of the existence of references, and references
//! inside config files).
//!
//! A column (the position where a comment starts) is counted in characters.
//!
//! - `scan` — which files are scanned, the order of the findings, and the tally.
//! - `comments` — where comments start in each language, and the paths in backticks inside comments.
//! - `rust` — reading a Rust source: the lexemes, and the items that exist only for tests.
//! - `refs` — the references from code to documents, and whether the document and the heading exist.
//! - `unknown_docs` — tokens that look like `.md` and do not exist.
//! - `foreign_adr` — how the ADRs of other repositories are written.

pub mod comments;
pub mod foreign_adr;
pub mod refs;
pub mod rust;
pub mod scan;
pub mod unknown_docs;

/// Turns a byte position into a character position.
fn char_at(line: &str, byte: usize) -> usize {
    line[..byte].chars().count()
}
