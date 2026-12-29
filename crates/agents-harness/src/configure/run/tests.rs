//! The decision table of `get` and `set` on a temporary settings file: what is printed, what is written, and the exit code. A failing
//! example is paired with a passing one of the same command.

use super::*;
use crate::i18n::Lang;

struct Scratch {
    dir: crate::tempdir::TempDir,
}

impl Scratch {
    fn new(_name: &str, text: Option<&str>) -> Scratch {
        let dir = crate::tempdir::TempDir::new("configure-").unwrap();
        if let Some(text) = text {
            fs::write(dir.path.join("agent-harness.toml"), text).unwrap();
        }
        Scratch { dir }
    }

    fn path(&self) -> std::path::PathBuf {
        self.dir.path.join("agent-harness.toml")
    }

    fn text(&self) -> String {
        fs::read_to_string(self.path()).unwrap()
    }
}

fn scaffold() -> String {
    crate::config::template::scaffold_in(Lang::Ja)
}

fn run_set(scratch: &Scratch, spec: &str, text: &str, check: bool) -> (i32, String) {
    let mut out = Vec::new();
    let code = set(&scratch.path(), spec, text, check, false, &mut out);
    (code, String::from_utf8(out).unwrap())
}

fn run_get(scratch: &Scratch, spec: &str) -> (i32, String) {
    let mut out = Vec::new();
    let code = get(&scratch.path(), spec, &mut out);
    (code, String::from_utf8(out).unwrap())
}

#[test]
fn get_tells_a_written_value_from_the_default() {
    let scratch = Scratch::new("get", Some("[launch]\nmax_workers = 6\n"));
    assert_eq!(
        run_get(&scratch, "launch.max_workers"),
        (0, "launch.max_workers = 6（設定に書かれた値）\n".to_string())
    );
    assert_eq!(
        run_get(&scratch, "launch.min_workers"),
        (0, "launch.min_workers = 2（既定値）\n".to_string())
    );
    // A written value the settings do not read is named, with the default that is in effect.
    fs::write(scratch.path(), "[launch]\nmax_workers = \"many\"\n").unwrap();
    let (code, shown) = run_get(&scratch, "launch.max_workers");
    assert_eq!(code, 0);
    assert!(
        shown.starts_with("launch.max_workers = 4（既定値。設定に書かれた値 \"many\" は読まれない"),
        "{shown}"
    );
    // No file: the defaults answer.
    let none = Scratch::new("get-none", None);
    assert_eq!(
        run_get(&none, "launch.max_workers"),
        (0, "launch.max_workers = 4（既定値）\n".to_string())
    );
}

#[test]
fn get_refuses_an_unknown_key() {
    let scratch = Scratch::new("get-unknown", Some(&scaffold()));
    assert_eq!(run_get(&scratch, "launch.max_worker"), (1, String::new()));
    assert_eq!(run_get(&scratch, "launch.max_workers").0, 0);
}

#[test]
fn set_check_prints_the_difference_and_writes_nothing_and_without_check_writes_that_line_only() {
    let old = scaffold();
    let scratch = Scratch::new("set", Some(&old));
    let (code, shown) = run_set(&scratch, "launch.max_workers", "6", true);
    assert_eq!(code, 0);
    assert!(
        shown.contains("+ ") && shown.contains("max_workers = 6") && shown.contains("--check のため、書かない"),
        "{shown}"
    );
    assert_eq!(scratch.text(), old);
    let (code, shown) = run_set(&scratch, "launch.max_workers", "6", false);
    assert_eq!(code, 0);
    assert!(shown.contains("書いた"), "{shown}");
    let new = scratch.text();
    let added: Vec<&str> = new.lines().filter(|line| !old.lines().any(|o| o == *line)).collect();
    assert_eq!(added, ["[launch]", "max_workers = 6"]);
    assert_eq!(
        new.lines().filter(|line| old.lines().any(|o| o == *line)).count(),
        old.lines().count()
    );
    // The same value again needs no write.
    let (code, shown) = run_set(&scratch, "launch.max_workers", "6", false);
    assert_eq!((code, shown.starts_with("変更なし")), (0, true), "{shown}");
    assert_eq!(scratch.text(), new);
}

#[test]
fn set_refuses_what_it_cannot_write_and_leaves_the_file() {
    let old = scaffold();
    let scratch = Scratch::new("set-refuse", Some(&old));
    for (spec, text) in [
        ("launch.max_worker", "6"),
        ("launch.max_workers", "abc"),
        ("launch.max_workers", "0"),
        ("launch.worker_copy_files", "\".env\""),
        ("guard.docs", "{ a = 1 }"),
    ] {
        let (code, shown) = run_set(&scratch, spec, text, false);
        assert_eq!((code, shown.as_str()), (1, ""), "{spec} {text}");
        assert_eq!(scratch.text(), old, "{spec} {text}");
    }
    let (code, _) = run_set(&scratch, "launch.max_workers", "6", false);
    assert_eq!(code, 0);
}

#[test]
fn set_stops_when_the_file_is_missing() {
    let none = Scratch::new("set-none", None);
    assert_eq!(run_set(&none, "launch.max_workers", "6", false).0, 1);
    assert!(!none.path().exists());
}

#[test]
fn set_to_the_default_of_a_written_key_writes_it_and_a_declined_clone_removes_the_line() {
    let scratch = Scratch::new("set-default", Some("[launch]\nmax_workers = 6\n"));
    let (code, shown) = run_set(&scratch, "launch.max_workers", "4", false);
    assert_eq!(code, 0);
    assert!(shown.contains("値を置き換える"), "{shown}");
    assert_eq!(scratch.text(), "[launch]\nmax_workers = 4\n");
    let declined = Scratch::new("set-default-declined", Some("[launch]\nmax_workers = 6\n"));
    let mut out = Vec::new();
    assert_eq!(
        set(&declined.path(), "launch.max_workers", "4", false, true, &mut out),
        0
    );
    assert!(String::from_utf8(out).unwrap().contains("行を削除する"));
    assert_eq!(declined.text(), "[launch]\n");
}
