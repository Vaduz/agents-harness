//! What the repository did to the base, applied onto the new template.
//!
//! The headings and keys of the base that the other two texts still have are the points the three texts are cut at.
//! Each of those lines is merged on its own, and so is the text between two of them (below, a gap). A new key of the
//! template and a key or table of the repository's own are part of a gap.

use std::collections::{BTreeMap, BTreeSet};

use super::lines::{Item, Slot, items};

/// The three texts, and where each heading and key of the base stands in the other two.
pub(super) struct Sides<'a> {
    pub(super) base: Vec<Item<'a>>,
    pub(super) theirs: Vec<Item<'a>>,
    pub(super) ours: Vec<Item<'a>>,
    in_ours: BTreeMap<usize, usize>,
    /// Index in `base` → index in `theirs`.
    pub(super) in_theirs: BTreeMap<usize, usize>,
}

impl<'a> Sides<'a> {
    /// None if the base has a heading or key twice, or if a side has one twice with no way to tell which is which.
    pub(super) fn new(base: Vec<Item<'a>>, ours: Vec<Item<'a>>, theirs: Vec<Item<'a>>) -> Option<Sides<'a>> {
        let mut seen = BTreeSet::new();
        if base
            .iter()
            .filter_map(|item| item.slot.as_ref())
            .any(|slot| !seen.insert(slot))
        {
            return None;
        }
        let in_ours = matched(&base, &ours)?;
        let in_theirs = matched(&base, &theirs)?;
        Some(Sides {
            base,
            theirs,
            ours,
            in_ours,
            in_theirs,
        })
    }

    /// The merged text. None if a line or a gap was changed by both sides in a way that cannot be combined, or if the
    /// order of the headings and keys differs.
    pub(super) fn replay(&self) -> Option<String> {
        let cuts: Vec<(usize, usize, usize)> = self
            .in_ours
            .iter()
            .filter_map(|(base, ours)| self.in_theirs.get(base).map(|theirs| (*base, *ours, *theirs)))
            .collect();
        if !cuts.is_sorted_by(|a, b| a.1 < b.1 && a.2 < b.2) {
            return None;
        }
        let known: BTreeSet<&Slot> = self.base.iter().filter_map(|item| item.slot.as_ref()).collect();
        let mut out: Vec<&str> = Vec::new();
        let mut from = (0, 0, 0);
        for (base, ours, theirs) in cuts {
            let (mine, new) = (&self.ours[from.1..ours], &self.theirs[from.2..theirs]);
            let first = if written_settings(mine, &known) && new.iter().all(|item| item.slot.is_none()) {
                First::Repository
            } else {
                First::Unknown
            };
            out.extend(gap(&texts(&self.base[from.0..base]), &texts(mine), &texts(new), first)?);
            out.push(line(
                self.base[base].text,
                self.ours[ours].text,
                self.theirs[theirs].text,
            )?);
            from = (base + 1, ours + 1, theirs + 1);
        }
        out.extend(gap(
            &texts(&self.base[from.0..]),
            &texts(&self.ours[from.1..]),
            &texts(&self.theirs[from.2..]),
            First::Template,
        )?);
        // A line without a newline is the last line of its file, and may not end up before another line.
        let joined = out.iter().rev().skip(1).any(|text| !text.ends_with('\n'));
        let merged = (!joined).then(|| out.concat())?;
        self.places_slots(&merged).then_some(merged)
    }

    /// Whether every heading and key of `merged` stands where one of the sides has it. It may not stand more often than
    /// in the side that has it most often: it is then doubled, or it stands under another table than it did. A side that
    /// added it has it in `merged` as often as before, so a new key of the template under a heading of the repository
    /// stops too. A new key is a comment line, so the values do not show this.
    fn places_slots(&self, merged: &str) -> bool {
        fn counts<'a>(items: &'a [Item]) -> BTreeMap<&'a Slot, usize> {
            let mut out = BTreeMap::new();
            for slot in items.iter().filter_map(|item| item.slot.as_ref()) {
                *out.entry(slot).or_default() += 1;
            }
            out
        }
        let Some(found) = items(merged) else {
            return false;
        };
        let found = counts(&found);
        let base = counts(&self.base);
        let sides = [counts(&self.ours), counts(&self.theirs)];
        let count = |map: &BTreeMap<&Slot, usize>, slot: &Slot| map.get(slot).copied().unwrap_or(0);
        let placed = found
            .iter()
            .all(|(slot, times)| sides.iter().any(|side| *times <= count(side, slot)));
        placed
            && sides.iter().all(|side| {
                side.iter()
                    .all(|(slot, times)| *times <= count(&base, slot) || *times <= count(&found, slot))
            })
    }
}

/// Index in `base` → index in `side` of the same heading or key. Where `side` has it more than once, the one line that
/// is the same as in the base is taken (a commented default kept above the written line).
fn matched(base: &[Item], side: &[Item]) -> Option<BTreeMap<usize, usize>> {
    let mut by_slot: BTreeMap<&Slot, Vec<usize>> = BTreeMap::new();
    for (index, item) in side.iter().enumerate() {
        if let Some(slot) = &item.slot {
            by_slot.entry(slot).or_default().push(index);
        }
    }
    let mut out = BTreeMap::new();
    for (index, item) in base.iter().enumerate() {
        let Some(found) = item.slot.as_ref().and_then(|slot| by_slot.get(slot)) else {
            continue;
        };
        let same: Vec<usize> = found.iter().copied().filter(|at| side[*at].text == item.text).collect();
        match (same.as_slice(), found.as_slice()) {
            ([only], _) | (_, [only]) => out.insert(index, *only),
            _ => return None,
        };
    }
    Some(out)
}

fn texts<'a>(items: &[Item<'a>]) -> Vec<&'a str> {
    items.iter().map(|item| item.text).collect()
}

/// A heading or key line: the side that changed it wins.
fn line<'a>(base: &str, ours: &'a str, theirs: &'a str) -> Option<&'a str> {
    if ours == base {
        Some(theirs)
    } else if theirs == base || ours == theirs {
        Some(ours)
    } else {
        None
    }
}

/// Which lines come first where the base has none and both added lines.
#[derive(Clone, Copy)]
enum First {
    /// The place is the end of the file: the lines of the template belong to the table above, which the lines of the
    /// repository may leave.
    Template,
    /// The repository added only written settings of the template, and the template only comment lines: a setting is
    /// written below the lines above it, and a comment of the template belongs to the line below it.
    Repository,
    /// Their order is not known.
    Unknown,
}

/// Whether every line of `lines` is a written (not commented) heading or key that the base has, commented or not; a key
/// is compared with its table. `harness config set` writes such lines: below the commented line of the key with the
/// heading of its table, or below the last key written in that table.
fn written_settings(lines: &[Item], known: &BTreeSet<&Slot>) -> bool {
    lines
        .iter()
        .all(|item| !item.commented() && item.slot.as_ref().is_some_and(|slot| known.contains(slot)))
}

/// A gap.
fn gap<'a>(base: &[&str], ours: &[&'a str], theirs: &[&'a str], first: First) -> Option<Vec<&'a str>> {
    if ours == base {
        return Some(theirs.to_vec());
    }
    if theirs == base || ours == theirs || has_theirs_and_own_lines(base, ours, theirs) {
        return Some(ours.to_vec());
    }
    if base.is_empty() {
        let joined = match first {
            First::Template => [theirs, ours].concat(),
            First::Repository => [ours, theirs].concat(),
            First::Unknown => return None,
        };
        return apart(ours, theirs).then_some(joined);
    }
    let (before, after) = around(base, ours)?;
    (apart(before, theirs) && apart(after, theirs)).then(|| [before, theirs, after].concat())
}

/// Whether no line of `own`, lines that only ours has, is also a line of the new text. With an older base, the lines
/// that the template added since look like lines of the repository, and would stand twice.
fn apart(own: &[&str], theirs: &[&str]) -> bool {
    !own.iter().any(|line| !line.trim().is_empty() && theirs.contains(line))
}

/// Whether `ours` is the new text of the template with lines added before or after it. This is what a repository has
/// that merged once and whose base is found again as an older version. A line of the base outside the new text is one
/// that the template removed, not a line of the repository.
fn has_theirs_and_own_lines(base: &[&str], ours: &[&str], theirs: &[&str]) -> bool {
    let written = |line: &&str| !line.trim().is_empty();
    theirs.iter().any(written)
        && occurrences(theirs, ours).any(|at| {
            let mut own = ours[..at].iter().chain(&ours[at + theirs.len()..]);
            !own.any(|line| written(line) && base.contains(line))
        })
}

/// The lines of `ours` before and after `base`, when the repository only added lines before and after it. With several
/// places, the one at the end of `ours` is taken, then the one at its start.
fn around<'a, 'b>(base: &[&str], ours: &'b [&'a str]) -> Option<(&'b [&'a str], &'b [&'a str])> {
    let found: Vec<usize> = occurrences(base, ours).collect();
    let at = match found.as_slice() {
        [only] => *only,
        [.., end] if end + base.len() == ours.len() => *end,
        [0, ..] => 0,
        _ => return None,
    };
    Some((&ours[..at], &ours[at + base.len()..]))
}

/// Where `part` (not empty) stands in `whole`.
fn occurrences<'a>(part: &'a [&str], whole: &'a [&str]) -> impl Iterator<Item = usize> + 'a {
    whole
        .windows(part.len().max(1))
        .enumerate()
        .filter(move |(_, window)| *window == part)
        .map(|(at, _)| at)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn merged(base: &str, ours: &str, theirs: &str, first: First) -> Option<String> {
        let split = |text: &'static str| text.split_inclusive('\n').collect::<Vec<_>>();
        let leak = |text: &str| -> &'static str { Box::leak(text.to_string().into_boxed_str()) };
        gap(&split(leak(base)), &split(leak(ours)), &split(leak(theirs)), first).map(|lines| lines.concat())
    }

    #[test]
    fn a_gap_takes_the_side_that_changed_it() {
        // Passing examples.
        assert_eq!(merged("a\n", "a\n", "b\n", First::Unknown).as_deref(), Some("b\n"));
        assert_eq!(
            merged("a\n", "mine\n", "a\n", First::Unknown).as_deref(),
            Some("mine\n")
        );
        assert_eq!(merged("a\n", "b\n", "b\n", First::Unknown).as_deref(), Some("b\n"));
        // Failing example: both changed it to different text.
        assert_eq!(merged("a\n", "mine\n", "b\n", First::Unknown), None);
    }

    #[test]
    fn own_lines_before_and_after_a_changed_gap_stay_there() {
        assert_eq!(
            merged("a\nb\n", "p\na\nb\ns\n", "c\n", First::Unknown).as_deref(),
            Some("p\nc\ns\n")
        );
        // A line the template removed is not kept, although the new text stands in ours.
        assert_eq!(
            merged("a\nb\n", "a\nb\ns\n", "a\n", First::Unknown).as_deref(),
            Some("a\ns\n")
        );
        // Failing examples: a line inside the gap, and an edited line of it.
        assert_eq!(merged("a\nb\n", "a\ns\nb\n", "c\n", First::Unknown), None);
        assert_eq!(merged("a\nb\n", "a\nb2\n", "c\n", First::Unknown), None);
    }

    #[test]
    fn the_new_text_with_own_lines_at_the_edge_is_kept() {
        // Passing examples: an older base, and ours holds the new text already.
        assert_eq!(
            merged("v1\n", "s\nv2\n", "v2\n", First::Unknown).as_deref(),
            Some("s\nv2\n")
        );
        assert_eq!(
            merged("", "new\ns\n", "new\n", First::Unknown).as_deref(),
            Some("new\ns\n")
        );
        // Failing examples: the own line stands inside the new text, or a line of the older base is left.
        assert_eq!(merged("v1\n", "v2\ns\nv3\n", "v2\nv3\n", First::Unknown), None);
        assert_eq!(merged("v1\nv0\n", "v0\nv2\n", "v2\n", First::Unknown), None);
    }

    #[test]
    fn a_line_of_the_new_text_is_not_added_a_second_time() {
        // Passing example: the blank lines of both stay.
        assert_eq!(
            merged("a\n", "new\n\na\n", "\nb\n", First::Unknown).as_deref(),
            Some("new\n\n\nb\n")
        );
        // Failing examples: before the base, after it, and at the end of the file.
        assert_eq!(merged("a\n", "new\na\n", "new\nb\n", First::Unknown), None);
        assert_eq!(merged("a\n", "a\nnew\n", "b\nnew\n", First::Unknown), None);
        assert_eq!(merged("", "new\nmine\n", "new\n# more\n", First::Template), None);
    }

    #[test]
    fn additions_of_both_in_one_place_need_a_known_order() {
        // Passing examples.
        assert_eq!(
            merged("", "mine\n", "new\n", First::Template).as_deref(),
            Some("new\nmine\n")
        );
        assert_eq!(
            merged("", "mine\n", "new\n", First::Repository).as_deref(),
            Some("mine\nnew\n")
        );
        // Failing examples: the order is not known, and a line that would come twice.
        assert_eq!(merged("", "mine\n", "new\n", First::Unknown), None);
        assert_eq!(merged("", "new\n", "new\n# more\n", First::Repository), None);
    }

    #[test]
    fn only_written_settings_of_the_base_are_known_to_come_first() {
        let base = items("# [a]\n# k = 1\n# j = 1\n# [b]\n# m = 1\n").unwrap();
        let known: BTreeSet<&Slot> = base.iter().filter_map(|item| item.slot.as_ref()).collect();
        // The lines below the heading of [a], which gives the keys their table.
        let written = |text: &str| {
            let text = format!("[a]\n{text}");
            written_settings(&items(&text).unwrap()[1..], &known)
        };
        // Passing examples: one key, two keys, a key over several lines, and a heading with its key.
        assert!(written("k = 2\n"));
        assert!(written("k = 2\nj = [\n  1,\n]\n"));
        assert!(written("[b]\nm = 2\n"));
        // Failing examples: a comment, a blank line, a commented key, an own key, an own table, and a key of another
        // table.
        for text in [
            "# mine\nk = 2\n",
            "k = 2\n\n",
            "# k = 2\n",
            "mine = 1\n",
            "[own]\n",
            "m = 2\n",
        ] {
            assert!(!written(text), "{text:?}");
        }
    }
}
