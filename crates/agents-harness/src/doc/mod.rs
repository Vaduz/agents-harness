//! Document tools.
//!
//! Holds the subcommands docs, markup, terms, claims, drift, doc-search, adr-next, link-inventory and link-sweep. One module per tool,
//! and the small helpers they share go in `common` (the decisions are not shared →
//! src/agents_harness/docs/documentation.md#文書のチェック). The rule for the slug of a heading, which the document
//! check, the translations, and the delivery all read, is in `slug`. The finding, the summary line, the exit code and the
//! output that `markup` and `terms` share are in `report`. What counts as an ADR (the place, the file name, the words of
//! withdrawal) is in `adr_rules`. What `init` and `doctor` say about the findings is in `ways`.

pub mod adr_next;
pub mod adr_rules;
pub mod check_docs;
pub mod check_markup;
pub mod check_terms;
pub mod common;
pub mod doc_claims;
pub mod doc_drift;
pub mod doc_search;
pub mod exemptions;
pub mod link_inventory;
pub mod link_sweep;
pub mod report;
pub mod slug;
pub mod ways;
