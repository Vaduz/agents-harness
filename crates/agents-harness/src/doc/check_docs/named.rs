//! Whether a Rust source file defines the name that a document or a comment names for it (the form `<file> の
//! `<name>``, or `<name>` in/of `<file>` in English).
//!
//! Only `.rs` files are looked at: the shape of a definition differs per language, and a language that is not in the
//! table is not checked (so the core stays independent of languages). A language is added by a row in `DEFINITION_FORMS`.
//! The existence of the file itself is the business of `paths`, so a file that is not tracked is counted as out of scope
//! here and not reported.

use crate::doc::check_docs::reason;
use std::collections::BTreeSet;
use std::sync::LazyLock;

use regex::Regex;

use super::code::rust::without_unit_tests;
use super::{Problem, problem};
use crate::doc::common;
use crate::doc::slug::fence_step;
use crate::msg;

/// A file path ending in `.rs`, with the boundary that keeps it from being the tail of a longer word.
const PATH: &str = r"[A-Za-z0-9_./-]+\.rs";

/// `<file> の `<name>`` (the file may be in backticks or bare, and the name may be on the next line).
static JAPANESE_FORM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"(?:^|[^A-Za-z0-9_./-])`?({PATH})`?\s*の\s*`([^`\s]+)`")).unwrap());

/// `<name>` in/of `<file>` (the file may be in backticks or bare, and the file may be on the next line).
static ENGLISH_FORM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"`([^`\s]+)`\s+(?:in|of)\s+`?({PATH})(?:[^A-Za-z0-9_/-]|$)")).unwrap());

/// What comes before a line of a comment (`//!`, `///`, `//`, `#`, `*`) and the indent.
static COMMENT_LEAD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*(?://[/!]?|#|\*)?[ \t]?").unwrap());

/// A name made only of identifier characters.
static IDENTIFIER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z_][A-Za-z0-9_]*$").unwrap());

/// Words that Rust reserves. They cannot be a defined name, so naming one (a mention of the item itself, such as the
/// declarations of the modules in the main file) is not a name.
const KEYWORDS: &[&str] = &[
    "mod",
    "fn",
    "impl",
    "use",
    "struct",
    "enum",
    "const",
    "static",
    "type",
    "trait",
    "pub",
    "let",
    "macro_rules",
    "union",
];

/// One naming found in a text.
#[derive(Clone, Debug, PartialEq)]
pub struct Naming {
    pub line: usize,
    pub path: String,
    pub name: String,
    pub raw: String,
}

/// What a name written in a naming comes to.
#[derive(Debug, PartialEq)]
enum Subject {
    /// The name that must be defined in the file (the last segment of a path such as `A::b`, without `()`).
    Defined(String),
    /// The name that must appear in the file (`crate::a::b()`: a path from the root of the crate names something the
    /// file calls, not something it defines).
    Used(String),
    /// Not a name that a definition can be looked for (`[size]`, a keyword, a file name).
    NotAName,
}

fn subject_of(written: &str) -> Subject {
    let bare = written.trim_end_matches("()").trim_end_matches('!');
    let segments: Vec<&str> = bare.split("::").collect();
    let Some(last) = segments.last().copied() else {
        return Subject::NotAName;
    };
    if !IDENTIFIER.is_match(last) || KEYWORDS.contains(&last) {
        return Subject::NotAName;
    }
    if segments.len() > 1 && matches!(segments[0], "crate" | "self" | "super") {
        return Subject::Used(last.to_string());
    }
    Subject::Defined(last.to_string())
}

/// How a definition looks in one language: the extension, the pattern of an item (`{name}` is the escaped name), and the
/// pattern of a field or a binding. The forms are the ones that the survey of the documents used: the items are `fn`,
/// `struct`, `enum`, `const`, `static`, `type`, `trait`, `mod`, `union`, and `macro_rules!`, and the others are `name:` and
/// `name =`. The second pattern is looser (a call with a named argument also fits), so the places shown as where the name
/// is now are looked for with the first pattern only.
const DEFINITION_FORMS: &[(&str, &str, &str)] = &[(
    ".rs",
    r"(?m)\b(?:fn|struct|enum|const|static|type|trait|mod|union)\s+{name}\b|\bmacro_rules!\s*{name}\b",
    r"(?m)\b{name}\s*:(?:[^:]|$)|\b{name}\s*=(?:[^=>]|$)",
)];

/// The patterns of the language of a file: (the pattern of an item, the pattern of a field or a binding).
type Form = (&'static str, &'static str);

fn definition_form(path: &str) -> Option<Form> {
    DEFINITION_FORMS
        .iter()
        .find(|(extension, _, _)| path.ends_with(extension))
        .map(|(_, items, bindings)| (*items, *bindings))
}

fn definition_regex(form: &str, name: &str) -> Regex {
    Regex::new(&form.replace("{name}", &regex::escape(name))).unwrap()
}

/// Whether the body defines the name (`Subject::Defined`), or contains it as a whole word (`Subject::Used`).
fn holds(subject: &Subject, form: Form, body: &str) -> bool {
    match subject {
        Subject::Defined(name) => {
            definition_regex(form.0, name).is_match(body) || definition_regex(form.1, name).is_match(body)
        }
        Subject::Used(name) => Regex::new(&format!(r"\b{}\b", regex::escape(name)))
            .unwrap()
            .is_match(body),
        Subject::NotAName => true,
    }
}

/// The text of a paragraph (consecutive lines without a blank one) with the map from a byte position to the line it
/// came from. A comment's lead is dropped from each line so that a naming broken across two comment lines reads as one.
struct Paragraph {
    text: String,
    starts: Vec<(usize, usize)>,
}

impl Paragraph {
    fn line_at(&self, byte: usize) -> usize {
        self.starts
            .iter()
            .rev()
            .find(|(start, _)| *start <= byte)
            .map_or(1, |(_, line)| *line)
    }
}

fn paragraphs(rel: &str, body: &str) -> Vec<Paragraph> {
    let markdown = rel.ends_with(".md");
    let mut out = Vec::new();
    let mut current = Paragraph {
        text: String::new(),
        starts: Vec::new(),
    };
    let mut fence = None;
    let finish = |current: &mut Paragraph, out: &mut Vec<Paragraph>| {
        if !current.starts.is_empty() {
            out.push(std::mem::replace(
                current,
                Paragraph {
                    text: String::new(),
                    starts: Vec::new(),
                },
            ));
        }
    };
    for (index, raw) in body.split('\n').enumerate() {
        if markdown && (fence_step(raw, &mut fence) || fence.is_some()) {
            finish(&mut current, &mut out);
            continue;
        }
        let text = if markdown {
            raw.trim()
        } else {
            &raw[COMMENT_LEAD.find(raw).map_or(0, |lead| lead.end())..]
        };
        if text.trim().is_empty() {
            finish(&mut current, &mut out);
            continue;
        }
        current.starts.push((current.text.len(), index + 1));
        current.text.push_str(text);
        current.text.push(' ');
    }
    finish(&mut current, &mut out);
    out
}

/// The namings in a text, in order of appearance (a Markdown fence is not looked at). Both forms are taken in either
/// language.
fn namings(rel: &str, body: &str) -> Vec<Naming> {
    let mut out = Vec::new();
    for paragraph in paragraphs(rel, body) {
        let mut found: Vec<(usize, Naming)> = Vec::new();
        for caught in JAPANESE_FORM.captures_iter(&paragraph.text) {
            let (path, name) = (caught.get(1).unwrap(), caught.get(2).unwrap());
            found.push((
                path.start(),
                naming(&paragraph, path.start(), path.as_str(), name.as_str()),
            ));
        }
        for caught in ENGLISH_FORM.captures_iter(&paragraph.text) {
            let (name, path) = (caught.get(1).unwrap(), caught.get(2).unwrap());
            found.push((
                name.start(),
                naming(&paragraph, name.start(), path.as_str(), name.as_str()),
            ));
        }
        found.sort_by_key(|(at, _)| *at);
        out.extend(found.into_iter().map(|(_, one)| one));
    }
    out
}

fn naming(paragraph: &Paragraph, at: usize, path: &str, name: &str) -> Naming {
    Naming {
        line: paragraph.line_at(at),
        path: path.to_string(),
        name: name.to_string(),
        raw: format!("{path} / {name}"),
    }
}

/// What `check_named` came to: the failures, the number of namings checked, and the number out of scope.
#[derive(Default)]
pub struct NamedCheck {
    pub problems: Vec<Problem>,
    pub looked: usize,
    pub skipped: usize,
}

/// The places (up to three) where the other tracked files define the name now. A name that is defined is looked for as an
/// item; a name that is only used is looked for as a word.
fn places_now(
    subject: &Subject,
    form: Form,
    named_path: &str,
    tracked: &BTreeSet<String>,
    read: &dyn Fn(&str) -> Option<String>,
) -> Vec<String> {
    tracked
        .iter()
        .filter(|path| path.as_str() != named_path && definition_form(path) == Some(form) && !path.contains("/tests/"))
        .filter(|path| {
            read(path).is_some_and(|whole| {
                let body = without_unit_tests(path, &whole);
                match subject {
                    Subject::Defined(name) => definition_regex(form.0, name).is_match(&body),
                    _ => holds(subject, form, &body),
                }
            })
        })
        .take(3)
        .cloned()
        .collect()
}

/// Checks the namings: the named file defines the name. A naming whose file is not tracked, whose extension is not in
/// `DEFINITION_FORMS`, or whose name is not one that a definition can be looked for is out of scope.
fn judge_namings(
    found: &[(String, Naming)],
    tracked: &BTreeSet<String>,
    read: &dyn Fn(&str) -> Option<String>,
) -> NamedCheck {
    let mut check = NamedCheck::default();
    for (rel, one) in found {
        let subject = subject_of(&one.name);
        let form = definition_form(&one.path);
        let (Some(form), false) = (form, subject == Subject::NotAName) else {
            check.skipped += 1;
            continue;
        };
        if !tracked.contains(&one.path) {
            check.skipped += 1;
            continue;
        }
        let Some(body) = read(&one.path) else {
            check.skipped += 1;
            continue;
        };
        check.looked += 1;
        if holds(&subject, form, &body) {
            continue;
        }
        let places = places_now(&subject, form, &one.path, tracked, read);
        let detail = if places.is_empty() {
            msg!(
                "docs.name_gone",
                "{path} に {name} の定義が無い。ほかの追跡しているファイルにも無いので、名前の変更か削除に合わせて、この記述を直す",
                path = one.path,
                name = one.name
            )
        } else {
            msg!(
                "docs.name_moved",
                "{path} に {name} の定義が無い。定義があるのは {places}。参照するファイル名を直す",
                path = one.path,
                name = one.name,
                places = places.join(" / ")
            )
        };
        check
            .problems
            .push(problem(rel, one.line, &one.raw, reason::MISSING_NAME, &detail));
    }
    check
}

/// Reads the files, collects the namings in them, and checks them. A Rust source has its unit tests left out (they write
/// fictitious names), and the file that is named is read whole.
pub fn check_named(sources: &[String], tracked: &BTreeSet<String>) -> NamedCheck {
    let mut found = Vec::new();
    for rel in sources {
        let Some(whole) = common::read_text(&common::root().join(rel)) else {
            continue;
        };
        let body = without_unit_tests(rel, &whole);
        for one in namings(rel, &body) {
            found.push((rel.clone(), one));
        }
    }
    let read = |path: &str| common::read_text(&common::root().join(path));
    judge_namings(&found, tracked, &read)
}

/// The decision table (a set of functions).
#[cfg(test)]
mod tests {
    use super::*;

    fn one(path: &str, name: &str) -> Naming {
        Naming {
            line: 1,
            path: path.to_string(),
            name: name.to_string(),
            raw: String::new(),
        }
    }

    fn tracked_of(paths: &[&str]) -> BTreeSet<String> {
        paths.iter().map(ToString::to_string).collect()
    }

    /// Runs the judgment against files held in memory: (path, body).
    fn judged(found: &[(&str, Naming)], files: &[(&str, &str)]) -> NamedCheck {
        let tracked = tracked_of(&files.iter().map(|(path, _)| *path).collect::<Vec<_>>());
        let read = |path: &str| {
            files
                .iter()
                .find(|(own, _)| *own == path)
                .map(|(_, body)| body.to_string())
        };
        let found: Vec<(String, Naming)> = found.iter().map(|(rel, own)| (rel.to_string(), own.clone())).collect();
        judge_namings(&found, &tracked, &read)
    }

    #[test]
    fn a_name_the_file_defines_passes_and_one_it_does_not_define_fails() {
        let files = [("a.rs", "pub fn find_root() {}\n")];
        let passes = judged(&[("d.md", one("a.rs", "find_root"))], &files);
        assert_eq!((passes.problems.len(), passes.looked, passes.skipped), (0, 1, 0));
        let fails = judged(&[("d.md", one("a.rs", "other"))], &files);
        assert_eq!((fails.problems.len(), fails.looked, fails.skipped), (1, 1, 0));
        assert_eq!(fails.problems[0].reason, "missing-name");
    }

    #[test]
    fn a_name_that_moved_to_another_file_fails_and_says_where_it_is_now() {
        let files = [("old.rs", "fn unrelated() {}\n"), ("new.rs", "pub fn find_root() {}\n")];
        let check = judged(&[("d.md", one("old.rs", "find_root"))], &files);
        assert_eq!(check.problems.len(), 1);
        assert!(
            check.problems[0].detail.contains("new.rs"),
            "{}",
            check.problems[0].detail
        );
    }

    #[test]
    fn the_place_now_is_a_file_that_has_the_item_not_one_that_merely_has_a_field_of_the_name() {
        let files = [
            ("old.rs", "fn unrelated() {}\n"),
            ("field.rs", "struct S { find_root: u8 }\n"),
            ("new.rs", "pub fn find_root() {}\n"),
        ];
        let check = judged(&[("d.md", one("old.rs", "find_root"))], &files);
        let detail = &check.problems[0].detail;
        assert!(detail.contains("new.rs") && !detail.contains("field.rs"), "{detail}");
    }

    #[test]
    fn a_name_defined_nowhere_fails_without_a_place() {
        let files = [("old.rs", "fn unrelated() {}\n"), ("new.rs", "fn also() {}\n")];
        let check = judged(&[("d.md", one("old.rs", "find_root"))], &files);
        assert_eq!(check.problems.len(), 1);
        assert!(
            !check.problems[0].detail.contains("new.rs"),
            "{}",
            check.problems[0].detail
        );
    }

    #[test]
    fn every_form_of_definition_in_the_survey_counts() {
        for definition in [
            "fn x() {}",
            "pub(crate) async fn x() {}",
            "struct x;",
            "enum x {}",
            "const x: u8 = 1;",
            "static x: u8 = 1;",
            "type x = u8;",
            "trait x {}",
            "mod x;",
            "macro_rules! x {}",
            "    x: usize,",
            "let x = 1;",
        ] {
            let files = [("a.rs", definition)];
            let check = judged(&[("d.md", one("a.rs", "x"))], &files);
            assert!(check.problems.is_empty(), "{definition}");
        }
    }

    #[test]
    fn a_mere_call_or_a_longer_name_is_not_a_definition() {
        for body in [
            "fn main() { x(); y::x::z(); }",
            "fn xx() {}",
            "fn x_y() {}",
            "let xs = 1;",
            "x == 1",
        ] {
            let files = [("a.rs", body)];
            let check = judged(&[("d.md", one("a.rs", "x"))], &files);
            assert_eq!(check.problems.len(), 1, "{body}");
        }
    }

    #[test]
    fn a_method_is_looked_for_by_its_last_segment_and_parentheses_are_dropped() {
        let files = [("a.rs", "impl G { fn cfg() {} }")];
        assert!(judged(&[("d.md", one("a.rs", "G::cfg"))], &files).problems.is_empty());
        assert!(judged(&[("d.md", one("a.rs", "cfg()"))], &files).problems.is_empty());
        assert_eq!(judged(&[("d.md", one("a.rs", "G::other"))], &files).problems.len(), 1);
    }

    #[test]
    fn a_path_from_the_crate_root_names_a_use_and_is_found_as_a_word() {
        let files = [("a.rs", "let l = crate::m::ledger()?;")];
        assert!(
            judged(&[("d.md", one("a.rs", "crate::m::ledger()"))], &files)
                .problems
                .is_empty()
        );
        assert_eq!(
            judged(&[("d.md", one("a.rs", "crate::m::moved"))], &files)
                .problems
                .len(),
            1
        );
    }

    #[test]
    fn the_declaration_of_modules_in_main_is_not_a_name() {
        let files = [("main.rs", "mod a;\nmod b;\n")];
        let check = judged(&[("d.md", one("main.rs", "mod"))], &files);
        assert_eq!((check.problems.len(), check.looked, check.skipped), (0, 0, 1));
    }

    #[test]
    fn what_cannot_be_looked_for_is_out_of_scope_and_counted() {
        let files = [("a.rs", "fn x() {}"), ("b.py", "def x(): pass")];
        for (path, name) in [
            ("a.rs", "[size]"),
            ("a.rs", "docs.help"),
            ("b.py", "x"),
            ("gone.rs", "x"),
        ] {
            let check = judged(&[("d.md", one(path, name))], &files);
            assert_eq!(
                (check.problems.len(), check.looked, check.skipped),
                (0, 0, 1),
                "{path} {name}"
            );
        }
    }

    #[test]
    fn a_japanese_naming_is_taken_with_or_without_backticks_on_the_file() {
        let text = "`crates/x/a.rs` の `foo` と、crates/x/b.rs の `bar()`。\n";
        let found = namings("d.md", text);
        let pairs: Vec<(&str, &str)> = found.iter().map(|own| (own.path.as_str(), own.name.as_str())).collect();
        assert_eq!(pairs, vec![("crates/x/a.rs", "foo"), ("crates/x/b.rs", "bar()")]);
    }

    #[test]
    fn an_english_naming_is_taken_with_in_and_of() {
        let text = "`foo` in `crates/x/a.rs` and `bar` of crates/x/b.rs.\n";
        let found = namings("d.md", text);
        let pairs: Vec<(&str, &str)> = found.iter().map(|own| (own.path.as_str(), own.name.as_str())).collect();
        assert_eq!(pairs, vec![("crates/x/a.rs", "foo"), ("crates/x/b.rs", "bar")]);
    }

    #[test]
    fn a_naming_broken_across_lines_is_taken_in_both_languages() {
        let japanese = namings("d.md", "- crates/x/a.rs の\n  `foo` を見る\n");
        assert_eq!((japanese[0].line, japanese[0].name.as_str()), (1, "foo"));
        let english = namings("d.md", "see `foo` in\n  crates/x/a.rs here\n");
        assert_eq!((english[0].line, english[0].path.as_str()), (1, "crates/x/a.rs"));
        let comment = namings("a.rs", "//! crates/x/a.rs の\n//! `foo` を見る\nfn x() {}\n");
        assert_eq!((comment[0].line, comment[0].name.as_str()), (1, "foo"));
    }

    #[test]
    fn a_blank_line_ends_the_paragraph_so_two_sentences_are_not_joined() {
        assert!(namings("d.md", "crates/x/a.rs の\n\n`foo`\n").is_empty());
    }

    #[test]
    fn a_fence_in_markdown_is_not_looked_at() {
        assert!(namings("d.md", "```\ncrates/x/a.rs の `foo`\n```\n").is_empty());
        assert_eq!(namings("a.rs", "crates/x/a.rs の `foo`\n").len(), 1);
    }

    #[test]
    fn a_file_that_is_not_rust_is_not_taken_as_the_file_of_a_naming() {
        assert!(namings("d.md", "`a.py` の `foo`、`foo` in `a.py`\n").is_empty());
    }

    #[test]
    fn the_line_of_a_naming_is_the_line_where_it_starts() {
        let found = namings("d.md", "a\n\nb crates/x/a.rs の `foo`\n");
        assert_eq!(found[0].line, 3);
    }
}
