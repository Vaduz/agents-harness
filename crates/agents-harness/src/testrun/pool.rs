//! Running the executables, `jobs` at a time, each in a process group of its own. stdout and stderr of one executable go into one file, in the order written,
//! so that the outputs of two are never mixed and a process that a test left behind cannot hold a pipe open.

use std::collections::VecDeque;
use std::fs;
use std::io::{self, Write};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::Instant;

use super::cargo::Test;
use super::child::{self, Stop};
use super::report::{self, Counts};
use crate::not_run;

/// How an executable ended.
#[derive(Debug, PartialEq, Eq)]
pub enum End {
    Code(i32),
    Signal(i32),
    NotStarted(String),
}

pub struct Outcome {
    pub name: String,
    pub end: End,
    pub seconds: f64,
    pub counts: Counts,
    pub failed_names: Vec<String>,
    /// What the tests of the executable said they did not run.
    pub not_run: Vec<not_run::Record>,
}

impl Outcome {
    pub fn passed(&self) -> bool {
        self.end == End::Code(0)
    }
}

pub struct Limits {
    /// How many executables run at the same time.
    pub jobs: usize,
    /// How many tests each runs at the same time.
    pub threads: usize,
    pub deadline: Instant,
}

struct Running {
    name: String,
    child: Child,
    output: PathBuf,
    started: Instant,
}

/// The file of the records of what the executable with the output file `output` did not run.
fn records_of(output: &Path) -> PathBuf {
    output.with_extension("not-run")
}

fn start(test: &Test, output: &Path, threads: usize) -> io::Result<Child> {
    let file = fs::File::create(output)?;
    Command::new(&test.record.executable)
        .args(&test.record.args)
        .arg(format!("--test-threads={threads}"))
        .current_dir(&test.record.cwd)
        .env_clear()
        .envs(test.record.env.iter().map(|(key, value)| (key, value)))
        .env(not_run::RECORD_ENV, records_of(output))
        .stdin(Stdio::null())
        .stdout(file.try_clone()?)
        .stderr(file)
        .process_group(0)
        .spawn()
}

/// Prints the line of an executable and, when it failed, its whole output as it is.
fn print(out: &mut dyn Write, outcome: &Outcome, output: &[u8]) {
    // A write to a closed reader (`| head`) fails; the signal it raised is held (`interrupt`) and ends the run.
    let _ = writeln!(out, "{}", report::line(outcome));
    if !outcome.passed() {
        let _ = out.write_all(output);
        if !output.ends_with(b"\n") {
            let _ = out.write_all(b"\n");
        }
    }
    let _ = out.flush();
}

fn finished(out: &mut dyn Write, running: Running, end: End) -> Outcome {
    let output = fs::read(&running.output).unwrap_or_default();
    let text = String::from_utf8_lossy(&output);
    let records = fs::read_to_string(records_of(&running.output)).unwrap_or_default();
    let outcome = Outcome {
        not_run: records.lines().filter_map(not_run::Record::parse).collect(),
        name: running.name,
        seconds: running.started.elapsed().as_secs_f64(),
        counts: report::counts(&text),
        failed_names: if end == End::Code(0) {
            Vec::new()
        } else {
            report::failed_names(&text)
        },
        end,
    };
    print(out, &outcome, &output);
    outcome
}

/// Runs every one of `tests`, in this order, whether or not an earlier one failed, and writes to `out` as each ends. `work` is a private directory for the
/// outputs. Err when the run has to end first; the running ones are ended then.
pub fn run(tests: Vec<Test>, work: &Path, limits: &Limits, out: &mut dyn Write) -> Result<Vec<Outcome>, Stop> {
    let mut queue: VecDeque<(usize, Test)> = tests.into_iter().enumerate().collect();
    let mut running: Vec<Running> = Vec::new();
    let mut outcomes = Vec::new();
    while !queue.is_empty() || !running.is_empty() {
        if let Some(stop) = child::stop_reason(limits.deadline) {
            child::stop_all(running.iter_mut().map(|running| &mut running.child));
            return Err(stop);
        }
        while running.len() < limits.jobs
            && let Some((index, test)) = queue.pop_front()
        {
            let output = work.join(format!("output-{index}"));
            match start(&test, &output, limits.threads) {
                Ok(child) => running.push(Running {
                    name: test.name,
                    child,
                    output,
                    started: Instant::now(),
                }),
                Err(err) => {
                    let outcome = Outcome {
                        name: test.name,
                        end: End::NotStarted(err.to_string()),
                        seconds: 0.0,
                        counts: Counts::default(),
                        failed_names: Vec::new(),
                        not_run: Vec::new(),
                    };
                    print(out, &outcome, b"");
                    outcomes.push(outcome);
                }
            }
        }
        let mut at = 0;
        while at < running.len() {
            match running[at].child.try_wait() {
                Ok(Some(status)) => {
                    let end = match status.signal() {
                        Some(signal) => End::Signal(signal),
                        None => End::Code(status.code().unwrap_or(1)),
                    };
                    outcomes.push(finished(out, running.swap_remove(at), end));
                }
                _ => at += 1,
            }
        }
        thread::sleep(child::POLL);
    }
    Ok(outcomes)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::process::test_exec;
    use crate::tempdir::TempDir;
    use crate::test_support::{EVENT_LIMIT, gone};
    use crate::testrun::record::Record;

    /// An executable that is a shell script (the `--test-threads` argument becomes the script's `$0`).
    fn script(name: &str, dir: &Path, body: &str) -> Test {
        Test {
            name: name.to_string(),
            record: Record {
                executable: "/bin/sh".into(),
                args: vec!["-c".into(), body.into()],
                cwd: dir.to_path_buf(),
                env: vec![("PATH".into(), "/usr/bin:/bin".into()), ("ONLY".into(), "this".into())],
            },
        }
    }

    fn dir() -> TempDir {
        TempDir::new("agents-harness-pool-").unwrap()
    }

    fn run_all(tests: Vec<Test>, dir: &TempDir, jobs: usize, limit: Duration) -> (Result<Vec<Outcome>, Stop>, String) {
        let limits = Limits {
            jobs,
            threads: 8,
            deadline: Instant::now() + limit,
        };
        let mut out = Vec::new();
        let outcomes = run(tests, &dir.path, &limits, &mut out);
        (outcomes, String::from_utf8(out).unwrap())
    }

    fn end<'a>(outcomes: &'a [Outcome], name: &str) -> &'a End {
        &outcomes.iter().find(|outcome| outcome.name == name).unwrap().end
    }

    #[test]
    fn each_way_of_ending_is_told_apart_and_the_rest_still_runs() {
        let dir = dir();
        let mut missing = script("missing", &dir.path, "");
        missing.record.executable = dir.path.join("no-such-file");
        let tests = vec![
            script("fails", &dir.path, "echo 'failures:'; echo '    a::b'; exit 101"),
            script("killed", &dir.path, "kill -ABRT $$"),
            missing,
            script(
                "passes",
                &dir.path,
                "echo ran > after; echo 'test result: ok. 2 passed; 0 failed; 1 ignored;'",
            ),
        ];
        let (outcomes, out) = run_all(tests, &dir, 1, EVENT_LIMIT);
        let outcomes = outcomes.unwrap();
        assert_eq!(end(&outcomes, "fails"), &End::Code(101));
        assert_eq!(end(&outcomes, "killed"), &End::Signal(6));
        assert!(matches!(end(&outcomes, "missing"), End::NotStarted(_)));
        assert_eq!(end(&outcomes, "passes"), &End::Code(0));
        assert!(dir.path.join("after").is_file());
        assert_eq!(outcomes.iter().filter(|outcome| outcome.passed()).count(), 1);
        assert_eq!(
            outcomes.iter().find(|o| o.name == "fails").unwrap().failed_names,
            ["a::b"]
        );
        assert_eq!(outcomes.iter().find(|o| o.name == "passes").unwrap().counts.passed, 2);
        // The output of a passing one is not printed; its line is.
        assert!(out.contains("passes") && !out.contains("test result: ok."), "{out}");
    }

    #[test]
    fn the_output_of_a_failed_one_is_printed_whole_and_not_mixed_with_another() {
        let dir = dir();
        // Each writes to both streams, waits while the other writes, and writes again.
        let body =
            |word: &str| format!("echo {word}-1; sleep 0.2; echo {word}-2 >&2; sleep 0.2; echo {word}-3; exit 1");
        let tests = vec![
            script("left", &dir.path, &body("left")),
            script("right", &dir.path, &body("right")),
        ];
        let (outcomes, out) = run_all(tests, &dir, 2, EVENT_LIMIT);
        assert_eq!(outcomes.unwrap().len(), 2);
        for word in ["left", "right"] {
            assert!(out.contains(&format!("{word}-1\n{word}-2\n{word}-3\n")), "{out}");
        }
    }

    #[test]
    fn no_more_than_the_given_number_run_at_once() {
        let dir = dir();
        let tests = |count: usize, body: &str| (0..count).map(|n| script(&n.to_string(), &dir.path, body)).collect();
        // Each counts the markers of the ones that run while it does.
        let counting = "touch run-$$; sleep 0.2; ls run-* | wc -l >> counts; rm run-$$";
        run_all(tests(6, counting), &dir, 2, EVENT_LIMIT).0.unwrap();
        let counts = fs::read_to_string(dir.path.join("counts")).unwrap();
        assert_eq!(counts.lines().count(), 6);
        assert!(
            counts.lines().all(|line| line.trim().parse::<usize>().unwrap() <= 2),
            "{counts}"
        );
        // Each passes only once it sees all three, so they pass only when they run at the same time.
        let meeting = "touch in-$$; while [ $(ls in-* | wc -l) -lt 3 ]; do sleep 0.02; done";
        let (outcomes, out) = run_all(tests(3, meeting), &dir, 3, EVENT_LIMIT);
        assert!(outcomes.unwrap().iter().all(Outcome::passed), "{out}");
    }

    #[test]
    fn what_an_executable_records_as_not_run_is_in_its_outcome_alone() {
        let dir = dir();
        let line = "printf 'tool\\ttmux\\t%s\\n'";
        let tests = vec![
            script("says", &dir.path, &format!("{line} a >> \"${}\"", not_run::RECORD_ENV)),
            // Failing example: one that records nothing has none, although another did.
            script("silent", &dir.path, "true"),
        ];
        let (outcomes, _) = run_all(tests, &dir, 1, EVENT_LIMIT);
        let outcomes = outcomes.unwrap();
        let records = |name: &str| &outcomes.iter().find(|outcome| outcome.name == name).unwrap().not_run;
        assert_eq!(records("says").len(), 1);
        assert_eq!(records("says")[0].thing, "tmux");
        assert!(records("silent").is_empty());
    }

    #[test]
    fn the_environment_and_the_directory_are_the_recorded_ones() {
        let dir = dir();
        let tests = vec![script(
            "env",
            &dir.path,
            "printf '%s:%s:%s' \"$ONLY\" \"${HOME-unset}\" \"$0\" > seen",
        )];
        run_all(tests, &dir, 1, EVENT_LIMIT).0.unwrap();
        assert_eq!(
            fs::read_to_string(dir.path.join("seen")).unwrap(),
            "this:unset:--test-threads=8"
        );
    }

    #[test]
    fn at_the_deadline_the_running_ones_end_with_what_they_started() {
        let dir = dir();
        let sleeper = dir.path.join("pool-sleeper");
        test_exec::copy_sleep(&sleeper);
        let body = format!("'{}' 600 & echo > started; wait", sleeper.display());
        let (outcomes, _) = run_all(vec![script("slow", &dir.path, &body)], &dir, 1, Duration::from_secs(5));
        assert_eq!(outcomes.err(), Some(Stop::Timeout));
        assert!(dir.path.join("started").is_file(), "the grandchild was never started");
        assert!(gone(&sleeper), "the grandchild stayed");
    }
}
