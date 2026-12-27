//! The agent sessions whose working directory is in a clone.

use std::path::Path;

use crate::phases::core::guard::Seen;
use crate::watch::io::sessions::in_clone::read_in;

/// The sessions in the clone at `clone`, read from the same place `harness sessions` reads. The paths are compared after their links are resolved, since a record keeps the directory as the CLI wrote it.
pub fn seen_in(clone: &Path) -> Vec<Seen> {
    read_in(clone)
        .into_iter()
        .filter(|(_, inside)| *inside)
        .map(|(row, _)| Seen {
            pid: row.pid,
            status: row.status,
            is_self: row.is_self,
        })
        .collect()
}
