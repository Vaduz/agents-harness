use super::*;

fn context(phase: Phase, worker: Option<u32>, issue: Option<&str>) -> Context {
    Context {
        phase,
        clone: PathBuf::from("/w/repo2"),
        settings_root: PathBuf::from("/w/repo"),
        worker,
        issue: issue.map(str::to_string),
        budget_seconds: None,
    }
}

fn get<'a>(vars: &'a [(String, String)], key: &str) -> Option<&'a str> {
    vars.iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.as_str())
}

#[test]
fn the_variables_carry_the_phase_and_the_clone_and_only_the_numbers_that_are_known() {
    let vars = environment(&context(Phase::TaskAccept, Some(2), Some("678")), "clean");
    assert_eq!(get(&vars, "HARNESS_PHASE"), Some("task_accept"));
    assert_eq!(get(&vars, "HARNESS_PHASE_LABEL"), Some("clean"));
    assert_eq!(get(&vars, "HARNESS_PHASE_CLONE"), Some("/w/repo2"));
    assert_eq!(get(&vars, "HARNESS_PHASE_ORGANIZER_ROOT"), Some("/w/repo"));
    assert_eq!(get(&vars, "HARNESS_PHASE_WORKER"), Some("2"));
    assert_eq!(get(&vars, "HARNESS_PHASE_ISSUE"), Some("678"));
    // A number or an Issue that is not known is not set at all, rather than set to something empty.
    let vars = environment(&context(Phase::SessionStart, None, None), "x");
    assert_eq!(get(&vars, "HARNESS_PHASE_WORKER"), None);
    assert_eq!(get(&vars, "HARNESS_PHASE_ISSUE"), None);
}

#[test]
fn only_a_success_is_ok_and_only_a_failed_required_row_stops() {
    let failures = [
        Ended::Exit(1),
        Ended::Signal(9),
        Ended::TimedOut(5),
        Ended::NotStarted("no such file".into()),
    ];
    assert!(Ended::Exit(0).ok());
    for ended in &failures {
        assert!(!ended.ok(), "{ended:?}");
        // Failing example: a required row that failed. Passing examples: the same failure of a row that is not required, and a success of a required row.
        assert!(stops(true, ended), "{ended:?}");
        assert!(!stops(false, ended), "{ended:?}");
    }
    assert!(!stops(true, &Ended::Exit(0)));
}

#[test]
fn the_tail_is_the_last_lines_without_the_empty_end() {
    let text = (1..=30).map(|n| format!("line {n}")).collect::<Vec<_>>().join("\n");
    let shown = tail(&format!("{text}\n\n\n"), 20);
    assert_eq!(shown.lines().count(), 20);
    assert!(shown.starts_with("line 11") && shown.ends_with("line 30"));
    assert_eq!(tail("a\nb", 20), "a\nb");
    assert_eq!(tail("", 20), "");
}
