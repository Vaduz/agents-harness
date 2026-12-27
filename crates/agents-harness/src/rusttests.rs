//! Which Rust files hold only test code, read from how the files are declared (the one place that the size, coverage and
//! document-reference checks ask).
//!
//! A file holds only tests in two cases, and the name of a file decides neither:
//!
//! - The parent declares it with `#[cfg(test)]` on the line before `mod name;` (the `.rs` file of that name or the files
//!   under the directory of that name). A file called `testing` that a plain `mod testing;` declares is code.
//! - It is under the `tests/` directory of a package (the directory beside a `Cargo.toml`), where Cargo reads integration
//!   tests.
//!
//! The name of a file that is not Rust (`test_*.py`, `*.test.ts`) is left to each check, since the file has no parent
//! that declares it.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The name of a module that a line declares (`mod name`, with `pub` or `pub(...)` in front), and whether the declaration
/// ends the line (`mod name;`, whose body is in another file).
fn declared_mod(line: &str) -> Option<(&str, bool)> {
    let mut rest = line.trim();
    if let Some(after) = rest.strip_prefix("pub") {
        rest = match after.strip_prefix('(') {
            Some(inside) => inside.split_once(')')?.1,
            None => after,
        };
    }
    let rest = rest.trim_start().strip_prefix("mod ")?.trim_start();
    let end = rest.find(|c: char| !(c.is_alphanumeric() || c == '_'))?;
    let (name, tail) = rest.split_at(end);
    (!name.is_empty()).then_some((name, tail.trim_start().starts_with(';')))
}

/// The `mod` that the line after a `#[cfg(test)]` declares, for each such pair in the text (the index of the attribute's
/// line, the name, and whether the body is in another file).
pub fn test_mods(text: &str) -> Vec<(usize, &str, bool)> {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut found = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        if line.trim() != "#[cfg(test)]" {
            continue;
        }
        if let Some((name, out_of_line)) = lines.get(index + 1).and_then(|next| declared_mod(next)) {
            found.push((index, name, out_of_line));
        }
    }
    found
}

/// The places of the files that `text` (the file `rel`) declares as test-only: `<base>/<name>.rs` as it is, and
/// `<base>/<name>/` as a prefix (the file may be the root of the module `<name>` and have children). `<base>` is the
/// directory that holds `rel`'s children: the same directory for a root file of a module (the one named `mod`, `main` or
/// `lib`), and the directory named by the file's stem for the others.
fn test_only_places(rel: &str, text: &str) -> Vec<String> {
    let (dir, file) = rel.rsplit_once('/').unwrap_or(("", rel));
    let base = match file.strip_suffix(".rs") {
        Some("mod" | "main" | "lib") | None => dir.to_string(),
        Some(stem) if dir.is_empty() => stem.to_string(),
        Some(stem) => format!("{dir}/{stem}"),
    };
    let join = |tail: String| {
        if base.is_empty() {
            tail
        } else {
            format!("{base}/{tail}")
        }
    };
    test_mods(text)
        .into_iter()
        .filter(|(_, _, out_of_line)| *out_of_line)
        .flat_map(|(_, name, _)| [join(format!("{name}.rs")), join(format!("{name}/"))])
        .collect()
}

/// Whether `rel` is one of the places (an entry that ends with `/` is a prefix, any other is the whole path).
fn in_places(rel: &str, places: &[String]) -> bool {
    places
        .iter()
        .any(|place| rel == place || (place.ends_with('/') && rel.starts_with(place.as_str())))
}

/// The files that could declare the file or directory `name` held in `base`: the root files of the module `base`
/// (the ones named `mod`, `main` and `lib` in it), and the `.rs` file named for it beside it. It is what
/// `test_only_places` reads the other way round.
fn possible_parents(base: &str) -> Vec<String> {
    let join = |tail: &str| {
        if base.is_empty() {
            tail.to_string()
        } else {
            format!("{base}/{tail}")
        }
    };
    let mut parents: Vec<String> = ["mod.rs", "main.rs", "lib.rs"].iter().map(|file| join(file)).collect();
    if !base.is_empty() {
        parents.push(format!("{base}.rs"));
    }
    parents
}

/// Decides whether a Rust file holds only test code, reading the files that could declare it from the repository at
/// `root`. A parent is read once, however many files it is asked about.
pub struct TestFiles {
    root: PathBuf,
    places: RefCell<BTreeMap<String, Vec<String>>>,
}

impl TestFiles {
    pub fn new(root: &Path) -> TestFiles {
        TestFiles {
            root: root.to_path_buf(),
            places: RefCell::new(BTreeMap::new()),
        }
    }

    /// Whether `rel` (relative to the root, with `/`) is a Rust file that holds only tests. A path that does not end
    /// with `.rs` is not.
    pub fn holds_only_tests(&self, rel: &str) -> bool {
        rel.ends_with(".rs") && (self.in_package_tests(rel) || self.declared_by_parent(rel))
    }

    /// Whether a `tests` directory in the path is beside a `Cargo.toml`.
    fn in_package_tests(&self, rel: &str) -> bool {
        let parts: Vec<&str> = rel.split('/').collect();
        (0..parts.len() - 1)
            .filter(|&at| parts[at] == "tests")
            .any(|at| self.root.join(parts[..at].join("/")).join("Cargo.toml").is_file())
    }

    /// Whether the file that could declare `rel`, or a directory above it, declares it with `#[cfg(test)]`.
    fn declared_by_parent(&self, rel: &str) -> bool {
        let parts: Vec<&str> = rel.split('/').collect();
        (0..parts.len()).any(|at| {
            possible_parents(&parts[..at].join("/"))
                .iter()
                .any(|parent| in_places(rel, &self.places_of(parent)))
        })
    }

    /// The places that the file `parent` declares as test-only (none when it cannot be read).
    fn places_of(&self, parent: &str) -> Vec<String> {
        if let Some(known) = self.places.borrow().get(parent) {
            return known.clone();
        }
        let found =
            std::fs::read_to_string(self.root.join(parent)).map_or_default(|text| test_only_places(parent, &text));
        self.places.borrow_mut().insert(parent.to_string(), found.clone());
        found
    }
}

/// The decision table of which Rust files hold only tests.
#[cfg(test)]
mod tests {
    use super::*;

    /// The places that a parent declares as test-only, by where the parent is.
    #[test]
    fn finds_the_test_only_places_by_the_parent() {
        let decl = "#[cfg(test)]\nmod fixtures;\n";
        let cases: &[(&str, &str, &[&str])] = &[
            (
                "mod.rs: the same directory",
                "a/b/mod.rs",
                &["a/b/fixtures.rs", "a/b/fixtures/"],
            ),
            (
                "main.rs: the same directory",
                "a/main.rs",
                &["a/fixtures.rs", "a/fixtures/"],
            ),
            (
                "other files: the directory named after the file stem",
                "a/b/c.rs",
                &["a/b/c/fixtures.rs", "a/b/c/fixtures/"],
            ),
            (
                "a file directly under the root",
                "c.rs",
                &["c/fixtures.rs", "c/fixtures/"],
            ),
        ];
        for (label, rel, want) in cases {
            assert_eq!(test_only_places(rel, decl), *want, "{label}");
        }
        assert!(
            test_only_places("a/mod.rs", "mod fixtures;\n").is_empty(),
            "a declaration without cfg(test) is not included"
        );
        assert!(
            test_only_places("a/mod.rs", "#[cfg(test)]\nmod t {\n}\n").is_empty(),
            "one whose body is in the same file is not included"
        );
    }

    /// A place matches the file exactly and a directory by its prefix, and nothing else.
    #[test]
    fn matches_places_exactly() {
        let places = vec!["a/fixtures.rs".to_string(), "a/fixtures/".to_string()];
        assert!(in_places("a/fixtures.rs", &places));
        assert!(in_places("a/fixtures/deep/x.rs", &places));
        assert!(!in_places("a/fixtures.rs.bak", &places));
        assert!(!in_places("a/fixtures_more.rs", &places));
        assert!(!in_places("b/a/fixtures.rs", &places));
    }

    /// The files that could declare a child are the exact inverse of the places a parent declares: for every parent
    /// shape, the place that `test_only_places` gives is found back from the child.
    #[test]
    fn every_place_is_found_back_from_the_child() {
        for parent in ["a/b/mod.rs", "a/main.rs", "lib.rs", "a/b/c.rs", "c.rs"] {
            for place in test_only_places(parent, "#[cfg(test)]\nmod fixtures;\n") {
                let child = if place.ends_with('/') {
                    format!("{place}deep/x.rs")
                } else {
                    place
                };
                let found = (0..child.split('/').count()).any(|at| {
                    possible_parents(&child.split('/').take(at).collect::<Vec<_>>().join("/"))
                        .contains(&parent.to_string())
                });
                assert!(found, "{parent} → {child}");
            }
        }
    }

    /// Passing example: a file that a parent declares with `#[cfg(test)] mod name;`, whatever its name, and the `tests/`
    /// of a package. Failing example: the same names declared with `mod name;`, a name that looks like a test, and a
    /// `tests/` that is not beside a `Cargo.toml` are code.
    #[test]
    fn a_file_holds_only_tests_by_how_it_is_declared() {
        let dir = crate::tempdir::TempDir::new("agents-harness-rusttests-").expect("temporary directory");
        let (test_only, code) = crate::test_support::write_declared_tests_tree(&dir.path);
        let tests = TestFiles::new(&dir.path);
        for rel in test_only {
            assert!(tests.holds_only_tests(rel), "{rel}");
        }
        for rel in code {
            assert!(!tests.holds_only_tests(rel), "{rel}");
        }
        assert!(
            !tests.holds_only_tests("Cargo.toml"),
            "a file that is not Rust is never decided here"
        );
        assert!(
            !tests.holds_only_tests("src/missing/tests.rs"),
            "a file with no parent is code"
        );
    }
}
