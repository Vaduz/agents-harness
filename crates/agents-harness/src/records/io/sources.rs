//! The sets of records on this machine that are not under a clone's key, and how each matches the clone.

use std::fs;
use std::path::PathBuf;

use serde_json::{Value, json};

use super::claims;
use super::files::{Counts, Set, names, under, within};
use super::view::{View, live};
use crate::message::io::dirs::{Dirs, ensure_private};
use crate::message::io::store::write_private;
use crate::records::core::claim::Owner;
use crate::records::core::matching::{Asking, Match, Place, Reason, Source, matches, name_of_key};

/// The file of a set-aside set that says where it came from.
const FROM: &str = "from.json";

pub fn aside_dir(dirs: &Dirs) -> PathBuf {
    dirs.beside("set-aside")
}

/// What a set-aside set says about itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origin {
    pub key: String,
    pub owner: Option<Owner>,
    /// The records were taken by `adopt`, or are the originals it kept: they are not offered again.
    pub adopted: bool,
}

/// Writes where the set-aside set `name` came from, making its directory.
pub fn write_from(dirs: &Dirs, name: &str, from: &Origin) -> Result<(), String> {
    ensure_private(&aside_dir(dirs))?;
    let dir = aside_dir(dirs).join(name);
    ensure_private(&dir)?;
    let value = json!({
        "schema": 1,
        "from": from.key,
        "owner": from.owner.as_ref().map(Owner::to_json),
        "adopted": from.adopted,
    });
    write_private(&dir.join(FROM), value.to_string().as_bytes())
}

pub fn read_from(dirs: &Dirs, name: &str) -> Option<Origin> {
    let text = fs::read_to_string(aside_dir(dirs).join(name).join(FROM)).ok()?;
    let value: Value = serde_json::from_str(&text).ok()?;
    Some(Origin {
        key: value.get("from")?.as_str()?.to_string(),
        owner: value.get("owner").and_then(Owner::from_json),
        adopted: value.get("adopted")?.as_bool()?,
    })
}

/// A set of records that is not under the clone's key.
#[derive(Clone, Debug)]
pub struct Found {
    pub source: Source,
    pub set: Set,
    pub counts: Counts,
    pub matched: Match,
}

fn found(view: &View, source: Source, set: Set) -> Found {
    let root = view.root.to_string_lossy();
    let asking = Asking {
        me: &view.me,
        key: &view.key,
        name: view.name(),
        root: &root,
        copies: view.copies,
    };
    Found {
        matched: matches(&source, &asking, &live),
        counts: set.counts(),
        source,
        set,
    }
}

/// The set of records named `name`: the directories of a key (or of a name that is no key), else a set-aside set.
pub fn find(dirs: &Dirs, view: &View, name: &str) -> Option<Found> {
    // A name, never a path.
    if name.is_empty() || name == "." || name == ".." || name.contains('/') {
        return None;
    }
    let set = under(dirs, name);
    if !set.counts().is_empty() {
        let place = if name_of_key(name).is_some() {
            Place::Key
        } else {
            Place::Other
        };
        let owner = claims::read(dirs, name).ok().and_then(|claim| claim.owner);
        let root = owner.is_none().then(|| set.recorded_root(name)).flatten();
        let source = Source {
            name: name.to_string(),
            place,
            owner,
            root,
            from: None,
        };
        return Some(found(view, source, set));
    }
    let from = read_from(dirs, name).filter(|from| !from.adopted)?;
    let set = within(&aside_dir(dirs).join(name));
    let source = Source {
        name: name.to_string(),
        place: Place::SetAside,
        owner: from.owner,
        root: None,
        from: Some(from.key),
    };
    Some(found(view, source, set)).filter(|found| !found.counts.is_empty())
}

/// Every set that is not under the clone's key, in the order of the names: the directories of records, then the set-aside sets.
pub fn all(dirs: &Dirs, view: &View) -> Vec<Found> {
    let mut all_names = names(dirs);
    all_names.remove(&view.key);
    let aside = fs::read_dir(aside_dir(dirs))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().to_string());
    let mut aside: Vec<String> = aside.filter(|name| !all_names.contains(name)).collect();
    aside.sort();
    all_names
        .into_iter()
        .chain(aside)
        .filter_map(|name| find(dirs, view, &name))
        .collect()
}

/// The sets worth telling about without being asked. `empty` says that this repository has no tasks log of its own.
pub fn hinted(dirs: &Dirs, view: &View) -> Vec<Found> {
    let empty = under(dirs, &view.key).counts().tasks == 0;
    all(dirs, view)
        .into_iter()
        .filter(|found| {
            // What was set aside from this clone's own key was set aside here.
            if found.source.from.as_deref() == Some(view.key.as_str()) {
                return false;
            }
            let only_schedule = found.counts.tasks == 0 && found.counts.sessions == 0 && found.counts.cloud == 0;
            match found.matched {
                Match::Certain => true,
                Match::Possible(Reason::Copies | Reason::Origin) => !only_schedule,
                Match::Possible(Reason::Name) => empty && !only_schedule,
                Match::Possible(Reason::Unnamed) => {
                    empty && !only_schedule && found.source.name.starts_with(view.name())
                }
                Match::Stands | Match::No => false,
            }
        })
        .collect()
}
