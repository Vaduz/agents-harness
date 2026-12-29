//! The live sessions of the machine, each with whether it works in a given clone. This is the one place that answers "the sessions of this clone": the phases guard, the reset of a Worker's clone and the tmp cleanup read it.

use std::path::Path;

use crate::watch::core::types::session::AgentSessionRow;
use crate::watch::io::sessions::SessionsReader;

/// Every session on the machine now, read from the same place `harness sessions` reads, with whether its working directory is `clone` or below it. A record keeps the directory as the CLI wrote it, so the links of both sides are
/// resolved before they are compared; a path that cannot be resolved is compared as written.
pub fn read_in(clone: &Path) -> Vec<(AgentSessionRow, bool)> {
    let rows = SessionsReader::from_env().read(crate::clock::now_ms(), std::process::id());
    mark(rows, clone, &real)
}

pub fn real(path: &Path) -> std::path::PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// `rows`, each with whether its working directory is in `clone` once `resolve` has been applied to both.
pub fn mark(
    rows: Vec<AgentSessionRow>,
    clone: &Path,
    resolve: &dyn Fn(&Path) -> std::path::PathBuf,
) -> Vec<(AgentSessionRow, bool)> {
    let clone = resolve(clone);
    rows.into_iter()
        .map(|row| {
            let inside = crate::worker_clone::inside(&resolve(Path::new(&row.cwd)), &clone);
            (row, inside)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn row(cwd: &str) -> AgentSessionRow {
        let mut row = crate::test_support::session_row();
        row.cwd = cwd.to_string();
        row
    }

    #[test]
    fn a_session_is_in_the_clone_after_links_are_resolved_and_a_sibling_with_the_same_start_is_not() {
        // `/link/app` is a symbolic link to `/w/app`.
        let resolve = |path: &Path| match path.strip_prefix("/link/app") {
            Ok(rest) => Path::new("/w/app").join(rest),
            Err(_) => PathBuf::from(path),
        };
        let rows = vec![row("/w/app"), row("/w/app/sub"), row("/w/app2"), row("/w")];
        let got: Vec<bool> = mark(rows.clone(), Path::new("/link/app"), &resolve)
            .into_iter()
            .map(|(_, inside)| inside)
            .collect();
        assert_eq!(got, [true, true, false, false]);
        let linked = vec![row("/link/app/sub")];
        assert!(mark(linked, Path::new("/w/app"), &resolve)[0].1);
    }
}
