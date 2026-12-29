//! The decision table of the dialogue: what it asks, what an answer does to the file, and the cases where it writes nothing. The
//! dialogue is driven through a reader and a writer, so no terminal is needed here (the real terminal is checked by running the command
//! under `script`).

use super::*;
use crate::i18n::Lang;

fn scaffold() -> String {
    crate::config::template::scaffold_in(Lang::Ja)
}

struct Scratch {
    dir: crate::tempdir::TempDir,
}

impl Scratch {
    fn new(text: Option<&str>) -> Scratch {
        let dir = crate::tempdir::TempDir::new("configure-ask-").unwrap();
        if let Some(text) = text {
            std::fs::write(dir.path.join("agent-harness.toml"), text).unwrap();
        }
        Scratch { dir }
    }

    fn path(&self) -> std::path::PathBuf {
        self.dir.path.join("agent-harness.toml")
    }

    fn text(&self) -> String {
        std::fs::read_to_string(self.path()).unwrap()
    }
}

fn dialogue(scratch: &Scratch, terminal: bool, check: bool, answers: &str) -> (i32, String) {
    let mut out = Vec::new();
    let code = run(
        scratch.path().as_path(),
        terminal,
        check,
        false,
        &mut answers.as_bytes(),
        &mut out,
    );
    (code, String::from_utf8(out).unwrap())
}

/// One empty answer for each asked key, then the confirmation.
fn empty_answers() -> String {
    "\n".repeat(ASKED.len())
}

#[test]
fn every_asked_key_is_shown_with_its_value_default_and_meaning() {
    let scratch = Scratch::new(Some(&scaffold()));
    let (code, shown) = dialogue(&scratch, true, false, &empty_answers());
    assert_eq!(code, 0);
    for spec in ASKED {
        assert!(shown.contains(spec), "did not ask {spec}\n{shown}");
        assert!(
            shown.contains(&keys::meaning(spec)),
            "the meaning of {spec} is not shown"
        );
    }
    assert!(shown.contains("[3/11] launch.max_workers"), "{shown}");
    assert!(shown.contains("現在の値: 4（既定値）"), "{shown}");
    assert!(shown.contains("既定値: 4"), "{shown}");
    assert!(shown.contains("現在の値: \"ja\"（設定に書かれた値）"), "{shown}");
}

#[test]
fn empty_answers_leave_the_file_as_it_is() {
    let old = scaffold();
    let scratch = Scratch::new(Some(&old));
    let (code, shown) = dialogue(&scratch, true, false, &empty_answers());
    assert_eq!(code, 0);
    assert!(shown.contains("変更なし。ファイルは書かない"), "{shown}");
    assert_eq!(scratch.text(), old);
}

#[test]
fn an_answer_changes_only_the_line_of_its_key() {
    let old = scaffold();
    let scratch = Scratch::new(Some(&old));
    // launch.min_workers = 3, launch.max_workers = 6, then empty answers, and the confirmation.
    let answers = format!("\n3\n6\n{}\ny\n", "\n".repeat(ASKED.len() - 3));
    let (code, shown) = dialogue(&scratch, true, false, &answers);
    assert_eq!(code, 0, "{shown}");
    assert!(shown.contains("書いた"), "{shown}");
    let new = scratch.text();
    let table: toml::Table = new.parse().unwrap();
    assert_eq!(table["launch"]["min_workers"].as_integer(), Some(3));
    assert_eq!(table["launch"]["max_workers"].as_integer(), Some(6));
    let added: Vec<&str> = new.lines().filter(|line| !old.lines().any(|o| o == *line)).collect();
    assert_eq!(added, ["[launch]", "min_workers = 3", "max_workers = 6"]);
    assert!(old.lines().all(|line| new.lines().any(|n| n == line)));
}

#[test]
fn an_answer_is_asked_again_until_it_is_understood() {
    let scratch = Scratch::new(Some(&scaffold()));
    // For launch.max_workers (the third key), `abc` is not a number and is asked again; `5` is read.
    let answers = format!("\n\nabc\n5\n{}y\n", "\n".repeat(ASKED.len() - 3));
    let (code, shown) = dialogue(&scratch, true, false, &answers);
    assert_eq!(code, 0);
    assert_eq!(shown.matches("launch.max_workers の値 abc を").count(), 1, "{shown}");
    assert_eq!(
        shown.matches("新しい値（空なら現在の値のまま）: ").count(),
        ASKED.len() + 1,
        "{shown}"
    );
    assert_eq!(scratch.text().matches("max_workers = 5").count(), 1);
    // The passing example: `en` fits the first key (the language) and is read at once, with no second question.
    let other = Scratch::new(Some(&scaffold()));
    let answers = format!("en\n{}y\n", "\n".repeat(ASKED.len() - 1));
    let (code, shown) = dialogue(&other, true, false, &answers);
    assert_eq!(code, 0);
    assert_eq!(
        shown.matches("新しい値（空なら現在の値のまま）: ").count(),
        ASKED.len(),
        "{shown}"
    );
    assert!(other.text().contains("repository = \"en\""), "{}", other.text());
}

#[test]
fn bool_keys_take_yes_and_no() {
    let scratch = Scratch::new(Some(&scaffold()));
    let before = ASKED.iter().position(|spec| *spec == "harness.auto_update").unwrap();
    let answers = format!("{}n\n{}y\n", "\n".repeat(before), "\n".repeat(ASKED.len() - before - 1));
    let (code, shown) = dialogue(&scratch, true, false, &answers);
    assert_eq!(code, 0, "{shown}");
    assert!(scratch.text().contains("auto_update = false"), "{}", scratch.text());
}

#[test]
fn check_shows_the_difference_and_writes_nothing() {
    let old = scaffold();
    let scratch = Scratch::new(Some(&old));
    let answers = format!("\n3\n{}", "\n".repeat(ASKED.len() - 2));
    let (code, shown) = dialogue(&scratch, true, true, &answers);
    assert_eq!(code, 0);
    assert!(
        shown.contains("min_workers = 3") && shown.contains("--check のため、書かない"),
        "{shown}"
    );
    assert_eq!(scratch.text(), old);
}

#[test]
fn declining_the_confirmation_or_ending_the_input_writes_nothing() {
    let old = scaffold();
    let answers = format!("\n3\n{}", "\n".repeat(ASKED.len() - 2));
    let scratch = Scratch::new(Some(&old));
    let (code, shown) = dialogue(&scratch, true, false, &format!("{answers}n\n"));
    assert_eq!(code, 0);
    assert!(shown.contains("書かない"), "{shown}");
    assert_eq!(scratch.text(), old);
    // The input ends before the confirmation: the answers are not written without it.
    let (code, shown) = dialogue(&scratch, true, false, &answers);
    assert_eq!(code, 0);
    assert!(shown.contains("確認できないので"), "{shown}");
    assert_eq!(scratch.text(), old);
    // The passing example: with `y` the same answers are written.
    let (code, _) = dialogue(&scratch, true, false, &format!("{answers}y\n"));
    assert_eq!(code, 0);
    assert!(scratch.text().contains("min_workers = 3"));
}

#[test]
fn the_input_ending_early_keeps_the_answers_so_far() {
    let scratch = Scratch::new(Some(&scaffold()));
    let (code, shown) = dialogue(&scratch, true, true, "\n3\n");
    assert_eq!(code, 0, "{shown}");
    assert!(shown.contains("入力が終わったので、ここまでの答えで進める"), "{shown}");
    assert!(shown.contains("min_workers = 3"), "{shown}");
}

#[test]
fn nothing_is_asked_without_a_terminal_and_the_file_stays() {
    let old = scaffold();
    let scratch = Scratch::new(Some(&old));
    let (code, shown) = dialogue(&scratch, false, false, "3\n");
    assert_eq!((code, shown.as_str()), (1, ""));
    assert_eq!(scratch.text(), old);
    let (code, _) = dialogue(&scratch, true, true, &empty_answers());
    assert_eq!(code, 0);
}

#[test]
fn a_missing_or_broken_file_stops_the_dialogue() {
    let none = Scratch::new(None);
    assert_eq!(dialogue(&none, true, false, "").0, 1);
    let broken = Scratch::new(Some("[launch\n"));
    assert_eq!(dialogue(&broken, true, false, "").0, 1);
    assert_eq!(broken.text(), "[launch\n");
}
