//! Links, labels, and the coverage of the table of contents (②③⑦⑧ of the check of the existence of references). The rule
//! for the slug of a heading is in `crate::doc::slug`.
//!
//! - `markdown` — reading the links out of Markdown, and where a link points.
//! - `target` — whether the file and the heading a link points at exist, and the anchors of a document.
//! - `labels` — whether the label of a link names its target.
//! - `index` — whether the table of contents points to all the headings.

pub mod index;
pub mod labels;
pub mod markdown;
pub mod target;
