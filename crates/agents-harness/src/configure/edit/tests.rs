//! The decision table of the editor: the text after a change keeps every other line, and a shape it cannot edit is refused. A failing
//! example is paired with a passing one of the same key.

use super::*;
use crate::configure::keys::resolve;
use crate::i18n::Lang;

fn scaffold() -> String {
    crate::config::template::scaffold_in(Lang::Ja)
}

fn set(text: &str, spec: &str, literal: &str) -> Result<String, String> {
    apply(text, &resolve(spec).unwrap(), &Change::Set(literal.to_string()))
}

fn remove(text: &str, spec: &str) -> Result<String, String> {
    apply(text, &resolve(spec).unwrap(), &Change::Remove)
}

/// The lines of `old` that are not in `new`, and the lines of `new` that are not in `old`, in order (the files differ only by these).
fn difference(old: &str, new: &str) -> (Vec<String>, Vec<String>) {
    let (old_lines, new_lines): (Vec<&str>, Vec<&str>) = (old.split('\n').collect(), new.split('\n').collect());
    let (mut gone, mut added) = (Vec::new(), Vec::new());
    let (mut i, mut j) = (0, 0);
    while i < old_lines.len() || j < new_lines.len() {
        if i < old_lines.len() && j < new_lines.len() && old_lines[i] == new_lines[j] {
            i += 1;
            j += 1;
        } else if j < new_lines.len() && !old_lines[i..].contains(&new_lines[j]) {
            added.push(new_lines[j].to_string());
            j += 1;
        } else {
            gone.push(old_lines[i].to_string());
            i += 1;
        }
    }
    (gone, added)
}

#[test]
fn a_written_key_changes_only_its_own_line() {
    let old = scaffold();
    let new = set(&old, "language.repository", "\"en\"").unwrap();
    let (gone, added) = difference(&old, &new);
    assert_eq!(gone, ["repository = \"ja\""]);
    assert_eq!(added, ["repository = \"en\""]);
}

#[test]
fn a_key_only_in_a_comment_is_added_under_a_heading_and_the_comment_stays() {
    let old = scaffold();
    let new = set(&old, "launch.max_workers", "6").unwrap();
    let (gone, added) = difference(&old, &new);
    assert!(gone.is_empty(), "{gone:?}");
    assert_eq!(added, ["[launch]", "max_workers = 6"]);
    assert!(new.contains("# max_workers = 4\n[launch]\nmax_workers = 6\n"), "{new}");
    // The second key of the same section goes under the heading that is already written, after the last key.
    let again = set(&new, "launch.min_workers", "3").unwrap();
    let (gone, added) = difference(&new, &again);
    assert!(gone.is_empty(), "{gone:?}");
    assert_eq!(added, ["min_workers = 3"]);
    assert!(
        again.contains("[launch]\nmax_workers = 6\nmin_workers = 3\n"),
        "{again}"
    );
    let table: toml::Table = again.parse().unwrap();
    assert_eq!(table["launch"]["max_workers"].as_integer(), Some(6));
    assert_eq!(table["language"]["repository"].as_str(), Some("ja"));
}

#[test]
fn a_key_of_a_nested_table_goes_under_the_nested_heading() {
    let old = scaffold();
    let new = set(&old, "git.pre_commit.enabled", "false").unwrap();
    assert!(
        new.contains("# enabled = true\n[git.pre_commit]\nenabled = false\n"),
        "{new}"
    );
    let table: toml::Table = new.parse().unwrap();
    assert_eq!(table["git"]["pre_commit"]["enabled"].as_bool(), Some(false));
    // The failing example: the same key written as a dotted key under `[git]` is replaced where it stands, not added again.
    let dotted = "[git]\npre_commit.enabled = true\n";
    assert_eq!(
        set(dotted, "git.pre_commit.enabled", "false").unwrap(),
        "[git]\npre_commit.enabled = false\n"
    );
}

#[test]
fn a_key_with_no_comment_and_no_heading_is_appended_after_a_blank_line() {
    let old = "[language]\nrepository = \"ja\"\n";
    assert_eq!(
        set(old, "launch.max_workers", "6").unwrap(),
        "[language]\nrepository = \"ja\"\n\n[launch]\nmax_workers = 6\n"
    );
    assert_eq!(
        set("", "launch.max_workers", "6").unwrap(),
        "[launch]\nmax_workers = 6\n"
    );
    // No final newline: the line gets one so that the new lines start on their own line, and nothing else changes.
    assert_eq!(
        set("[language]\nrepository = \"ja\"", "launch.max_workers", "6").unwrap(),
        "[language]\nrepository = \"ja\"\n\n[launch]\nmax_workers = 6\n"
    );
}

#[test]
fn a_comment_after_the_value_and_the_spacing_are_kept() {
    let old = "[launch]\nmax_workers   =   4   # four, as before\nmin_workers = 2\n";
    assert_eq!(
        set(old, "launch.max_workers", "8").unwrap(),
        "[launch]\nmax_workers   =   8   # four, as before\nmin_workers = 2\n"
    );
    // A `#` inside a string is not a comment.
    let old = "[launch]\nworker_flags = \"a # b\" # note\n";
    assert_eq!(
        set(old, "launch.worker_flags", "\"c\"").unwrap(),
        "[launch]\nworker_flags = \"c\" # note\n"
    );
}

#[test]
fn a_multi_line_array_is_replaced_as_one_value() {
    let old = "[launch]\nworker_copy_files = [\n  \".env\", # secrets\n  \".env.local\",\n] # all\nmax_workers = 4\n";
    let new = set(old, "launch.worker_copy_files", "[\".a\"]").unwrap();
    assert_eq!(new, "[launch]\nworker_copy_files = [\".a\"] # all\nmax_workers = 4\n");
    assert_eq!(
        remove(old, "launch.worker_copy_files").unwrap(),
        "[launch]\nmax_workers = 4\n"
    );
}

#[test]
fn removing_deletes_only_the_line_and_a_missing_key_changes_nothing() {
    let old = "[launch]\nmax_workers = 6\nmin_workers = 3\n";
    assert_eq!(
        remove(old, "launch.max_workers").unwrap(),
        "[launch]\nmin_workers = 3\n"
    );
    assert_eq!(remove(old, "launch.worker_flags").unwrap(), old);
}

#[test]
fn line_endings_and_the_missing_final_newline_are_kept() {
    let old = "[launch]\r\nmax_workers = 4\r\n";
    assert_eq!(
        set(old, "launch.min_workers", "1").unwrap(),
        "[launch]\r\nmax_workers = 4\r\nmin_workers = 1\r\n"
    );
    assert_eq!(
        set("[launch]\nmax_workers = 4", "launch.max_workers", "5").unwrap(),
        "[launch]\nmax_workers = 5"
    );
}

#[test]
fn a_shape_the_editor_cannot_edit_is_refused_and_the_same_key_in_a_plain_heading_is_not() {
    // An inline table: adding `[launch]` would define `launch` twice.
    let inline = "launch = { max_workers = 3 }\n";
    let why = set(inline, "launch.max_workers", "6").unwrap_err();
    assert!(why.contains("TOML") || why.contains("launch.max_workers"), "{why}");
    assert!(set("[launch]\nmax_workers = 3\n", "launch.max_workers", "6").is_ok());
    // A dotted key written at the top: the line is not found, and `[launch]` would define the table a second time. The same key under
    // another heading is a different key, so it is added.
    assert!(set("launch.max_workers = 3\n", "launch.max_workers", "6").is_err());
    assert!(set("[x]\nlaunch.max_workers = 3\n", "launch.max_workers", "6").is_ok());
    // A text that is not TOML is refused whatever the key.
    assert!(set("[launch\nmax_workers = 3\n", "launch.max_workers", "6").is_err());
}
