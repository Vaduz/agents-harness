//! Where `harness schedule` was typed: the repository's key and the Organizer's clone, whose settings the requests are read from.

use std::path::PathBuf;

use crate::clone_place::here;
use crate::msg;
use crate::worker_clone::Place;

/// The repository the command was typed in: the key of its log, and the Organizer's clone.
pub struct Repository {
    pub key: String,
    pub root: PathBuf,
}

/// The repository, or the reason there is none (a directory that is not a clone of a repository).
pub fn repository() -> Result<Repository, String> {
    let here = here();
    if here.place == Place::Outside {
        return Err(msg!(
            "schedule.outside",
            "この場所（{name}）は、Organizer の clone でも Worker の clone でもないので、予定を持つリポジトリが無い",
            name = here.name
        ));
    }
    Ok(Repository {
        key: here.repo,
        root: here.organizer_root,
    })
}
