//! Where the kept conversations live: `<state>/agents-harness/recall/<repository>/<identifier>.jsonl`, outside every clone (→ docs/decisions/recall.md#発言の保管は-clone-の外にセッションごとの追記だけのファイルで持つ).
//!
//! The directory is the machine's, like the messages' and the tasks'; the repository's key is the one the tasks use (the Organizer's clone's name and a hash of its path), so a Worker's sessions and the Organizer's are in one place.

use std::path::{Path, PathBuf};

use crate::message::io::dirs::Dirs;

/// The directory of every repository's kept conversations: beside the messages and the tasks.
pub fn recall_root(dirs: &Dirs) -> PathBuf {
    dirs.beside("recall")
}

/// The directory of one repository.
pub fn repo_dir(dirs: &Dirs, repo: &str) -> PathBuf {
    recall_root(dirs).join(repo)
}

/// The file of one session.
pub fn session_file(repo_dir: &Path, ident: &str) -> PathBuf {
    repo_dir.join(format!("{ident}.jsonl"))
}

/// The file that tells when a repository was last swept: its modification time is the answer. Its name is not a session's, so nothing that expires files can take it.
pub fn marker(repo_dir: &Path) -> PathBuf {
    repo_dir.join(".sweep")
}

/// The file that keeps what went wrong when saving, for every repository: a failure must not stop a session, but it must be findable.
pub fn errors_file(dirs: &Dirs) -> PathBuf {
    recall_root(dirs).join("errors.jsonl")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::io::dirs::dirs_for;
    use crate::recall::core::plan::is_session_file;

    #[test]
    fn the_places_are_under_the_state_directory_and_only_the_session_file_is_a_sessions_name() {
        let dirs = dirs_for("/s", "/h", "", 1000).unwrap();
        let repo = repo_dir(&dirs, "repo-1234abcd");
        assert_eq!(repo, Path::new("/s/agents-harness/recall/repo-1234abcd"));
        let file = session_file(&repo, "claude-0a1b");
        assert_eq!(file, repo.join("claude-0a1b.jsonl"));
        let names = |path: &Path| path.file_name().unwrap().to_string_lossy().to_string();
        assert!(is_session_file(&names(&file)));
        // Failing: the marker and the errors file are not session files, so expiry can never take them.
        assert!(!is_session_file(&names(&marker(&repo))));
        assert!(!is_session_file(&names(&errors_file(&dirs))));
        assert_eq!(errors_file(&dirs), Path::new("/s/agents-harness/recall/errors.jsonl"));
    }
}
