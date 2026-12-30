//! What one Organizer's clone finds under its key: who it says it is, what the claim says, and the standing of the records. Reads only.

use std::path::{Path, PathBuf};

use super::files::under;
use super::{claims, clone_id};
use crate::clone_place::origin_of;
use crate::message::io::dirs::Dirs;
use crate::records::core::claim::Claim;
use crate::records::core::matching::Live;
use crate::records::core::standing::{Me, Standing, Why, judge};
use crate::worker_clone::repo_key;

#[derive(Clone, Debug)]
pub struct View {
    pub key: String,
    /// The Organizer's clone.
    pub root: PathBuf,
    pub me: Me,
    /// Err when the claim file of the key cannot be read.
    pub claim: Result<Claim, ()>,
    pub standing: Standing,
    /// Another clone has this clone's id (a copy of the directory).
    pub copies: bool,
    /// This clone's id is claimed at a key that no clone with the id is left at.
    pub moved: bool,
}

impl View {
    /// The clone's directory name, as a key writes it.
    pub fn name(&self) -> &str {
        crate::records::core::matching::name_of_key(&self.key).unwrap_or(&self.key)
    }
}

/// What is at `root` now.
pub fn live(root: &str) -> Live {
    let dir = Path::new(root);
    if dir.join(".git").exists() {
        Live::Clone(clone_id::read(dir))
    } else {
        Live::Nothing
    }
}

/// The view of the Organizer's clone at `root`.
pub fn view(dirs: &Dirs, root: &Path) -> View {
    let key = repo_key(root);
    let me = Me {
        id: clone_id::read(root),
        origin: origin_of(root),
    };
    let claim = claims::read(dirs, &key);
    let (mut moved, mut copies) = (false, false);
    if me.id.is_some() {
        for (other, claim) in claims::all(dirs) {
            let Some(owner) = claim.owner.filter(|owner| other != key && owner.id == me.id) else {
                continue;
            };
            if live(&owner.root) == Live::Clone(me.id.clone()) && Path::new(&owner.root) != root {
                copies = true;
            } else {
                moved = true;
            }
        }
    }
    let has_records = !under(dirs, &key).counts().is_empty();
    let standing = match &claim {
        Ok(claim) => judge(claim.owner.as_ref(), &me, has_records, moved),
        Err(()) if has_records => Standing::Foreign(Why::Unreadable),
        Err(()) => Standing::Free,
    };
    View {
        key,
        root: root.to_path_buf(),
        me,
        claim,
        standing,
        copies,
        moved,
    }
}
