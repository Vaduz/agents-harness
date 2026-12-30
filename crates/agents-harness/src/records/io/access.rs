//! What a command or a hook may do with the records of its repository, and the claim it makes on the way (→ docs/decisions/records.md#claim-するのは-organizer-の-clone-のコマンドと-sessionstart-だけ).
//!
//! Only a command or the SessionStart hook run in the Organizer's clone claims, and only for its own repository. A Worker's clone reads the claim; the watch never claims; `--check` writes nothing.

use super::files::under;
use super::view::{View, view};
use super::{claims, clone_id, notice, sources};
use crate::clone_place::Here;
use crate::message::io::dirs::Dirs;
use crate::records::core::claim::Owner;
use crate::records::core::standing::{Standing, is_me};
use crate::worker_clone::Place;

/// What the caller is about to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Use {
    Read,
    /// It is about to write records.
    Write,
    /// A form that promises to write nothing.
    Check,
}

impl Use {
    /// The use of a command that writes, and of its `--check`.
    pub fn writing(check: bool) -> Use {
        if check { Use::Check } else { Use::Write }
    }
}

#[derive(Clone, Debug)]
pub struct Access {
    /// The records under the key may be read and written as this repository's.
    pub usable: bool,
    /// The sentence that says they are not, when they are not.
    pub refusal: Option<String>,
    /// What else there is to say: the first claim of older records, and records that may be this repository's at another key.
    pub notes: Vec<String>,
}

impl Access {
    /// The refusal and the notes, for a caller that says all of them.
    pub fn lines(&self) -> impl Iterator<Item = &String> {
        self.refusal.iter().chain(&self.notes)
    }

    /// Says the refusal and the notes on the standard error, which leaves the output of `--json` whole.
    pub fn say(&self) {
        for line in self.lines() {
            eprintln!("{line}");
        }
    }
}

/// Writes the claim of this clone where its standing asks for it. Returns the sentence of a first claim. A claim that cannot be written (a read-only place, a sandbox) is left for the next time.
fn claim(dirs: &Dirs, view: &View, used: Use) -> Option<String> {
    let owner = view.claim.as_ref().ok()?.owner.as_ref();
    let root = view.root.to_string_lossy();
    let wanted = match view.standing {
        Standing::Unclaimed => true,
        Standing::Free => used == Use::Write,
        // A renamed or rewritten origin, and an id that could not be written before.
        Standing::Own => owner
            .is_some_and(|owner| owner.id.is_none() || owner.origin != view.me.origin || owner.root.as_str() != root),
        Standing::Foreign(_) => false,
    };
    if !wanted {
        return None;
    }
    let _lock = claims::hold(dirs, &view.key).ok()?;
    // Read again under the lock: another process may have claimed in between.
    let mut now = claims::read(dirs, &view.key).ok()?;
    let taken = match view.standing {
        Standing::Unclaimed => now.owner.is_some(),
        Standing::Own => !now.owner.as_ref().is_some_and(|owner| is_me(owner, &view.me)),
        Standing::Free | Standing::Foreign(_) => false,
    };
    if taken {
        return None;
    }
    let id = clone_id::ensure(&view.root);
    let made = Owner {
        id,
        origin: view.me.origin.clone(),
        root: root.to_string(),
        at: crate::iso::format(crate::clock::now_ms()),
    };
    let same = now
        .owner
        .as_ref()
        .is_some_and(|owner| (&owner.id, &owner.origin, &owner.root) == (&made.id, &made.origin, &made.root));
    if same {
        return None;
    }
    now.owner = Some(made);
    claims::write(dirs, &view.key, &now).ok()?;
    (view.standing == Standing::Unclaimed).then(|| notice::first_claim(view, under(dirs, &view.key).counts()))
}

/// The access of the repository of `here`, claiming on the way when `here` is the Organizer's clone.
pub fn access(dirs: &Dirs, here: &Here, used: Use) -> Access {
    let view = view(dirs, &here.organizer_root);
    let mut notes = Vec::new();
    if here.place == Place::Organizer && used != Use::Check {
        notes.extend(claim(dirs, &view, used));
    }
    let refusal = notice::foreign(dirs, &view, &here.place);
    if here.place != Place::Outside {
        notes.extend(sources::hinted(dirs, &view).iter().map(notice::moved));
    }
    Access {
        usable: view.standing.usable(),
        refusal,
        notes,
    }
}

/// Whether the records of the repository of the Organizer's clone at `root` may be used. Claims nothing: for the watch, and for a reader that says nothing.
pub fn usable(dirs: &Dirs, root: &std::path::Path) -> bool {
    view(dirs, root).standing.usable()
}

/// Whether the records under `key` are those of the clone at `root` now: the key is the one of the path, and they are not another repository's. For the watch, which finds repositories from their logs.
pub fn current(dirs: &Dirs, key: &str, root: &std::path::Path) -> bool {
    key == crate::worker_clone::repo_key(root) && usable(dirs, root)
}
