//! The settings of the requests: read from the Organizer's clone of a repository, because that is the checkout whose settings the owner approved (→ docs/decisions/schedule.md#設定は-organizer-の-clone-のものを読む).

use std::path::Path;

use crate::config::other::section_at;
use crate::schedule::core::spec::{Settings, parse};

/// The requests the settings of the clone at `root` write, or the reason the settings file cannot be read (a broken file is not "no request": the watch says so and delivers nothing).
pub fn read(root: &Path) -> Result<Settings, String> {
    section_at(root, "schedule").map(|section| parse(&section))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;

    #[test]
    fn the_requests_come_from_the_clone_and_a_broken_file_is_a_reason() {
        let scratch = TempDir::new("schedule-settings-").unwrap();
        let config = scratch.path.join(".config");
        std::fs::create_dir_all(&config).unwrap();
        // Passing: no file and no section are no request. Failing: a file that is not TOML.
        assert!(read(&scratch.path).unwrap().items.is_empty());
        std::fs::write(
            config.join("agent-harness.toml"),
            "[[schedule.items]]\nname = \"a\"\nat = \"09:00\"\nmessage = \"m\"\n",
        )
        .unwrap();
        assert_eq!(read(&scratch.path).unwrap().items.len(), 1);
        std::fs::write(config.join("agent-harness.toml"), "[schedule\n").unwrap();
        assert!(read(&scratch.path).is_err());
    }
}
