//! The host's conversations of a path that another repository used. The host keeps them by the path of a clone, so a clone at a reused path lists them as its own; the records say whose they were
//! (→ docs/decisions/records.md#前にパスを使っていたリポジトリの会話は自動で選ばず取り込まない).

use std::collections::BTreeSet;
use std::path::Path;

use super::files::under;
use super::view::view;
use crate::message::io::dirs::Dirs;
use crate::records::core::claim::Former;

/// What the records say of the conversations (`claude-<id>`, `codex-<id>`) of the repository at a path.
#[derive(Clone, Debug, Default)]
pub struct Others {
    /// The key had records of another owner.
    pub had: bool,
    /// Conversations the records of another owner name.
    pub theirs: BTreeSet<String>,
    /// Conversations the records of this repository name.
    pub own: BTreeSet<String>,
    /// When the records of another owner last left the key.
    pub left_ms: Option<i64>,
}

/// The conversations as the records of the Organizer's clone at `root` tell them.
pub fn others(dirs: &Dirs, root: &Path) -> Others {
    let view = view(dirs, root);
    let held = under(dirs, &view.key).conversations();
    // An owner with this clone's id is this clone itself: it set its own records aside, or moved away and came back.
    let former: Vec<&Former> = view
        .claim
        .iter()
        .flat_map(|claim| &claim.former)
        .filter(|owner| view.me.id.is_none() || owner.id != view.me.id)
        .collect();
    let mut theirs: BTreeSet<String> = former.iter().flat_map(|owner| owner.conversations.clone()).collect();
    let had = !view.standing.usable() || !former.is_empty();
    let left_ms = former.iter().filter_map(|owner| crate::iso::parse(&owner.at)).max();
    let own = if view.standing.usable() {
        held
    } else {
        theirs.extend(held);
        BTreeSet::new()
    };
    theirs.retain(|conversation| !own.contains(conversation));
    Others {
        had,
        theirs,
        own,
        left_ms,
    }
}
