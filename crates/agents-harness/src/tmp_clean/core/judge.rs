//! Which entries of `tmp/` may be deleted, and whether a clone's task lets any of them be (→ docs/decisions/tmp-clean.md#担当が終わった-worker-の作業用のディレクトリは破棄する).
//!
//! What is left alone is decided first, so that a doubt keeps the entry: only a real directory (a link is never followed) whose name has an owner, that git does not track, and whose owner is not any conversation
//! that is running now is deleted. The owner is decided by the conversation id: the 8 characters in the name are the first 8 characters of the id of a session, and a name that none of the running conversations
//! has belongs to a conversation that is over. This holds after `/clear` too, which changes the id while the process lives on. What cannot be read (the list of sessions, an id of a session in the clone) deletes nothing.

use super::name;
use crate::tasks::core::state::Phase;
use crate::worker_clone::Place;

/// What an entry of `tmp/` is, as `symlink_metadata` says (a link is not followed).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Directory,
    Link,
    Other,
}

/// Whether the conversation that a name belongs to is running now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    /// The 8 characters are the start of the id of a conversation that is running.
    Alive,
    /// None of the running conversations has them: the conversation is over.
    Ended,
}

/// One entry directly under `tmp/`, with what the reading found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub kind: Kind,
    /// Whether git tracks any file under it. A reading that could not be made counts as tracked.
    pub tracked: bool,
    pub owner: Owner,
}

/// Why an entry is left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keep {
    NotDirectory,
    NoOwnerInName,
    Tracked,
    OwnerAlive,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Delete,
    Keep(Keep),
}

/// What to do with `entry`.
pub fn judge(entry: &Entry) -> Verdict {
    if entry.kind != Kind::Directory {
        return Verdict::Keep(Keep::NotDirectory);
    }
    if name::parse(&entry.name).is_none() {
        return Verdict::Keep(Keep::NoOwnerInName);
    }
    if entry.tracked {
        return Verdict::Keep(Keep::Tracked);
    }
    match entry.owner {
        Owner::Alive => Verdict::Keep(Keep::OwnerAlive),
        Owner::Ended => Verdict::Delete,
    }
}

/// Why nothing in a clone is deleted, when it is not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skip {
    NotWorkerClone,
    NoTask,
    /// Being worked, or sent back after a report.
    Working,
    Reported,
}

/// Whether the task of the clone lets its working directories go: only a Worker clone whose task is over (accepted or withdrawn). A task that is being worked or rejected is the one a restart after a crash
/// recovers from these directories, and a reported one waits for the Organizer, who may send it back.
pub fn gate(place: &Place, phase: Option<Phase>) -> Result<(), Skip> {
    if !matches!(place, Place::Worker { .. }) {
        return Err(Skip::NotWorkerClone);
    }
    match phase {
        None => Err(Skip::NoTask),
        Some(Phase::Done) => Ok(()),
        Some(Phase::Working) => Err(Skip::Working),
        Some(Phase::Reported) => Err(Skip::Reported),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, kind: Kind, tracked: bool, owner: Owner) -> Entry {
        Entry {
            name: name.into(),
            kind,
            tracked,
            owner,
        }
    }

    fn worker() -> Place {
        Place::Worker {
            number: 2,
            organizer: "repo".into(),
        }
    }

    #[test]
    fn a_directory_of_an_ended_owner_that_git_does_not_track_is_deleted_and_every_doubt_keeps_it() {
        let own = "claude-0123abcd-x";
        // Failing: the one case that deletes. Passing: each way to keep.
        assert_eq!(
            judge(&entry(own, Kind::Directory, false, Owner::Ended)),
            Verdict::Delete
        );
        for (label, given, want) in [
            (
                "a file",
                entry(own, Kind::Other, false, Owner::Ended),
                Keep::NotDirectory,
            ),
            (
                "a link, which is never followed",
                entry(own, Kind::Link, false, Owner::Ended),
                Keep::NotDirectory,
            ),
            (
                "a date form",
                entry("2026-11-13-notes", Kind::Directory, false, Owner::Ended),
                Keep::NoOwnerInName,
            ),
            (
                "a person's directory",
                entry("material", Kind::Directory, false, Owner::Ended),
                Keep::NoOwnerInName,
            ),
            (
                "git tracks a file in it",
                entry(own, Kind::Directory, true, Owner::Ended),
                Keep::Tracked,
            ),
            (
                "the owner is alive",
                entry(own, Kind::Directory, false, Owner::Alive),
                Keep::OwnerAlive,
            ),
        ] {
            assert_eq!(judge(&given), Verdict::Keep(want), "{label}");
        }
    }

    #[test]
    fn only_a_worker_clone_whose_task_is_over_lets_its_directories_go() {
        // Failing: the task is over in a Worker's clone. Passing: it is being worked, rejected after a report (working again), reported, there is none, and the clone is the Organizer's or neither.
        assert_eq!(gate(&worker(), Some(Phase::Done)), Ok(()));
        assert_eq!(gate(&worker(), Some(Phase::Working)), Err(Skip::Working));
        assert_eq!(gate(&worker(), Some(Phase::Reported)), Err(Skip::Reported));
        assert_eq!(gate(&worker(), None), Err(Skip::NoTask));
        assert_eq!(gate(&Place::Organizer, Some(Phase::Done)), Err(Skip::NotWorkerClone));
        assert_eq!(gate(&Place::Outside, Some(Phase::Done)), Err(Skip::NotWorkerClone));
    }
}
