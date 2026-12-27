use super::*;

fn read(text: &str) -> Settings {
    let table: toml::Table = text.parse().expect("TOML");
    parse(table.get("phase").and_then(|value| value.as_table()).expect("[phase]"))
}

#[test]
fn a_row_has_the_defaults_and_a_full_row_is_read_as_written() {
    let settings = read(
        "[[phase.worker_add]]\ncommand = \"make\"\n\n\
         [[phase.task_accept]]\nlabel = \"clean\"\ncommand = \"cargo\"\nargs = [\"clean\", \"-p\", \"x\"]\ntimeout_seconds = 30\nrequired = true\n",
    );
    assert!(settings.problems.is_empty(), "{:?}", settings.problems);
    // Passing example: only `command`, so the label is the command and the other keys are the defaults.
    assert_eq!(
        settings.of(Phase::WorkerAdd),
        [Row {
            label: "make".into(),
            command: "make".into(),
            args: vec![],
            timeout_seconds: 600,
            required: false,
        }]
    );
    assert_eq!(
        settings.of(Phase::TaskAccept),
        [Row {
            label: "clean".into(),
            command: "cargo".into(),
            args: vec!["clean".into(), "-p".into(), "x".into()],
            timeout_seconds: 30,
            required: true,
        }]
    );
    assert!(settings.of(Phase::WorkerRemove).is_empty() && settings.of(Phase::SessionStart).is_empty());
}

#[test]
fn a_row_that_is_not_valid_is_reported_by_its_place_and_the_rows_around_it_stay() {
    // (the row, what the report says)
    let cases: &[(&str, &str)] = &[
        ("label = \"x\"", "command が無い"),
        ("command = \"\"", "command が空"),
        ("command = 3", "command は文字列"),
        ("command = \"a\"\nargs = \"b\"", "args は文字列の並び"),
        ("command = \"a\"\nargs = [1]", "args は文字列の並び"),
        ("command = \"a\"\ntimeout_seconds = 0", "1 から 3600"),
        ("command = \"a\"\ntimeout_seconds = 3601", "1 から 3600"),
        ("command = \"a\"\ntimeout_seconds = \"9\"", "1 から 3600"),
        ("command = \"a\"\nrequired = \"yes\"", "required は true か false"),
        ("command = \"a\"\nrun_on = [\"x\"]", "知らないキー run_on"),
    ];
    for (row, said) in cases {
        let settings = read(&format!(
            "[[phase.worker_add]]\ncommand = \"before\"\n\n[[phase.worker_add]]\n{row}\n\n[[phase.worker_add]]\ncommand = \"after\"\n"
        ));
        assert_eq!(settings.problems.len(), 1, "{row}: {:?}", settings.problems);
        assert!(
            settings.problems[0].starts_with("worker_add の 2 番目を除いた"),
            "{row}"
        );
        assert!(settings.problems[0].contains(said), "{row}: {:?}", settings.problems);
        let labels: Vec<&str> = settings.of(Phase::WorkerAdd).iter().map(|r| r.label.as_str()).collect();
        assert_eq!(labels, ["before", "after"], "{row}");
    }
}

#[test]
fn the_start_of_a_session_cannot_stop_anything_and_waits_for_a_shorter_time() {
    // Passing examples: the longest wait that fits, and `required = false` written out.
    let settings = read("[[phase.session_start]]\ncommand = \"a\"\ntimeout_seconds = 300\nrequired = false\n");
    assert!(settings.problems.is_empty(), "{:?}", settings.problems);
    assert_eq!(settings.of(Phase::SessionStart)[0].timeout_seconds, 300);
    assert_eq!(
        read("[[phase.session_start]]\ncommand = \"a\"\n").of(Phase::SessionStart)[0].timeout_seconds,
        60
    );
    // Failing examples: `required = true`, and 301 seconds (the other phases allow both).
    for row in ["required = true", "timeout_seconds = 301"] {
        let settings = read(&format!("[[phase.session_start]]\ncommand = \"a\"\n{row}\n"));
        assert_eq!(settings.problems.len(), 1, "{row}");
        assert!(settings.of(Phase::SessionStart).is_empty(), "{row}");
        let other = read(&format!("[[phase.task_accept]]\ncommand = \"a\"\n{row}\n"));
        assert!(other.problems.is_empty(), "{row}: {:?}", other.problems);
    }
}

#[test]
fn a_name_that_is_not_a_phase_and_a_phase_that_is_not_rows_are_problems() {
    // `task_assign` is the phase the harness does not have: a command written under it would never run.
    let settings = read("[[phase.task_assign]]\ncommand = \"a\"\n");
    assert_eq!(settings.problems.len(), 1);
    assert!(settings.problems[0].contains("知らないフェーズ task_assign"));
    assert!(settings.problems[0].contains("worker_add・worker_remove・task_accept・session_start"));
    assert!(settings.is_empty());
    let settings = read("[phase]\nworker_add = \"make\"\n");
    assert_eq!(settings.problems.len(), 1);
    assert!(settings.problems[0].contains("worker_add: 表の配列"));
    // A phase with no row is no problem.
    assert!(read("[phase]\nworker_add = []\n").problems.is_empty());
}
