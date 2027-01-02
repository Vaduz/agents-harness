use super::*;
use crate::phases::core::plan::Ended;
use crate::phases::core::spec::{Phase, parse};
use std::time::Duration;

struct Fake {
    settings: Result<Settings, String>,
    sessions: Vec<Seen>,
    lock_free: bool,
    /// How each command ends, by its label (success when not listed).
    ends: Vec<(&'static str, Ended)>,
    ran: Vec<String>,
    limits: Vec<u64>,
    asked_sessions: std::cell::Cell<bool>,
    locked: bool,
}

impl Fake {
    fn with(text: &str) -> Fake {
        let table: toml::Table = text.parse().unwrap();
        Fake {
            settings: Ok(parse(table.get("phase").and_then(|value| value.as_table()).unwrap())),
            sessions: Vec::new(),
            lock_free: true,
            ends: Vec::new(),
            ran: Vec::new(),
            limits: Vec::new(),
            asked_sessions: std::cell::Cell::new(false),
            locked: false,
        }
    }
}

impl World for Fake {
    fn settings(&self, _root: &Path) -> Result<Settings, String> {
        self.settings.clone()
    }
    fn sessions(&self, _clone: &Path) -> Vec<Seen> {
        self.asked_sessions.set(true);
        self.sessions.clone()
    }
    fn lock(&mut self, _context: &Context) -> bool {
        self.locked = self.lock_free;
        self.lock_free
    }
    fn run(&mut self, _context: &Context, row: &Row) -> Ran {
        self.ran.push(row.label.clone());
        self.limits.push(row.timeout_seconds);
        let ended = self
            .ends
            .iter()
            .find(|(label, _)| *label == row.label)
            .map_or(Ended::Exit(0), |(_, ended)| ended.clone());
        Ran {
            ended,
            output: "out 1\nout 2\nout 3\nout 4\nout 5\nout 6\nout 7\nout 8\nout 9\nout 10\nout 11\nout 12\nout 13\nout 14\nout 15\nout 16\nout 17\nout 18\nout 19\nout 20\nout 21\nout 22\nout 23\nout 24\nout 25\nout 26\nout 27\nout 28\nout 29\nout 30\n".to_string(),
            elapsed: Duration::from_secs(2),
        }
    }
    fn keep(&mut self, _context: &Context, _row: &Row, _ran: &Ran) -> Option<PathBuf> {
        Some(PathBuf::from("/state/phases/x.log"))
    }
}

fn context(phase: Phase) -> Context {
    Context {
        phase,
        clone: PathBuf::from("/w/repo2"),
        settings_root: PathBuf::from("/w/repo"),
        worker: Some(2),
        issue: None,
        budget_seconds: None,
    }
}

fn go(world: &mut Fake, phase: Phase, checking: bool) -> (Flow, Vec<(Level, String)>) {
    let mut said = Vec::new();
    let flow = execute(&context(phase), checking, world, &mut |level, text| {
        said.push((level, text));
    });
    (flow, said)
}

const THREE: &str = "[[phase.task_accept]]\ncommand = \"a\"\nlabel = \"first\"\n\n[[phase.task_accept]]\ncommand = \"b\"\nlabel = \"second\"\n\n[[phase.task_accept]]\ncommand = \"c\"\nlabel = \"third\"\n";

#[test]
fn a_phase_with_commands_runs_each_once_in_order_and_one_without_runs_nothing() {
    let mut world = Fake::with(THREE);
    let (flow, said) = go(&mut world, Phase::TaskAccept, false);
    assert_eq!(flow, Flow::Go);
    assert_eq!(world.ran, ["first", "second", "third"]);
    assert_eq!(
        said.iter()
            .filter(|(_, text)| text.contains("が終わった（2 秒）"))
            .count(),
        3
    );
    assert!(said.iter().all(|(level, _)| *level == Level::Info));
    // Passing example: the phases that have no command run nothing and say nothing.
    let mut world = Fake::with(THREE);
    let (flow, said) = go(&mut world, Phase::WorkerAdd, false);
    assert_eq!(
        (flow, world.ran.len(), said.len(), world.locked),
        (Flow::Go, 0, 0, false)
    );
}

#[test]
fn a_command_that_fails_warns_and_the_rest_run_and_only_a_required_one_stops_the_operation() {
    let mut world = Fake::with(THREE);
    world.ends = vec![("first", Ended::Exit(3))];
    let (flow, said) = go(&mut world, Phase::TaskAccept, false);
    // Passing example: the failure is a warning with the tail of the output (20 lines) and where the whole is, and the operation goes on.
    assert_eq!(flow, Flow::Go);
    assert_eq!(world.ran, ["first", "second", "third"]);
    let warning = said.iter().find(|(level, _)| *level == Level::Warn).expect("warning");
    assert!(warning.1.contains("first が失敗した: 終了コード 3"));
    assert!(warning.1.contains("out 30") && warning.1.contains("out 11") && !warning.1.contains("out 10\n"));
    assert!(warning.1.contains("出力の全文: /state/phases/x.log"));
    // The command of the failed row follows its warning, once; a row that goes well gives none.
    assert_eq!(
        said.iter()
            .filter(|(level, _)| *level == Level::ByHand)
            .map(|(_, text)| text.as_str())
            .collect::<Vec<_>>(),
        ["a"]
    );
    // Failing example: the same failure of a required row stops, and the rows after it do not run.
    let mut world = Fake::with(&THREE.replace("label = \"first\"", "label = \"first\"\nrequired = true"));
    world.ends = vec![("first", Ended::TimedOut(5))];
    let (flow, said) = go(&mut world, Phase::TaskAccept, false);
    assert_eq!(flow, Flow::Stop);
    assert_eq!(world.ran, ["first"]);
    assert!(
        said.iter()
            .any(|(_, text)| text.contains("required の行 first が失敗した"))
    );
    // A required row that succeeds does not stop.
    let mut world = Fake::with(&THREE.replace("label = \"first\"", "label = \"first\"\nrequired = true"));
    assert_eq!(go(&mut world, Phase::TaskAccept, false).0, Flow::Go);
    assert_eq!(world.ran.len(), 3);
}

#[test]
fn a_mistake_in_the_settings_or_unreadable_settings_run_nothing_and_do_not_stop_the_operation() {
    let mut world =
        Fake::with("[[phase.task_accept]]\ncommand = \"a\"\n\n[[phase.worker_add]]\nlabel = \"no command\"\n");
    let (flow, said) = go(&mut world, Phase::TaskAccept, false);
    assert_eq!((flow, world.ran.len()), (Flow::Go, 0));
    assert!(
        said.iter()
            .any(|(level, text)| *level == Level::Warn && text.contains("worker_add の 1 番目を除いた"))
    );
    assert!(said.iter().any(|(_, text)| text.contains("何も実行しない")));
    let mut world = Fake::with(THREE);
    world.settings = Err("読めない".to_string());
    let (flow, said) = go(&mut world, Phase::TaskAccept, false);
    assert_eq!((flow, world.ran.len()), (Flow::Go, 0));
    assert!(said[0].1.contains("設定を読めないので、何も実行しない（読めない）"));
}

#[test]
fn a_clone_with_a_busy_session_and_a_clone_that_is_locked_run_nothing() {
    let busy = Seen {
        pid: 9,
        status: crate::session_status::Status::Busy,
        is_self: false,
    };
    let mut world = Fake::with(THREE);
    world.sessions = vec![busy.clone()];
    let (flow, said) = go(&mut world, Phase::TaskAccept, false);
    assert_eq!((flow, world.ran.len(), world.locked), (Flow::Go, 0, false));
    assert!(said[0].1.contains("実行しない") && said[0].1.contains("busy"));
    // Passing example: the same session, idle.
    let mut world = Fake::with(THREE);
    world.sessions = vec![Seen {
        status: crate::session_status::Status::Idle,
        ..busy
    }];
    assert_eq!(go(&mut world, Phase::TaskAccept, false).0, Flow::Go);
    assert_eq!(world.ran.len(), 3);
    // Failing example: another phase holds the lock of the clone.
    let mut world = Fake::with(THREE);
    world.lock_free = false;
    let (flow, said) = go(&mut world, Phase::TaskAccept, false);
    assert_eq!((flow, world.ran.len()), (Flow::Go, 0));
    assert!(said[0].1.contains("別のフェーズが実行中"));
}

#[test]
fn check_says_what_would_run_and_runs_nothing_and_looks_at_no_session_and_takes_no_lock() {
    let mut world = Fake::with(THREE);
    world.sessions = vec![Seen {
        pid: 9,
        status: crate::session_status::Status::Busy,
        is_self: false,
    }];
    let (flow, said) = go(&mut world, Phase::TaskAccept, true);
    assert_eq!(
        (flow, world.ran.len(), world.locked, world.asked_sessions.get()),
        (Flow::Go, 0, false, false)
    );
    let text: Vec<&str> = said.iter().map(|(_, text)| text.as_str()).collect();
    assert!(text[0].contains("--check なので実行しない"));
    assert_eq!(text.iter().filter(|line| line.starts_with("  ")).count(), 3);
    assert!(text[1].contains("first: a（タイムアウト 600 秒。失敗しても元の操作は続ける）"));
}

#[test]
fn when_something_waits_the_commands_share_a_budget_and_the_rest_do_not_start_when_it_is_spent() {
    // Each command takes 2 seconds in the fake. A budget of 3: the first may take 3, the second what is left (1), and the third does not start.
    let mut world = Fake::with(THREE);
    let mut with_budget = context(Phase::TaskAccept);
    with_budget.budget_seconds = Some(3);
    let mut said = Vec::new();
    let flow = execute(&with_budget, false, &mut world, &mut |level, text| {
        said.push((level, text));
    });
    assert_eq!(flow, Flow::Go);
    assert_eq!(
        (world.ran.as_slice(), world.limits.as_slice()),
        (&["first".to_string(), "second".to_string()][..], &[3, 1][..])
    );
    assert!(
        said.iter().any(|(level, text)| *level == Level::Warn
            && text.contains("待つ時間を使い切った")
            && text.contains("third"))
    );
    // Passing example: with no budget, every command has its own limit and all of them run.
    let mut world = Fake::with(THREE);
    go(&mut world, Phase::TaskAccept, false);
    assert_eq!(world.limits, [600, 600, 600]);
}
