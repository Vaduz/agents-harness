//! The seeds that left the ledger's units (`[[retired]]` in `src/agents_harness/harness-template.toml`), read from the
//! bundle (→ docs/decisions/sync.md#外した-seed-の写しは手を入れていなければ消す).
//!
//! A derived repository may still hold the copy that `template apply` placed. The ledger keeps every version the seed had, so
//! that `sync` can tell a copy nobody edited (it equals one of the versions) from an edited one. The first is deleted, and
//! the second is left and reported. The ledger is bundled in the executable, so a derived repository reads the same list
//! as the harness repository.

use super::template_ledger::ledger::{LEDGER, Retired, parse_ledger};
use crate::data;

/// The seeds that left the units, as the bundled ledger lists them. Empty when the ledger is not bundled or cannot be read
/// (the list is unknown, so nothing is asserted).
pub fn bundled() -> Vec<Retired> {
    data::text(LEDGER)
        .and_then(|text| parse_ledger(text).ok())
        .map_or_default(|ledger| ledger.retired)
}

#[cfg(test)]
mod tests {
    use super::*;

    // The bundled ledger is readable and every entry has a past version to compare with.
    #[test]
    fn the_bundled_ledger_lists_retired_seeds_with_versions() {
        let retired = bundled();
        assert!(!retired.is_empty());
        assert!(
            retired
                .iter()
                .all(|item| !item.blobs.is_empty() && !item.path.ends_with('/'))
        );
    }
}
