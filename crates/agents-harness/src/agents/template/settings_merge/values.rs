//! The check of the values of a merged text, by the TOML reader and not by the lines: what the harness reads from the
//! file.

use std::collections::{BTreeMap, BTreeSet};

use super::lines::{Item, Slot};
use super::replay::Sides;

/// The path of a value → the value.
type Leaves = BTreeMap<Vec<String>, toml::Value>;

/// Whether the merged text holds. `texts` are ours, the base, theirs and the merged text.
///
/// The values of the result have to be those of the repository, with the changes the template made to values the
/// repository left as they were (an active line of the template). For each value the repository wrote, the line of the
/// template for that key has to be the same in the base and in the new template, so that a changed default or name is
/// not passed over, wherever the repository wrote the value.
pub(super) fn hold(sides: &Sides, texts: [&str; 4]) -> bool {
    if renamed_since(sides) {
        return false;
    }
    let [ours, base, theirs, merged] = texts.map(leaves);
    let (Some(ours), Some(base), Some(theirs), Some(merged)) = (ours, base, theirs, merged) else {
        return false;
    };
    let paths: BTreeSet<&Vec<String>> = ours.keys().chain(base.keys()).chain(theirs.keys()).collect();
    let mut wanted = Leaves::new();
    for path in paths {
        let (mine, old, new) = (ours.get(path), base.get(path), theirs.get(path));
        let value = if mine == old {
            new
        } else if new == old || mine == new {
            mine
        } else {
            return false;
        };
        if mine != old && mine != new && !same_line(sides, path) {
            return false;
        }
        if let Some(value) = value {
            wanted.insert(path.clone(), value.clone());
        }
    }
    merged == wanted
}

/// Whether the new template has the line of the base for every key of the base that `path` is, or is inside of, and
/// still has every table of the base that `path` is inside of (a table whose keys the repository names has no key lines).
fn same_line(sides: &Sides, path: &[String]) -> bool {
    sides.base.iter().enumerate().all(|(index, item)| match &item.slot {
        Some(Slot::Key(key)) if path.starts_with(key) => sides
            .in_theirs
            .get(&index)
            .is_some_and(|at| sides.theirs[*at].text == item.text),
        Some(Slot::Head(head)) if path.starts_with(head) => sides.in_theirs.contains_key(&index),
        _ => true,
    })
}

/// Whether the repository wrote a key that neither the base nor the new template has, in a table of the base to which
/// the new template added a key with a default. With an older base, it can be a key that the template added since and
/// has now renamed. The settings seeds show a default as a comment line; a row they add as a written line is one of a
/// table where the repository chooses the keys, and a key of its own is usual there.
fn renamed_since(sides: &Sides) -> bool {
    fn slots<'a>(items: &'a [Item]) -> BTreeSet<&'a Slot> {
        items.iter().filter_map(|item| item.slot.as_ref()).collect()
    }
    let (base, theirs) = (slots(&sides.base), slots(&sides.theirs));
    let commented = |item: &&Item| item.text.trim_start().starts_with('#');
    let defaults = sides
        .theirs
        .iter()
        .filter(commented)
        .filter_map(|item| item.slot.as_ref());
    let added: Vec<&Slot> = defaults.filter(|slot| !base.contains(*slot)).collect();
    let written = sides.ours.iter().filter(|item| !commented(item));
    written.filter_map(|item| item.slot.as_ref()).any(|slot| {
        let Slot::Key(path) = slot else {
            return false;
        };
        let Some((_, table)) = path.split_last() else {
            return false;
        };
        let beside = |other: &&Slot| matches!(other, Slot::Key(key) if key.split_last().is_some_and(|k| k.1 == table));
        !base.contains(slot)
            && !theirs.contains(slot)
            && base.contains(&Slot::Head(table.to_vec()))
            && added.iter().any(beside)
    })
}

/// The values of a TOML text by their paths. A table is walked into; an empty one is a value of its own.
fn leaves(text: &str) -> Option<Leaves> {
    fn walk(table: toml::Table, path: &mut Vec<String>, out: &mut Leaves) {
        for (name, value) in table {
            path.push(name);
            match value {
                toml::Value::Table(inner) if !inner.is_empty() => walk(inner, path, out),
                value => {
                    out.insert(path.clone(), value);
                }
            }
            path.pop();
        }
    }
    let mut out = Leaves::new();
    walk(text.parse().ok()?, &mut Vec::new(), &mut out);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::super::lines::items;
    use super::*;

    const BASE: &str = "# [a]\n# k = 1\nfixed = \"v1\"\n";

    fn holds(ours: &str, theirs: &str, merged: &str) -> bool {
        let sides = Sides::new(items(BASE).unwrap(), items(ours).unwrap(), items(theirs).unwrap()).unwrap();
        hold(&sides, [ours, BASE, theirs, merged])
    }

    #[test]
    fn the_values_are_those_of_the_repository_and_the_changes_of_the_template() {
        let ours = "# [a]\nk = 2\nfixed = \"v1\"\n";
        let theirs = "# [a]\n# k = 1\nfixed = \"v2\"\n";
        // Passing example: the written value stays, and the active line the template changed follows the template.
        assert!(holds(ours, theirs, "# [a]\nk = 2\nfixed = \"v2\"\n"));
        // Failing examples: a result that lost the written value, one that keeps the old active line, one that is not
        // TOML, and two different changes of one value.
        assert!(!holds(ours, theirs, "# [a]\n# k = 1\nfixed = \"v2\"\n"));
        assert!(!holds(ours, theirs, "# [a]\nk = 2\nfixed = \"v1\"\n"));
        assert!(!holds(ours, theirs, "# [a]\nk = \n"));
        assert!(!holds("# [a]\n# k = 1\nfixed = \"mine\"\n", theirs, theirs));
    }

    #[test]
    fn a_written_value_stops_at_a_changed_line_of_its_key() {
        let ours = "[a]\n# k = 1\nfixed = \"v1\"\nk = 2\n";
        // Passing example: the line of the key is the same.
        assert!(holds(ours, BASE, ours));
        // Failing examples: the default changed, and the key is gone.
        for theirs in ["# [a]\n# k = 3\nfixed = \"v1\"\n", "# [a]\n# j = 1\nfixed = \"v1\"\n"] {
            assert!(!holds(ours, theirs, ours));
        }
    }
}
