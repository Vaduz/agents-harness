use super::*;
use crate::phases::core::spec::Phase;
use crate::process::test_exec::scratch_with_sleeper;
use crate::test_support::gone;
use std::path::PathBuf;

fn context(clone: &Path) -> Context {
    Context {
        phase: Phase::TaskAccept,
        clone: clone.to_path_buf(),
        settings_root: PathBuf::from("/w/repo"),
        worker: Some(2),
        issue: Some("678".to_string()),
        budget_seconds: None,
    }
}

fn row(command: &str, args: &[&str], timeout_seconds: u64) -> Row {
    Row {
        label: "step".to_string(),
        command: command.to_string(),
        args: args.iter().map(|arg| (*arg).to_string()).collect(),
        timeout_seconds,
        required: false,
    }
}

#[test]
fn a_command_runs_in_the_clone_with_the_variables_and_without_standard_input() {
    let (base, _sleeper) = scratch_with_sleeper("phases-run-env");
    let clone = base.join("clone2");
    std::fs::create_dir_all(&clone).unwrap();
    let script = "pwd; echo \"$HARNESS_PHASE $HARNESS_PHASE_LABEL $HARNESS_PHASE_WORKER $HARNESS_PHASE_ISSUE\"; cat; echo done >&2";
    let ran = run_row(&context(&clone), &row("sh", &["-c", script], 30));
    assert_eq!(ran.ended, Ended::Exit(0));
    let real = std::fs::canonicalize(&clone).unwrap();
    // The directory is the clone, the variables are the phase's, and `cat` ends at once because standard input is closed.
    assert_eq!(
        ran.output,
        format!("{}\ntask_accept step 2 678\ndone\n", real.display())
    );
}

#[test]
fn how_a_command_ended_is_told_apart() {
    let (base, _sleeper) = scratch_with_sleeper("phases-run-ended");
    let clone = base.join("clone2");
    std::fs::create_dir_all(&clone).unwrap();
    let ctx = context(&clone);
    // Passing example: 0. Failing examples: another code, a signal, and a program that does not exist.
    assert_eq!(run_row(&ctx, &row("sh", &["-c", "exit 0"], 30)).ended, Ended::Exit(0));
    assert_eq!(run_row(&ctx, &row("sh", &["-c", "exit 3"], 30)).ended, Ended::Exit(3));
    assert_eq!(
        run_row(&ctx, &row("sh", &["-c", "kill -KILL $$"], 30)).ended,
        Ended::Signal(9)
    );
    assert!(matches!(
        run_row(&ctx, &row("no-such-program-678", &[], 30)).ended,
        Ended::NotStarted(_)
    ));
}

#[test]
fn a_command_past_its_limit_is_stopped_with_what_it_started() {
    let (base, sleeper) = scratch_with_sleeper("phases-run-timeout");
    let clone = base.join("clone2");
    std::fs::create_dir_all(&clone).unwrap();
    let script = format!("\"{}\" 600; echo unreachable", sleeper.display());
    let ran = run_row(&context(&clone), &row("sh", &["-c", &script], 1));
    assert_eq!(ran.ended, Ended::TimedOut(1));
    assert!(ran.elapsed < crate::test_support::EVENT_LIMIT);
    // The grandchild must not stay without a parent.
    assert!(gone(&sleeper), "the process the command started stayed");
}
