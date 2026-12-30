//! Whether a set of records that is not under this clone's key may be this repository's (→ docs/decisions/records.md#移った-clone-の記録は知らせて持ち主が-records-adopt-で移す).

use super::claim::Owner;
use super::standing::Me;

/// Where a set of records is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// Under a key: `<kind>/<name>-<8 hex digits>/`.
    Key,
    /// `set-aside/<name>/`, left there by `records set-aside`.
    SetAside,
    /// A directory of records whose name is not a key (renamed by hand).
    Other,
}

/// A set of records that is not under this clone's key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub name: String,
    pub place: Place,
    /// The owner its claim names (of a set-aside one, the owner it had).
    pub owner: Option<Owner>,
    /// The Organizer's clone the records themselves name, when there is no owner.
    pub root: Option<String>,
    /// The key a set-aside set was under.
    pub from: Option<String>,
}

impl Source {
    /// The Organizer's clone the records were kept for.
    pub fn recorded_root(&self) -> Option<&str> {
        self.owner
            .as_ref()
            .map(|owner| owner.root.as_str())
            .or(self.root.as_deref())
    }
}

/// What is at a path now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Live {
    Nothing,
    /// A git clone, with the id it has.
    Clone(Option<String>),
}

/// Why records may be this repository's, without being certainly so.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// More than one clone has this clone's id (a copy of a directory).
    Copies,
    /// The same `origin`.
    Origin,
    /// Nothing claims them, and the directory had this clone's name.
    Name,
    /// Nothing claims them, and their directory is not named as a key.
    Unnamed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Match {
    /// The claim names this clone, and no other clone has its id.
    Certain,
    Possible(Reason),
    /// Another clone stands where the records were kept: they are not taken.
    Stands,
    No,
}

/// This clone, as the matching needs it.
pub struct Asking<'a> {
    pub me: &'a Me,
    pub key: &'a str,
    pub name: &'a str,
    pub root: &'a str,
    /// Another clone has the same id.
    pub copies: bool,
}

/// The directory name a key was made of: the part before `-<8 hex digits>`. None for a name that is not a key.
pub fn name_of_key(key: &str) -> Option<&str> {
    let (name, hash) = key.rsplit_once('-')?;
    (!name.is_empty() && hash.len() == 8 && hash.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')))
        .then_some(name)
}

/// How the records of `source` match the clone that asks. `live` says what is at a path now; `safe_name` is the clone's directory name as a key writes it.
pub fn matches(source: &Source, asking: &Asking, live: &dyn Fn(&str) -> Live) -> Match {
    let stands = source.place == Place::Key
        && source
            .recorded_root()
            .is_some_and(|root| root != asking.root && live(root) != Live::Nothing);
    if stands {
        return Match::Stands;
    }
    if let Some(owner) = &source.owner {
        if owner.id.is_some() && owner.id == asking.me.id {
            return if asking.copies {
                Match::Possible(Reason::Copies)
            } else {
                Match::Certain
            };
        }
        return if owner.origin.is_some() && owner.origin == asking.me.origin {
            Match::Possible(Reason::Origin)
        } else {
            Match::No
        };
    }
    let same_name = |key: &str| name_of_key(key) == Some(asking.name);
    match source.place {
        Place::Key if same_name(&source.name) => Match::Possible(Reason::Name),
        // What was set aside from this clone's own key was set aside as not its own.
        Place::SetAside
            if source
                .from
                .as_deref()
                .is_some_and(|from| from != asking.key && same_name(from)) =>
        {
            Match::Possible(Reason::Name)
        }
        Place::Other => Match::Possible(Reason::Unnamed),
        Place::Key | Place::SetAside => Match::No,
    }
}

#[cfg(test)]
mod tests;
