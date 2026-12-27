//! `git status --porcelain`: the one place that knows the form of its lines, and the arguments that keep the settings of the
//! user from hiding what it lists. Pure; starting git belongs to `process::git`.
//!
//! A line is `XY path`: two status columns (`X` the index, `Y` the working tree), one space, and the path from the fourth character on. A rename or a copy (`R` or `C` in either column)
//! also has the path it came from. The two forms differ in where that path goes and how names are written:
//!
//! - the newline form (no `-z`): `XY old -> new`, one line per entry. A name with a space, a quote or a byte outside ASCII is C-quoted (`"a b"`), and **this module does not unquote it**: it
//!   returns the path as git printed it.
//! - the `-z` form: records end with NUL, names are never quoted, and a rename is `XY new` followed by a record of the old path alone (`R  new\0old\0`; the old path has no status columns).
//!
//! Both read the columns the same way (three characters are skipped; a shorter record has no path and is dropped), so a caller that needs the paths of renames too asks `Entry::paths()`.

/// The `git status` that says whether a clone holds anything that is not committed, whatever the settings of the user hide:
/// `status.showUntrackedFiles=no` hides untracked files, and `diff.ignoreSubmodules` hides the changes inside a submodule.
/// Both are given as configuration, not as `--untracked-files` or `--ignore-submodules`. The first flag does not reach the
/// git that reads a submodule, so an untracked file inside one would stay hidden. The second would also override `ignore=`
/// in `.gitmodules`, which the repository says on purpose. `normal` and `none` are git's defaults. A caller adds `-z` and
/// the paths after these.
pub const STATUS: [&str; 6] = [
    "-c",
    "status.showUntrackedFiles=normal",
    "-c",
    "diff.ignoreSubmodules=none",
    "status",
    "--porcelain",
];

/// [`STATUS`] that lists every untracked file rather than the directory that holds it, for a caller that compares paths.
pub const STATUS_ALL: [&str; 6] = [
    "-c",
    "status.showUntrackedFiles=all",
    "-c",
    "diff.ignoreSubmodules=none",
    "status",
    "--porcelain",
];

/// One entry of `git status --porcelain`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The status of the index (`X`).
    pub index: char,
    /// The status of the working tree (`Y`).
    pub worktree: char,
    /// The path (for a rename or a copy, the new one).
    pub path: String,
    /// The path a rename or a copy came from.
    pub from: Option<String>,
}

impl Entry {
    /// Not tracked (`??`).
    pub fn is_untracked(&self) -> bool {
        self.index == '?' && self.worktree == '?'
    }

    /// Added to the index (`A` in the first column).
    pub fn is_added(&self) -> bool {
        self.index == 'A'
    }

    /// In conflict (`DD`, `AU`, `UD`, `UA`, `DU`, `AA`, `UU`).
    pub fn is_unmerged(&self) -> bool {
        matches!(
            (self.index, self.worktree),
            ('D' | 'U', 'D') | ('A' | 'D' | 'U', 'U') | ('U' | 'A', 'A')
        )
    }

    /// Every path the entry touches: the path, then the one a rename or a copy came from.
    pub fn paths(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.path.as_str()).chain(self.from.as_deref())
    }

    /// A rename or a copy in either column, which has a path it came from.
    fn has_source(&self) -> bool {
        matches!(self.index, 'R' | 'C') || matches!(self.worktree, 'R' | 'C')
    }
}

/// The entry in a record's leading columns and path (`XY path`), or None for a record too short to have a path.
fn entry_of(record: &str) -> Option<Entry> {
    let mut chars = record.chars();
    let (index, worktree) = (chars.next()?, chars.next()?);
    chars.next()?;
    let path: String = chars.collect();
    (!path.is_empty()).then_some(Entry {
        index,
        worktree,
        path,
        from: None,
    })
}

/// The entries of `git status --porcelain -z`. The record after a rename or a copy is the path it came from.
pub fn parse_nul(out: &str) -> Vec<Entry> {
    let mut records = out.split('\0');
    let mut entries = Vec::new();
    while let Some(record) = records.next() {
        let Some(mut entry) = entry_of(record) else { continue };
        if entry.has_source() {
            entry.from = records.next().filter(|from| !from.is_empty()).map(str::to_string);
        }
        entries.push(entry);
    }
    entries
}

/// The entries of `git status --porcelain` without `-z` (one per line). A rename or a copy is `old -> new`.
pub fn parse_lines(out: &str) -> Vec<Entry> {
    out.split('\n')
        .filter_map(entry_of)
        .map(|mut entry| {
            if entry.has_source()
                && let Some((from, to)) = entry.path.split_once(" -> ")
            {
                (entry.from, entry.path) = (Some(from.to_string()), to.to_string());
            }
            entry
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(code: &str, path: &str, from: Option<&str>) -> Entry {
        let mut chars = code.chars();
        Entry {
            index: chars.next().unwrap(),
            worktree: chars.next().unwrap(),
            path: path.to_string(),
            from: from.map(str::to_string),
        }
    }

    // The newline form: the paths with their columns; a rename gives the new side as the path and the old side as `from`.
    #[test]
    fn lines_give_the_columns_the_path_and_the_two_sides_of_a_rename() {
        for (out, want) in [
            (" M data/db.sqlite3\n", vec![entry(" M", "data/db.sqlite3", None)]),
            (
                "?? data/images/801.jpg\n",
                vec![entry("??", "data/images/801.jpg", None)],
            ),
            ("A  src/new.rs", vec![entry("A ", "src/new.rs", None)]),
            (
                "R  lib/old.ts -> lib/new.ts",
                vec![entry("R ", "lib/new.ts", Some("lib/old.ts"))],
            ),
            (
                " R lib/old.ts -> lib/new.ts",
                vec![entry(" R", "lib/new.ts", Some("lib/old.ts"))],
            ),
            (
                "C  lib/a.ts -> lib/b.ts",
                vec![entry("C ", "lib/b.ts", Some("lib/a.ts"))],
            ),
            // A path with a space is quoted by git and stays as printed.
            ("?? \"a b.txt\"", vec![entry("??", "\"a b.txt\"", None)]),
            // The arrow of a path that is not a rename is part of the (quoted) path.
            ("?? \"q -> r\"", vec![entry("??", "\"q -> r\"", None)]),
            (
                " M a.txt\nR  x -> y\n",
                vec![entry(" M", "a.txt", None), entry("R ", "y", Some("x"))],
            ),
        ] {
            assert_eq!(parse_lines(out), want, "{out:?}");
        }
    }

    // A record that is too short to have a path is dropped, in both forms.
    #[test]
    fn a_record_without_a_path_is_dropped() {
        for out in ["", "\n", "\n M\n", " M ", "??", "?? \n"] {
            assert!(parse_lines(out).is_empty(), "{out:?}");
        }
        for out in ["", "\0", " M\0", " M \0", "??\0\0"] {
            assert!(parse_nul(out).is_empty(), "{out:?}");
        }
    }

    // The `-z` form: names are not quoted, and the record after a rename is the path it came from (it has no columns, so it is not an entry of its own).
    #[test]
    fn nul_records_give_the_path_and_the_source_of_a_rename() {
        for (out, want) in [
            (" M a.txt\0", vec![entry(" M", "a.txt", None)]),
            (
                "?? a b.txt\0?? é.txt\0",
                vec![entry("??", "a b.txt", None), entry("??", "é.txt", None)],
            ),
            ("R  new.txt\0old.txt\0", vec![entry("R ", "new.txt", Some("old.txt"))]),
            (
                "R  new.txt\0old.txt\0?? q -> r\0",
                vec![entry("R ", "new.txt", Some("old.txt")), entry("??", "q -> r", None)],
            ),
            // A source with fewer than four characters is still the source, not an entry.
            (
                "R  new\0old\0 M a\0",
                vec![entry("R ", "new", Some("old")), entry(" M", "a", None)],
            ),
            ("RM new.txt\0old.txt\0", vec![entry("RM", "new.txt", Some("old.txt"))]),
            // A rename without its source (cut short) has no `from`.
            ("R  new.txt\0", vec![entry("R ", "new.txt", None)]),
        ] {
            assert_eq!(parse_nul(out), want, "{out:?}");
        }
    }

    // The same change reads the same in both forms.
    #[test]
    fn both_forms_read_the_same_rename_the_same() {
        assert_eq!(
            parse_lines("R  old.txt -> new.txt\n"),
            parse_nul("R  new.txt\0old.txt\0")
        );
    }

    #[test]
    fn the_kind_of_an_entry_is_read_from_its_columns() {
        for code in ["DD", "AU", "UD", "UA", "DU", "AA", "UU"] {
            assert!(entry(code, "x", None).is_unmerged(), "{code}");
        }
        for code in [" M", "M ", "A ", "AM", "D ", "R ", "??", "!!", "UM"] {
            assert!(!entry(code, "x", None).is_unmerged(), "{code}");
        }
        assert!(entry("??", "x", None).is_untracked());
        assert!(!entry("A ", "x", None).is_untracked());
        assert!(!entry(" ?", "x", None).is_untracked());
        assert!(entry("A ", "x", None).is_added());
        assert!(entry("AM", "x", None).is_added());
        assert!(!entry(" A", "x", None).is_added());
        assert!(!entry("??", "x", None).is_added());
    }

    #[test]
    fn paths_lists_the_path_then_the_source() {
        assert_eq!(
            entry("R ", "new", Some("old")).paths().collect::<Vec<_>>(),
            ["new", "old"]
        );
        assert_eq!(entry(" M", "a", None).paths().collect::<Vec<_>>(), ["a"]);
    }
}
