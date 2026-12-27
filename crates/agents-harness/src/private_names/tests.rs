use std::ffi::OsString;

use super::*;

fn found(entry: &str, text: &str) -> bool {
    names(entry).unwrap()[0].pattern.is_match(text)
}

/// The forms of a name: separators and letter case, and the neighbours. The names are made up.
#[test]
fn a_name_is_found_in_its_forms_only() {
    for text in [
        "moss-lantern",
        "moss lantern",
        "Moss_Lantern",
        "MOSSLANTERN",
        "owner/moss-lantern.git",
        "moss-lantern3 の clone",
        "x_moss-lantern_y",
        "これはmoss-lanternの話",
    ] {
        assert!(found("moss-lantern", text), "{text}");
        assert!(found("Moss Lantern", text), "{text}");
    }
    for text in [
        "moss",
        "lantern moss",
        "moss--lantern",
        "mosslanterns",
        "amoss-lantern",
        "moss.lantern",
    ] {
        assert!(!found("moss-lantern", text), "{text}");
    }
    // A character that has a meaning in a pattern is taken as itself.
    assert!(found("q.zz", "a q.zz b"));
    assert!(!found("q.zz", "a qxzz b"));
}

/// The lines of the list that are read, and the line that cannot be compared.
#[test]
fn comments_and_blanks_are_skipped_and_a_line_without_a_word_is_not() {
    let read = names("# note\n\n  moss \nlantern\n").unwrap();
    assert_eq!(read.iter().map(|name| name.line).collect::<Vec<_>>(), [3, 4]);
    assert!(names("# only a note\n\n").unwrap().is_empty());
    assert_eq!(names("moss\n-_-\n").err(), Some(2));
}

#[test]
fn every_name_is_masked() {
    let list = names("moss\n").unwrap();
    assert_eq!(masked("a/moss/Moss moss.rs", &list), "a/***/*** ***.rs");
    assert_eq!(masked("a/mossy.rs", &list), "a/mossy.rs");
}

/// Where the list is read from.
#[test]
fn the_variable_comes_first_and_then_the_configuration_directory() {
    let env = |pairs: &'static [(&str, &str)]| {
        move |name: &str| {
            pairs
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| OsString::from(value))
        }
    };
    assert_eq!(
        list_path(env(&[(LIST_ENV, "/x/list"), ("HOME", "/h")])),
        Some((PathBuf::from("/x/list"), true))
    );
    assert_eq!(
        list_path(env(&[("XDG_CONFIG_HOME", "/c"), ("HOME", "/h")])),
        Some((PathBuf::from("/c/agents-harness/private-names"), false))
    );
    // An empty variable and a relative XDG_CONFIG_HOME are not taken.
    assert_eq!(
        list_path(env(&[(LIST_ENV, ""), ("XDG_CONFIG_HOME", "c"), ("HOME", "/h")])),
        Some((PathBuf::from("/h/.config/agents-harness/private-names"), false))
    );
    assert_eq!(list_path(env(&[])), None);
}

/// A list that is not there is nothing to compare, unless the variable named it; an empty one too.
#[test]
fn a_missing_or_empty_list_compares_nothing() {
    let dir = crate::tempdir::TempDir::new("agents-harness-names-").unwrap();
    let path = dir.path.join("list");
    assert!(matches!(read(Some((path.clone(), false))), Ok(List::Nothing(_))));
    assert!(read(Some((path.clone(), true))).is_err());
    std::fs::write(&path, "# only a note\n").unwrap();
    assert!(matches!(read(Some((path.clone(), true))), Ok(List::Nothing(_))));
    std::fs::write(&path, "moss\n").unwrap();
    assert!(matches!(read(Some((path.clone(), true))), Ok(List::Names(names)) if names.len() == 1));
    std::fs::write(&path, "-_-\n").unwrap();
    assert!(read(Some((path, false))).is_err());
}

/// An entry may be an e-mail address: it is found in a sentence, in a trailer and in a line of a diff.
#[test]
fn an_address_is_found_in_text_and_in_a_diff() {
    let list = names("someone@moss-lantern.example\n").unwrap();
    for text in [
        "write to someone@moss-lantern.example today",
        "Co-Authored-By: S <Someone@Moss-Lantern.example>",
        "+contact = \"someone@moss-lantern.example\"",
    ] {
        assert_eq!(hits(text, &list), [(1, 1)], "{text}");
    }
    assert!(hits("someone@moss.example", &list).is_empty());
}
