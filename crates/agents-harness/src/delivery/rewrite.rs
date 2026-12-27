//! Rewrites the mentions in delivered `.md` files into a form that opens in a repository that has the harness installed
//! (→
//! docs/decisions/delivery.md#届ける-md-の-package-内のパスは届け先のパスに書き換える).
//!
//! The rest is in the children, one per meaning space: `references` (the rewrite of mentions and links), `markup` (the
//! ranges of fences, inline code and headings that the rewrite looks at), and `keeps` (the places that are not
//! rewritten).

pub mod keeps;
pub mod markup;
pub mod references;
