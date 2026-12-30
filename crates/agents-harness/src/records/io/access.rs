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

/// Whether nothing but a claim may write under the key yet: it has no records, and what would be written would be taken for another's afterwards, since this clone was moved here or the claim names another one.
pub fn held(view: &View) -> bool {
    let Ok(claim) = &view.claim else {
        return false;
    };
    view.standing == Standing::Free && claim.owner.as_ref().map_or(view.moved, |owner| !is_me(owner, &view.me))
}

/// What `access` found, with what there is to say about it. The fields are private so that a caller learns whether the records may be used, or why not, only through a method that says or hands over every sentence: the one of a first claim is said once, and a caller that left it out would lose it.
#[must_use = "the sentence of a first claim is said once: say it or hand it on"]
#[derive(Debug)]
pub struct Access {
    /// The records under the key may be read and written as this repository's.
    usable: bool,
    /// They may be added to now: usable, and not waiting for the Organizer's clone to claim the key.
    writable: bool,
    /// The sentence that says they are not, when they are not.
    refusal: Option<String>,
    /// The sentence of a first claim of older records, which is said once and is for the person too.
    first: Option<String>,
    /// What else there is to say: records that may be this repository's at another key.
    notes: Vec<String>,
}

/// What may be done with the records, once the sentences are said.
#[derive(Clone, Copy, Debug)]
pub struct Allowed {
    /// As in `Access`.
    pub usable: bool,
    /// As in `Access`.
    pub writable: bool,
}

// Each method takes the whole value apart without `..`, so that a new part does not build until every one of them says what it does with it. All of them write to the standard error, which leaves the output of `--json` whole.
impl Access {
    /// Says all there is to say, for a command that goes on to do what it can.
    pub fn say(self) -> Allowed {
        let Access {
            usable,
            writable,
            refusal,
            first,
            notes,
        } = self;
        for line in refusal.iter().chain(&first).chain(&notes) {
            eprintln!("{line}");
        }
        Allowed { usable, writable }
    }

    /// For a command that stops on the refusal and prints it in its own form: says the rest, and hands back the refusal as the reason to stop.
    pub fn say_or_refuse(self) -> Result<(), String> {
        let Access {
            usable: _,
            writable: _,
            refusal,
            first,
            notes,
        } = self;
        for line in first.iter().chain(&notes) {
            eprintln!("{line}");
        }
        refusal.map_or(Ok(()), Err)
    }

    /// For the SessionStart hook, which prints nothing itself: all there is to say, for the context, and the sentence of a first claim again, for the person (empty when there is none).
    pub fn into_context(self) -> (String, String) {
        let Access {
            usable: _,
            writable: _,
            refusal,
            first,
            notes,
        } = self;
        let context: Vec<&str> = refusal.iter().chain(&first).chain(&notes).map(String::as_str).collect();
        (context.join("\n"), first.unwrap_or_default())
    }
}

/// Writes the claim of this clone where its standing asks for it. Returns the sentence of a first claim. A claim that cannot be written (a read-only place, a sandbox) is left for the next time.
fn claim(dirs: &Dirs, view: &View, used: Use) -> Option<String> {
    let owner = view.claim.as_ref().ok()?.owner.as_ref();
    let root = view.root.to_string_lossy();
    let wanted = match view.standing {
        Standing::Unclaimed => true,
        Standing::Free => used == Use::Write || held(view),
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
    let organizer = here.place == Place::Organizer;
    let first = (organizer && used != Use::Check)
        .then(|| claim(dirs, &view, used))
        .flatten();
    let waits = !organizer && held(&view);
    let mut refusal = notice::foreign(dirs, &view, &here.place);
    // `--check` is refused as the write would be. Delivering a queued report asks that way, and keeps the report.
    if waits && used != Use::Read {
        refusal = Some(notice::not_claimed(&view));
    }
    let mut notes = Vec::new();
    if here.place != Place::Outside {
        notes.extend(
            sources::hinted(dirs, &view)
                .iter()
                .map(|found| notice::moved(found, &here.place)),
        );
    }
    Access {
        usable: view.standing.usable() && !(waits && used != Use::Read),
        writable: view.standing.usable() && !waits,
        refusal,
        first,
        notes,
    }
}

/// Why a write for `here` would be refused, for delivering a queued report, which asks nothing else. It claims nothing, so there is no sentence of a first claim to lose.
pub fn refusal_of_check(dirs: &Dirs, here: &Here) -> Option<String> {
    access(dirs, here, Use::Check).refusal
}

/// Whether the records of the repository of the Organizer's clone at `root` may be used. Claims nothing: for a reader that says nothing.
pub fn usable(dirs: &Dirs, root: &std::path::Path) -> bool {
    view(dirs, root).standing.usable()
}

/// Whether the records under `key` are those of the clone at `root` now and may be written: the key is the one of the path, they are not another repository's, and the key is not waiting for its claim. For the
/// watch, which finds repositories from their logs and claims nothing.
pub fn current(dirs: &Dirs, key: &str, root: &std::path::Path) -> bool {
    if key != crate::worker_clone::repo_key(root) {
        return false;
    }
    let view = view(dirs, root);
    view.standing.usable() && !held(&view)
}
