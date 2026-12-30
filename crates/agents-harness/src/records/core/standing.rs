//! Whose the records under a clone's key are, from the claim of the key and what the clone says of itself (→ docs/decisions/records.md#記録の持ち主は-clone-の-git-ディレクトリの-id-と-claim-で決める).

use super::claim::Owner;

/// What the Organizer's clone says of itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Me {
    pub id: Option<String>,
    pub origin: Option<String>,
}

/// Why records are not this clone's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// Another clone claims them and has the same `origin`: the repository cloned again here, or a second group of clones. The owner of the machine says which.
    SameOrigin,
    /// Another repository claims them.
    Other,
    /// Nothing claims them, and this clone was moved here: its own records are at another key, so these were left by another.
    MovedHere,
    /// The claim of the key cannot be read.
    Unreadable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    /// There are no records under the key.
    Free,
    /// The claim names this clone.
    Own,
    /// Records written by an earlier version, which no claim names: this clone's.
    Unclaimed,
    Foreign(Why),
}

impl Standing {
    /// Whether the records under the key may be read and written as this repository's.
    pub fn usable(self) -> bool {
        !matches!(self, Standing::Foreign(_))
    }
}

/// Whether the owner is the clone that says `me`. An id that was written is compared; without one, the `origin` is all there is.
pub fn is_me(owner: &Owner, me: &Me) -> bool {
    match &owner.id {
        Some(id) => me.id.as_ref() == Some(id),
        None => owner.origin == me.origin,
    }
}

/// The standing of the key of a clone: the owner its claim names, whether there are records, and whether the clone's own id is claimed at another key that no clone with the id is left at.
pub fn judge(owner: Option<&Owner>, me: &Me, has_records: bool, moved_here: bool) -> Standing {
    if !has_records {
        return Standing::Free;
    }
    match owner {
        Some(owner) if is_me(owner, me) => Standing::Own,
        Some(owner) if owner.origin.is_some() && owner.origin == me.origin => Standing::Foreign(Why::SameOrigin),
        Some(_) => Standing::Foreign(Why::Other),
        None if moved_here => Standing::Foreign(Why::MovedHere),
        None => Standing::Unclaimed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

    fn owner(id: Option<&str>, origin: Option<&str>) -> Owner {
        Owner {
            id: id.map(str::to_string),
            origin: origin.map(str::to_string),
            root: "/w/app".into(),
            at: "2026-12-30T00:00:00.000Z".into(),
        }
    }

    fn me(id: Option<&str>, origin: Option<&str>) -> Me {
        Me {
            id: id.map(str::to_string),
            origin: origin.map(str::to_string),
        }
    }

    #[test]
    fn the_records_under_a_key_are_the_clones_only_when_the_claim_names_it_or_nothing_does() {
        let (x, y) = (Some("example.com/me/x"), Some("example.com/me/y"));
        let cases = [
            // Passing: the id, whatever became of the origin (renamed on the host); no id on the claim and the same origin, or none on either side.
            (Some(owner(Some(A), x)), me(Some(A), x), Standing::Own),
            (Some(owner(Some(A), x)), me(Some(A), y), Standing::Own),
            (Some(owner(Some(A), None)), me(Some(A), None), Standing::Own),
            (Some(owner(None, x)), me(Some(B), x), Standing::Own),
            (Some(owner(None, None)), me(Some(B), None), Standing::Own),
            (None, me(Some(A), x), Standing::Unclaimed),
            // Failing: another id with the same origin, another repository, no origin at all, a clone without the id the claim has, and a claim without an id against another origin.
            (
                Some(owner(Some(A), x)),
                me(Some(B), x),
                Standing::Foreign(Why::SameOrigin),
            ),
            (Some(owner(Some(A), x)), me(Some(B), y), Standing::Foreign(Why::Other)),
            (
                Some(owner(Some(A), None)),
                me(Some(B), None),
                Standing::Foreign(Why::Other),
            ),
            (Some(owner(Some(A), x)), me(None, x), Standing::Foreign(Why::SameOrigin)),
            (Some(owner(None, x)), me(Some(A), y), Standing::Foreign(Why::Other)),
            (Some(owner(None, x)), me(Some(A), None), Standing::Foreign(Why::Other)),
        ];
        for (owner, me, want) in cases {
            assert_eq!(judge(owner.as_ref(), &me, true, false), want, "{owner:?} {me:?}");
            // With no records there is nothing to keep apart.
            assert_eq!(judge(owner.as_ref(), &me, false, false), Standing::Free);
        }
    }

    #[test]
    fn records_nothing_claims_are_not_taken_by_a_clone_that_was_moved_here() {
        // Failing: the clone's own records are at another key. Passing: the same clone where it never moved.
        let here = me(Some(A), None);
        assert_eq!(judge(None, &here, true, true), Standing::Foreign(Why::MovedHere));
        assert_eq!(judge(None, &here, true, false), Standing::Unclaimed);
        // A claim that names the clone stays its own, also after it moved back.
        assert_eq!(judge(Some(&owner(Some(A), None)), &here, true, true), Standing::Own);
    }
}
