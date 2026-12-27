//! Decision table for the reasons a file cannot be read (`sync`): they follow the display language and do not carry the text of
//! Python's exceptions.

use crate::common::*;
use crate::{both, json_rows, run_lang, tree};
use std::fs;

const SETTINGS: &str = ".claude/settings.json";

/// The words of Python's exceptions that must not reach the output in either language.
const PYTHON_WORDS: [&str; 8] = [
    "Errno",
    "No such file",
    "codec can't decode",
    "Expecting",
    "Extra data",
    "Unterminated string",
    "(char ",
    "invalid literal",
];

fn assert_no_python(label: &str, said: &str) {
    for word in PYTHON_WORDS {
        assert!(!said.contains(word), "{label}: {word}\n{said}");
    }
}

// A settings.json that is not JSON stops `sync` with the reason in the display language: English in an English environment
// (passing example), Japanese in a Japanese environment, and the position is the line and column in both.
#[test]
fn a_json_that_cannot_be_read_is_told_in_the_display_language() {
    let scratch = Scratch::new("i18n-reason-json");
    let root = tree(&scratch, None);
    write(&root, SETTINGS, "{ broken");
    let [en, ja] = both(&root, &["sync", "--check"]);
    assert_eq!((en.0, ja.0), (Some(1), Some(1)));
    assert_eq!(
        en.2,
        "cannot read .claude/settings.json as JSON: a property name must be enclosed in double quotes (line 1, column 3)\n"
    );
    assert_eq!(
        ja.2,
        ".claude/settings.json が JSON として読めない: プロパティ名は二重引用符で囲む必要がある（1 行 3 列）\n"
    );
    assert_no_python("en", &en.2);
    assert_no_python("ja", &ja.2);
}

// A settings.json that is not UTF-8 says where, in the display language.
#[test]
fn bytes_that_are_not_utf8_are_told_in_the_display_language() {
    let scratch = Scratch::new("i18n-reason-utf8");
    let root = tree(&scratch, None);
    let path = root.join(SETTINGS);
    fs::create_dir_all(path.parent().expect("parent")).expect("parent directory");
    fs::write(&path, b"{\"a\": \"\xff\"}").expect("cannot write");
    let [en, ja] = both(&root, &["sync", "--check"]);
    assert_eq!((en.0, ja.0), (Some(1), Some(1)));
    assert!(
        en.2.contains("not valid UTF-8 (byte 0xff is invalid at 7 bytes from the start)"),
        "{}",
        en.2
    );
    assert!(
        ja.2.contains("UTF-8 として読めない（先頭から 7 バイトの位置の 0xff が不正）"),
        "{}",
        ja.2
    );
    assert_no_python("en", &en.2);
    assert_no_python("ja", &ja.2);
}

// A settings.json that is a directory is told by the kind of the failure, in the display language.
#[test]
fn a_path_that_is_a_directory_is_told_in_the_display_language() {
    let scratch = Scratch::new("i18n-reason-dir");
    let root = tree(&scratch, None);
    fs::create_dir_all(root.join(SETTINGS)).expect("directory");
    let [en, ja] = both(&root, &["sync", "--check"]);
    assert_eq!((en.0, ja.0), (Some(1), Some(1)));
    assert!(en.2.contains("is a directory"), "{}", en.2);
    assert!(ja.2.contains("はディレクトリ"), "{}", ja.2);
    assert_no_python("en", &en.2);
    assert_no_python("ja", &ja.2);
}

/// The words of the `toml` and `serde_json` crates' sentences that must not reach the output in either language.
const CRATE_WORDS: [&str; 9] = [
    "expected",
    "unclosed",
    "invalid",
    "at line",
    "key must be",
    "trailing characters",
    "EOF while",
    "control character",
    "duplicate key",
];

fn assert_no_crate(label: &str, said: &str) {
    for word in CRATE_WORDS {
        assert!(!said.contains(word), "{label}: {word}\n{said}");
    }
}

// A `.config/agent-harness.toml` that is not TOML: the reason that `doctor` shows (T02 and the warning of the settings) follows
// the display language and is the position only (the line itself, which can hold a token, and the sentence of the `toml` crate are not shown).
#[test]
fn a_toml_that_cannot_be_read_is_told_by_position_in_the_display_language() {
    let scratch = Scratch::new("i18n-reason-toml");
    let root = tree(&scratch, Some("token = \"s3cr3t\"\n[guard\nx = 1\n"));
    let t02 = |env: (&str, &str)| {
        let done = run_lang(&root, &["doctor", "--json"], &[env]);
        let rows = json_rows(&done);
        let row = rows.iter().find(|row| row["id"] == "T02").expect("T02 row");
        row.to_string()
    };
    let (en, ja) = (t02(("LC_ALL", "en_US.UTF-8")), t02(("LANG", "ja_JP.UTF-8")));
    assert!(
        en.contains("the TOML is not written correctly (line 2, column 7)"),
        "{en}"
    );
    assert!(ja.contains("TOML の書き方が合わない（2 行 7 列）"), "{ja}");
    for (label, said) in [("en", &en), ("ja", &ja)] {
        assert_no_crate(label, said);
        assert!(
            !said.contains("s3cr3t") && !said.contains("x = 1"),
            "{label}: the content of the line was printed\n{said}"
        );
    }
}

// A decision table of guard-cases that is not TOML is told by position in the display language.
#[test]
fn a_decision_table_that_is_not_toml_is_told_in_the_display_language() {
    let scratch = Scratch::new("i18n-reason-cases");
    let root = tree(&scratch, None);
    write(&root, ".config/agent-harness-cases.toml", "[[config]\n");
    let [en, ja] = both(&root, &["guard-cases"]);
    assert_eq!((en.0, ja.0), (Some(1), Some(1)), "{en:?} {ja:?}");
    assert!(
        en.1.contains("the TOML is not written correctly (line 1, column"),
        "{}{}",
        en.1,
        en.2
    );
    assert!(ja.1.contains("TOML の書き方が合わない（1 行 "), "{}{}", ja.1, ja.2);
    assert_no_crate("en", &format!("{}{}", en.1, en.2));
    assert_no_crate("ja", &format!("{}{}", ja.1, ja.2));
}
