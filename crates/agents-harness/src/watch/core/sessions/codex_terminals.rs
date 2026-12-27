//! Which thread a Codex terminal is talking to. Pure: the caller reads the processes and the rollouts and passes in what they held.
//!
//! With codex-cli 0.162.1 the terminal process holds no rollout. One `codex app-server` daemon runs per Codex home, every terminal of that home connects to it over a unix socket, and the daemon holds the rollout of every thread it
//! has loaded (measured 2026-10-16: the second terminal started no daemon of its own, and a daemon outlives the terminal that started it). The socket says which daemon a terminal talks to, not which thread, so the thread is
//! chosen from the daemon's by the one other fact that is observable: the `cwd` in the first line of the rollout is the terminal's own `cwd`. That is exact when one terminal and one thread share a directory, and a guess when
//! they do not (two terminals in one directory cannot be told apart from outside). A guess still makes a row, which is better than a live terminal missing from the list, but it is never used to restart: a conversation continued
//! from the wrong thread is worse than a refusal.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use super::codex::{invocation::is_codex_terminal_command, rollout::CodexSessionMeta};
use crate::watch::core::ps::{ProcInfo, process_tree};
use crate::watch::core::unix_sockets::UnixPeers;

/// A thread with a person at it, as a process holds it open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeldThread {
    pub file: PathBuf,
    pub meta: CodexSessionMeta,
    pub written_at_ms: i64,
    /// `meta.cwd` as a place on disk (symlinks resolved where they could be), so two spellings of one directory compare equal.
    pub place: String,
}

/// What `io` found out about one terminal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerminalHolds {
    pub pid: u32,
    /// Where the terminal runs, as a place on disk, or None where `/proc` cannot say.
    pub place: Option<String>,
    /// The thread id on its command line (`codex resume <id>`), which settles a tie among the daemon's threads and nothing else.
    pub resumed: Option<String>,
    /// What the terminal process itself holds open (a Codex that does not use a daemon).
    pub own: Vec<HeldThread>,
    /// What the daemons it is connected to, or has started, hold open.
    pub served: Vec<HeldThread>,
}

/// The thread chosen for a terminal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TerminalThread {
    /// The one thread that can be this terminal's.
    Exact(HeldThread),
    /// The best of several candidates (`competing` of them): good for a row, not for a restart.
    Guess { thread: HeldThread, competing: usize },
    /// The daemon holds threads, but none runs where the terminal does (the first one's directory).
    OtherPlace(String),
    /// Nothing is held for it (no conversation has started, or nothing could be read).
    Nothing,
}

impl TerminalThread {
    /// The thread to show a row for, whether certain or not.
    pub fn for_row(&self) -> Option<&HeldThread> {
        match self {
            TerminalThread::Exact(thread) | TerminalThread::Guess { thread, .. } => Some(thread),
            TerminalThread::OtherPlace(_) | TerminalThread::Nothing => None,
        }
    }
}

/// Most recently written first; the path breaks a tie so the order does not depend on how the files were listed.
fn newest_first(threads: &mut [HeldThread]) {
    threads.sort_by(|a, b| b.written_at_ms.cmp(&a.written_at_ms).then_with(|| a.file.cmp(&b.file)));
}

/// The threads chosen so far, by the pid of the terminal.
type Chosen = BTreeMap<u32, TerminalThread>;

/// The threads still open to a terminal, newest first, by the pid of the terminal.
type Candidates = BTreeMap<u32, Vec<HeldThread>>;

/// Chooses a thread for every terminal. Each thread goes to at most one terminal.
///
/// The steps run in this order, and each one leaves `taken` (the files already given to a terminal) for the next: the threads the terminals hold themselves (`settle_own`), then the daemon's threads that run where a terminal does
/// (`gather_candidates`), the terminals with a single candidate nobody else wants (`settle_certain`), and last the guesses for the rest (`guess_rest`). The order is the meaning: a certain thread is taken before any guess,
/// so a guess never takes it.
pub fn assign_threads(terminals: &[TerminalHolds]) -> BTreeMap<u32, TerminalThread> {
    let (mut chosen, mut taken) = settle_own(terminals);
    let mut candidates = gather_candidates(terminals, &mut chosen, &taken);
    settle_certain(&mut candidates, &mut taken, &mut chosen);
    guess_rest(terminals, candidates, &mut taken, &mut chosen);
    chosen
}

/// What the process itself holds is certain: whichever it wrote last is the one it is talking to (starting a new thread can leave the previous descriptor behind). Returns those threads, and the files they were taken from.
fn settle_own(terminals: &[TerminalHolds]) -> (Chosen, BTreeSet<PathBuf>) {
    let mut chosen = Chosen::new();
    let mut taken = BTreeSet::new();
    for terminal in terminals {
        let mut own = terminal.own.clone();
        newest_first(&mut own);
        if let Some(thread) = own.into_iter().next() {
            taken.insert(thread.file.clone());
            chosen.insert(terminal.pid, TerminalThread::Exact(thread));
        }
    }
    (chosen, taken)
}

/// The daemon's threads that run where the terminal does, newest first, without those another terminal holds itself (`taken`) and without the same file twice.
fn candidates_here(terminal: &TerminalHolds, taken: &BTreeSet<PathBuf>) -> Vec<HeldThread> {
    let mut here: Vec<HeldThread> = Vec::new();
    for thread in &terminal.served {
        if terminal.place.as_deref() == Some(thread.place.as_str())
            && !taken.contains(&thread.file)
            && !here.iter().any(|seen| seen.file == thread.file)
        {
            here.push(thread.clone());
        }
    }
    newest_first(&mut here);
    here
}

/// Collects the candidates of every terminal that has no thread yet. A terminal with none is settled here: the daemon's first thread says where the others run (`OtherPlace`), and with no thread at all it has `Nothing`.
fn gather_candidates(terminals: &[TerminalHolds], chosen: &mut Chosen, taken: &BTreeSet<PathBuf>) -> Candidates {
    let mut candidates = Candidates::new();
    let pending: Vec<&TerminalHolds> = terminals
        .iter()
        .filter(|terminal| !chosen.contains_key(&terminal.pid))
        .collect();
    for terminal in pending {
        let here = candidates_here(terminal, taken);
        if here.is_empty() {
            let other = terminal.served.first().map(|thread| thread.meta.cwd.clone());
            chosen.insert(
                terminal.pid,
                other.map_or(TerminalThread::Nothing, TerminalThread::OtherPlace),
            );
        } else {
            candidates.insert(terminal.pid, here);
        }
    }
    candidates
}

/// The terminals whose only candidate no other terminal wants.
fn certain_pids(candidates: &Candidates) -> Vec<u32> {
    let mut wanted: BTreeMap<&PathBuf, usize> = BTreeMap::new();
    for threads in candidates.values() {
        for thread in threads {
            *wanted.entry(&thread.file).or_default() += 1;
        }
    }
    candidates
        .iter()
        .filter(|(_, threads)| threads.len() == 1 && wanted[&threads[0].file] == 1)
        .map(|(pid, _)| *pid)
        .collect()
}

/// A terminal whose only candidate no other terminal wants is certain: it takes the thread and leaves `candidates`.
fn settle_certain(candidates: &mut Candidates, taken: &mut BTreeSet<PathBuf>, chosen: &mut Chosen) {
    for pid in certain_pids(candidates) {
        let thread = candidates.remove(&pid).expect("a candidate").remove(0);
        taken.insert(thread.file.clone());
        chosen.insert(pid, TerminalThread::Exact(thread));
    }
}

/// The terminals left to guess for, the fewest candidates first (the least choice is settled before the most), the pid breaking a tie.
fn guess_order(candidates: Candidates) -> Vec<(u32, Vec<HeldThread>)> {
    let mut rest: Vec<(u32, Vec<HeldThread>)> = candidates.into_iter().collect();
    rest.sort_by_key(|(pid, threads)| (threads.len(), *pid));
    rest
}

/// The guess for one terminal among its candidates that are still free: a command line naming one of them wins; otherwise the newest. None when every candidate has gone to another terminal.
fn guess_for(terminal: &TerminalHolds, threads: Vec<HeldThread>, taken: &BTreeSet<PathBuf>) -> Option<HeldThread> {
    let free: Vec<HeldThread> = threads
        .into_iter()
        .filter(|thread| !taken.contains(&thread.file))
        .collect();
    let named = terminal
        .resumed
        .as_deref()
        .and_then(|id| free.iter().find(|thread| thread.meta.thread_id == id));
    named.or_else(|| free.first()).cloned()
}

/// The rest guess, in the order of `guess_order`. `competing` is the larger of the terminal's candidates and the number of terminals guessing.
fn guess_rest(terminals: &[TerminalHolds], candidates: Candidates, taken: &mut BTreeSet<PathBuf>, chosen: &mut Chosen) {
    let rest = guess_order(candidates);
    let sharing = rest.len();
    for (pid, threads) in rest {
        let terminal = terminals
            .iter()
            .find(|terminal| terminal.pid == pid)
            .expect("a terminal");
        let competing = threads.len().max(sharing);
        match guess_for(terminal, threads, taken) {
            Some(thread) => {
                taken.insert(thread.file.clone());
                chosen.insert(pid, TerminalThread::Guess { thread, competing });
            }
            None => {
                chosen.insert(pid, TerminalThread::Nothing);
            }
        }
    }
}

/// The terminal `codex` in the pane whose shell is `root` that is connected to the daemon `daemon`, when there is exactly one. A command run for a terminal that talks to a daemon is a child of the daemon, not of the terminal
/// (measured on codex-cli 0.162.1, 2026-10-16: the tool's `sleep` had the daemon above it and the terminal nowhere), so a walk up the parents from such a command reaches the daemon, and the terminal is looked for below the pane's shell
/// instead. A terminal is connected to the daemon by the unix socket (`peers`), or, where `ss` told nothing, by the daemon having been started below it. Two terminals of one pane, or none, are not told apart: the caller refuses.
pub fn terminal_of_daemon(procs: &[ProcInfo], peers: &UnixPeers, daemon: u32, root: u32) -> Option<u32> {
    let in_pane = process_tree(procs, root);
    let mut linked = procs
        .iter()
        .filter(|proc| is_codex_terminal_command(&proc.command) && in_pane.contains(&proc.pid))
        .filter(|proc| {
            peers.get(&proc.pid).is_some_and(|others| others.contains(&daemon))
                || process_tree(procs, proc.pid).contains(&daemon)
        })
        .map(|proc| proc.pid);
    let first = linked.next()?;
    linked.next().is_none().then_some(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn thread(id: &str, place: &str, written: i64) -> HeldThread {
        HeldThread {
            file: PathBuf::from(format!("/home/u/.codex/sessions/2026/10/16/rollout-{id}.jsonl")),
            meta: CodexSessionMeta {
                thread_id: id.to_string(),
                cwd: place.to_string(),
                cli_version: None,
                originator: None,
                thread_source: None,
                parent_thread_id: None,
                subagent: false,
                forked_from_id: None,
                started_at_ms: None,
            },
            written_at_ms: written,
            place: place.to_string(),
        }
    }

    fn terminal(pid: u32, place: &str, served: Vec<HeldThread>) -> TerminalHolds {
        TerminalHolds {
            pid,
            place: Some(place.to_string()),
            resumed: None,
            own: Vec::new(),
            served,
        }
    }

    fn id_of(found: &TerminalThread) -> Option<&str> {
        found.for_row().map(|thread| thread.meta.thread_id.as_str())
    }

    fn running(pid: u32, ppid: u32, command: &str) -> ProcInfo {
        ProcInfo {
            pid,
            ppid,
            command: command.to_string(),
            pgid: None,
            sid: None,
        }
    }

    #[test]
    fn the_daemon_of_a_command_is_read_over_to_the_one_terminal_of_its_pane() {
        // The shape measured on codex-cli 0.162.1: the pane's shell (10) runs the terminal (11); the daemon (50) was started by an earlier terminal and now hangs below the tmux server (1); the terminal is connected to it by a socket.
        let procs = vec![
            running(10, 1, "-zsh"),
            running(11, 10, "codex"),
            running(
                50,
                1,
                "/h/.codex/packages/x/bin/codex app-server --listen unix:// --managed-daemon",
            ),
            running(20, 1, "-zsh"),
            running(21, 20, "codex"),
        ];
        let socket: UnixPeers = [(11, BTreeSet::from([50])), (21, BTreeSet::from([50]))].into();
        // Passing example: of the two terminals that share the daemon, the one in the pane is taken.
        assert_eq!(terminal_of_daemon(&procs, &socket, 50, 10), Some(11));
        assert_eq!(terminal_of_daemon(&procs, &socket, 50, 20), Some(21));
        // Failing examples: a pane without a terminal; a terminal connected to another daemon; a daemon nothing is connected to.
        assert_eq!(terminal_of_daemon(&procs, &socket, 50, 99), None);
        let other: UnixPeers = [(11, BTreeSet::from([60]))].into();
        assert_eq!(terminal_of_daemon(&procs, &other, 50, 10), None);
        assert_eq!(terminal_of_daemon(&procs, &UnixPeers::new(), 50, 10), None);
    }

    #[test]
    fn two_terminals_in_one_pane_are_not_told_apart() {
        let procs = vec![
            running(10, 1, "-zsh"),
            running(11, 10, "codex"),
            running(12, 10, "codex resume a"),
            running(50, 1, "codex app-server --listen unix://"),
        ];
        let both: UnixPeers = [(11, BTreeSet::from([50])), (12, BTreeSet::from([50]))].into();
        // Failing example: both are connected, so neither is taken (a restart from the wrong terminal would continue the wrong conversation).
        assert_eq!(terminal_of_daemon(&procs, &both, 50, 10), None);
        // Passing example: only one of them is connected to this daemon.
        let one: UnixPeers = [(12, BTreeSet::from([50]))].into();
        assert_eq!(terminal_of_daemon(&procs, &one, 50, 10), Some(12));
    }

    #[test]
    fn without_a_socket_the_daemon_below_the_terminal_is_the_link() {
        // `ss` told nothing (not installed): a daemon started below the terminal belongs to it.
        let procs = vec![
            running(10, 1, "-zsh"),
            running(11, 10, "codex"),
            running(50, 11, "codex app-server --listen unix://"),
        ];
        assert_eq!(terminal_of_daemon(&procs, &UnixPeers::new(), 50, 10), Some(11));
    }

    #[test]
    fn each_terminal_takes_the_thread_that_runs_where_it_does() {
        // The shape measured on codex-cli 0.162.1: one daemon holds the threads of two terminals, which run in different directories, and one thread whose terminal has ended.
        let held = vec![
            thread("a", "/w/one", 10),
            thread("b", "/w/two", 20),
            thread("orphan", "/w/gone", 30),
        ];
        let terminals = [terminal(1, "/w/one", held.clone()), terminal(2, "/w/two", held)];
        let chosen = assign_threads(&terminals);
        assert!(matches!(&chosen[&1], TerminalThread::Exact(found) if found.meta.thread_id == "a"));
        assert!(matches!(&chosen[&2], TerminalThread::Exact(found) if found.meta.thread_id == "b"));
    }

    #[test]
    fn the_cases_that_are_not_certain_are_told_from_the_ones_that_are() {
        let two_here = vec![thread("old", "/w/one", 10), thread("new", "/w/one", 20)];
        let mut named = terminal(9, "/w/one", two_here.clone());
        named.resumed = Some("old".to_string());
        let mut own_terminal = terminal(5, "/w/one", Vec::new());
        own_terminal.own = vec![
            thread("held-by-itself", "/elsewhere", 1),
            thread("held-newer", "/elsewhere", 2),
        ];
        let cases: Vec<(&str, Vec<TerminalHolds>, u32, TerminalThread)> = vec![
            (
                "a terminal with two threads where it runs takes the newest, as a guess",
                vec![terminal(1, "/w/one", two_here.clone())],
                1,
                TerminalThread::Guess {
                    thread: thread("new", "/w/one", 20),
                    competing: 2,
                },
            ),
            (
                "its own command line settles a tie",
                vec![named],
                9,
                TerminalThread::Guess {
                    thread: thread("old", "/w/one", 10),
                    competing: 2,
                },
            ),
            (
                "the daemon holds threads but none runs where the terminal does",
                vec![terminal(1, "/w/one", vec![thread("a", "/w/two", 1)])],
                1,
                TerminalThread::OtherPlace("/w/two".to_string()),
            ),
            (
                "the daemon holds nothing for it (the conversation has not started)",
                vec![terminal(1, "/w/one", Vec::new())],
                1,
                TerminalThread::Nothing,
            ),
            (
                "a terminal whose directory cannot be read matches nothing",
                vec![TerminalHolds {
                    place: None,
                    ..terminal(1, "/w/one", vec![thread("a", "/w/one", 1)])
                }],
                1,
                TerminalThread::OtherPlace("/w/one".to_string()),
            ),
            (
                "a process that holds a rollout itself is certain, without looking at where it runs, and takes the newest",
                vec![own_terminal],
                5,
                TerminalThread::Exact(thread("held-newer", "/elsewhere", 2)),
            ),
        ];
        for (name, terminals, pid, expected) in cases {
            assert_eq!(assign_threads(&terminals)[&pid], expected, "{name}");
        }
    }

    #[test]
    fn two_terminals_in_one_directory_each_get_a_thread_but_neither_is_certain() {
        // Failing example for "certain": the daemon holds two threads for one directory and two terminals run there, so which is whose cannot be told. Each thread still goes to only one terminal.
        let held = vec![thread("x", "/w/one", 10), thread("y", "/w/one", 20)];
        let chosen = assign_threads(&[terminal(1, "/w/one", held.clone()), terminal(2, "/w/one", held)]);
        assert!(matches!(chosen[&1], TerminalThread::Guess { competing: 2, .. }));
        assert!(matches!(chosen[&2], TerminalThread::Guess { competing: 2, .. }));
        assert_ne!(id_of(&chosen[&1]), id_of(&chosen[&2]));
        // One thread and two terminals: the first takes it as a guess, the other has nothing (it may be a terminal that has not started a conversation).
        let one = vec![thread("x", "/w/one", 10)];
        let chosen = assign_threads(&[terminal(1, "/w/one", one.clone()), terminal(2, "/w/one", one)]);
        assert!(matches!(chosen[&1], TerminalThread::Guess { competing: 2, .. }));
        assert_eq!(chosen[&2], TerminalThread::Nothing);
    }

    #[test]
    fn a_process_takes_the_newest_thread_it_holds_itself_and_a_terminal_without_one_takes_none() {
        let mut holding = terminal(1, "/w/one", Vec::new());
        holding.own = vec![thread("older", "/w/one", 1), thread("newer", "/w/one", 2)];
        let empty = terminal(2, "/w/one", vec![thread("served", "/w/one", 5)]);
        let (chosen, taken) = settle_own(&[holding, empty]);
        // Passing example: the newest of what terminal 1 holds is chosen, and its file is taken.
        assert_eq!(chosen[&1], TerminalThread::Exact(thread("newer", "/w/one", 2)));
        assert_eq!(taken, BTreeSet::from([thread("newer", "/w/one", 2).file]));
        // Failing example: terminal 2 holds nothing itself, so the daemon's thread is not decided here.
        assert!(!chosen.contains_key(&2));
    }

    #[test]
    fn the_candidates_are_the_threads_where_the_terminal_runs_that_nobody_holds_and_that_are_new_files() {
        let served = vec![
            thread("old", "/w/one", 10),
            thread("new", "/w/one", 20),
            thread("old", "/w/one", 10),
            thread("elsewhere", "/w/two", 30),
            thread("held", "/w/one", 40),
        ];
        let taken = BTreeSet::from([thread("held", "/w/one", 40).file]);
        let ids = |found: Vec<HeldThread>| {
            found
                .into_iter()
                .map(|thread| thread.meta.thread_id)
                .collect::<Vec<_>>()
        };
        // Passing example: the newest first, the same file once.
        assert_eq!(
            ids(candidates_here(&terminal(1, "/w/one", served.clone()), &taken)),
            ["new", "old"]
        );
        // Failing examples: a terminal whose place cannot be read has no candidate; nor has one that runs elsewhere.
        let unreadable = TerminalHolds {
            place: None,
            ..terminal(1, "/w/one", served.clone())
        };
        assert!(candidates_here(&unreadable, &taken).is_empty());
        assert!(candidates_here(&terminal(1, "/w/three", served), &taken).is_empty());
    }

    #[test]
    fn a_terminal_without_a_candidate_is_settled_where_the_candidates_are_gathered() {
        let held = vec![thread("a", "/w/two", 1)];
        let terminals = [terminal(1, "/w/one", held.clone()), terminal(2, "/w/two", held)];
        let mut chosen = Chosen::new();
        let candidates = gather_candidates(&terminals, &mut chosen, &BTreeSet::new());
        // Failing example: terminal 1 runs where no thread does, so it is settled with the other place and is not a candidate.
        assert_eq!(chosen[&1], TerminalThread::OtherPlace("/w/two".to_string()));
        assert!(!candidates.contains_key(&1));
        // Passing example: terminal 2 has a candidate and is left to the later steps.
        assert_eq!(candidates[&2].len(), 1);
        assert!(!chosen.contains_key(&2));
        // A terminal that already has a thread is not gathered for.
        let mut done = Chosen::from([(2, TerminalThread::Nothing)]);
        assert!(gather_candidates(&terminals, &mut done, &BTreeSet::new()).is_empty());
    }

    #[test]
    fn a_candidate_is_certain_only_when_it_is_the_only_one_and_nobody_else_wants_it() {
        let a = thread("a", "/w/one", 10);
        let b = thread("b", "/w/one", 20);
        let mut candidates = Candidates::from([
            (1, vec![a.clone()]),
            (2, vec![a.clone(), b.clone()]),
            (3, vec![b.clone()]),
            (4, vec![thread("c", "/w/one", 5)]),
        ]);
        // Passing example: terminal 4 alone wants `c`. Failing examples: terminals 1 and 2 both want `a`, and terminal 3's `b` is also wanted by 2; terminal 2 has two candidates.
        assert_eq!(certain_pids(&candidates), [4]);
        let mut taken = BTreeSet::new();
        let mut chosen = Chosen::new();
        settle_certain(&mut candidates, &mut taken, &mut chosen);
        assert_eq!(chosen.keys().copied().collect::<Vec<_>>(), [4]);
        assert!(matches!(&chosen[&4], TerminalThread::Exact(found) if found.meta.thread_id == "c"));
        assert_eq!(candidates.keys().copied().collect::<Vec<_>>(), [1, 2, 3]);
        assert_eq!(taken.len(), 1);
    }

    #[test]
    fn a_guess_takes_the_command_line_thread_then_the_newest_free_one_and_none_when_all_are_gone() {
        let old = thread("old", "/w/one", 10);
        let new = thread("new", "/w/one", 20);
        let mut named = terminal(1, "/w/one", Vec::new());
        named.resumed = Some("old".to_string());
        let plain = terminal(2, "/w/one", Vec::new());
        let both = vec![new.clone(), old.clone()];
        let ids = |found: Option<HeldThread>| found.map(|thread| thread.meta.thread_id);
        // Passing examples: the thread named on the command line, otherwise the newest.
        assert_eq!(
            ids(guess_for(&named, both.clone(), &BTreeSet::new())),
            Some("old".to_string())
        );
        assert_eq!(
            ids(guess_for(&plain, both.clone(), &BTreeSet::new())),
            Some("new".to_string())
        );
        // Failing examples: a named thread that another terminal has taken is not chosen; with every candidate taken there is none.
        let taken = BTreeSet::from([old.file.clone()]);
        assert_eq!(ids(guess_for(&named, both.clone(), &taken)), Some("new".to_string()));
        let all = BTreeSet::from([old.file, new.file]);
        assert_eq!(guess_for(&plain, both, &all), None);
    }

    #[test]
    fn the_guesses_are_made_for_the_fewest_candidates_first_and_a_taken_thread_leaves_nothing() {
        let a = thread("a", "/w/one", 20);
        let b = thread("b", "/w/one", 10);
        let candidates = Candidates::from([(2, vec![a.clone(), b]), (7, vec![a.clone()]), (1, vec![a.clone()])]);
        let order: Vec<u32> = guess_order(candidates.clone())
            .into_iter()
            .map(|(pid, _)| pid)
            .collect();
        assert_eq!(order, [1, 7, 2]);
        let terminals = [
            terminal(1, "/w/one", Vec::new()),
            terminal(2, "/w/one", Vec::new()),
            terminal(7, "/w/one", Vec::new()),
        ];
        let mut taken = BTreeSet::new();
        let mut chosen = Chosen::new();
        guess_rest(&terminals, candidates, &mut taken, &mut chosen);
        // Passing example: terminal 1 (fewest candidates, lowest pid) takes `a`; `competing` is the number of guessing terminals, 3.
        assert_eq!(
            chosen[&1],
            TerminalThread::Guess {
                thread: a,
                competing: 3
            }
        );
        // Failing example: terminal 7 has only `a`, which is gone, so it has nothing; terminal 2 falls to `b`.
        assert_eq!(chosen[&7], TerminalThread::Nothing);
        assert_eq!(id_of(&chosen[&2]), Some("b"));
    }

    #[test]
    fn the_terminal_with_the_fewest_candidates_chooses_first() {
        // Terminal 1 can only have `a`; terminal 2 could have `a` or `b`. Choosing in pid order would give `a` to terminal 2 if it came first, and leave terminal 1 nothing: the least choice goes first.
        let a = thread("a", "/w/one", 20);
        let b = thread("b", "/w/one", 10);
        let chosen = assign_threads(&[
            terminal(2, "/w/one", vec![a.clone(), b.clone()]),
            terminal(7, "/w/one", vec![a]),
        ]);
        assert_eq!(id_of(&chosen[&7]), Some("a"));
        assert_eq!(id_of(&chosen[&2]), Some("b"));
    }
}
