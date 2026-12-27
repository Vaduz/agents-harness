//! What the pass and its thread share: the decisions made, the reasons said, and when to look again.

use std::collections::{BTreeMap, BTreeSet};

/// What the thread and the pass share.
#[derive(Default)]
pub(super) struct Shared {
    /// The decisions that are final for an installed version (restarted, failed, or not this repository's): see `settle_key`.
    pub(super) settled: BTreeSet<String>,
    /// The reasons already said, so the same one is not said every minute.
    pub(super) said: BTreeSet<String>,
    /// When a held session may be looked at again, by `settle_key`.
    pub(super) retry_at: BTreeMap<String, i64>,
    /// The messages that wait for each session, counted by reading only the message files that changed since the last count.
    pub(super) pending: crate::watch::io::pending_index::PendingIndex,
}
