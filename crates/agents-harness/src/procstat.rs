//! One `/proc/<pid>/stat` line: where it is cut, what is read from it, and the one place it is read from the machine.
//!
//! The line is `pid (comm) state ppid ...`. `comm` is the executable's name inside parentheses and may itself hold spaces and parentheses (`(tmux: server)`, `(a) b)`), so a split on
//! whitespace shifts every field after it. **The cut is at the last `") "`** (`split_comm`), and every reader below goes through it: the start time (`parse_proc_start_ticks`), the name and the
//! parent (`parse_proc_name_and_parent`), whether the process is ending (`parse_proc_ending`) and the use of CPU and memory (`parse_proc_use`). The readers are in `watch` (the process table, the sessions and their use) and in `message` (whether the
//! session that started a hook is still the same process), two semantic spaces, so the part sits at the crate root (→ docs/decisions/architecture.md#proc-の-stat-の切り方は-1-か所).
//!
//! **Only `read` touches the machine.** Everything else takes the text and is pure, so `core` may call it. `watch::io::processes` (`ps`, `/proc`, `kill`) is the same subject and stays under `watch` for now;
//! it calls this part for every `stat` it reads.

use std::fmt::Display;

/// The name (`comm`) and what follows it, from one `stat` line, cut at the **last** `") "`. None when there is no such cut (no `comm`, or a line that ends there).
pub fn split_comm(stat: &str) -> Option<(&str, &str)> {
    let end = stat.rfind(") ")?;
    let comm = stat[..end].split_once('(')?.1;
    Some((comm, &stat[end + 2..]))
}

/// Field 22 (`starttime`) of one `stat` line, as the raw digits, or None when the line does not parse.
///
/// What follows `comm` starts at field 3, which puts `starttime` at index 19. The value stays a string because that is how the CLI records it in the session file, and the only thing done
/// with it is comparing the two for equality.
pub fn parse_proc_start_ticks(stat: &str) -> Option<String> {
    let (_, rest) = split_comm(stat)?;
    let ticks = rest.split_whitespace().nth(19)?;
    ticks
        .bytes()
        .all(|byte| byte.is_ascii_digit())
        .then(|| ticks.to_string())
}

/// The name (`comm`) and the parent pid from one `stat` line. The parent is the second field after the name. A line that does not parse gives ("", 0), and a parent that cannot be read is 0,
/// which ends a walk up the tree as the root does, so one unreadable line stops a walk instead of failing it.
pub fn parse_proc_name_and_parent(stat: &str) -> (String, u32) {
    let Some((name, rest)) = split_comm(stat) else {
        return (String::new(), 0);
    };
    let parent = rest
        .split_whitespace()
        .nth(1)
        .and_then(|parent| parent.parse().ok())
        .unwrap_or(0);
    (name.to_string(), parent)
}

/// The bit of `flags` the kernel sets when a process starts to exit (`PF_EXITING` in `include/linux/sched.h`).
const PF_EXITING: u64 = 0x4;

/// Whether the process of one `stat` line has ended or is ending: its state is zombie (`Z`) or dead (`X`, `x`), or `flags` (field 9) has `PF_EXITING`. The flag is what tells the time between the
/// release of the memory and the zombie, when the state still shows a running one and `environ` and `cmdline` are already empty. A line that does not parse is `false`: nothing is claimed about it.
pub fn parse_proc_ending(stat: &str) -> bool {
    let Some((_, rest)) = split_comm(stat) else {
        return false;
    };
    let mut fields = rest.split_whitespace();
    let state = fields.next();
    let flags = fields.nth(5).and_then(|flags| flags.parse::<u64>().ok());
    matches!(state, Some("Z" | "X" | "x")) || flags.is_some_and(|flags| flags & PF_EXITING != 0)
}

/// What a `stat` line says of one process that the resource reading needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProcUse {
    /// The CPU time the process and its reaped children have used, in clock ticks: `utime + stime + cutime + cstime`.
    pub ticks: u64,
    /// The resident set, in pages.
    pub rss_pages: u64,
    /// `starttime`, to tell a pid that was reused.
    pub start: u64,
}

/// The use of one process from its `stat` line, or None when it does not parse. What follows `comm` starts at field 3, so `utime` is at index 11, `stime` 12, `cutime` 13, `cstime` 14,
/// `starttime` 19 and `rss` 21.
pub fn parse_proc_use(stat: &str) -> Option<ProcUse> {
    let (_, rest) = split_comm(stat)?;
    let fields: Vec<&str> = rest.split_whitespace().collect();
    let number = |index: usize| -> Option<u64> { fields.get(index)?.parse().ok() };
    // `cutime` and `cstime` are signed in the kernel's text, and never negative in practice; a negative one is not a reading.
    let ticks = number(11)?
        .checked_add(number(12)?)?
        .checked_add(number(13)?)?
        .checked_add(number(14)?)?;
    Some(ProcUse {
        ticks,
        rss_pages: number(21)?,
        start: number(19)?,
    })
}

/// The `stat` text of `pid`, or None where it cannot be read (the process is gone, or there is no `/proc`). **The one read from the machine.** A `comm` that is not UTF-8 is replaced, not refused,
/// so the fields after it are still read.
pub fn read(pid: impl Display) -> Option<String> {
    let bytes = std::fs::read(format!("/proc/{pid}/stat")).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A real line cut after `starttime`, with the name in the place of `{comm}`.
    const LINE: &str = "4242 ({comm}) S 900 4242 4242 0 -1 4194560 900 0 0 0 12 4 0 0 20 0 1 0 987654 1000 300";

    #[test]
    fn a_zombie_a_dead_and_an_exiting_process_are_ending_and_a_living_one_is_not() {
        // Field 9 (`flags`) is the sixth after the state: 4194560 is a running program's, and 4194564 is the same with `PF_EXITING` (0x4).
        let line =
            |comm: &str, state: &str, flags: u32| format!("4242 ({comm}) {state} 900 4242 4242 0 -1 {flags} 900 0");
        // Failing examples (ended or ending): a zombie, a dead process, and one that is on its way out and still shows a running state.
        assert!(parse_proc_ending(&line("codex", "Z", 4_194_564)));
        assert!(parse_proc_ending(&line("codex", "X", 4_194_560)));
        assert!(parse_proc_ending(&line("codex", "R", 4_194_564)));
        assert!(parse_proc_ending(&line("a) Z", "D", 4_194_564)));
        // Passing examples (alive): sleeping, running, stopped, a name that looks like a zombie, and a line that does not parse (nothing is claimed about it).
        for state in ["S", "R", "D", "T"] {
            assert!(!parse_proc_ending(&line("codex", state, 4_194_560)), "{state}");
        }
        assert!(!parse_proc_ending(&line("x) Z", "S", 4_194_560)));
        assert!(!parse_proc_ending("4242 (codex) "));
        assert!(!parse_proc_ending(""));
    }

    #[test]
    fn the_three_readers_cut_a_name_with_spaces_and_parentheses_at_the_same_place() {
        // Passing examples: a plain name, spaces, nested parentheses, and a name that itself holds `") "`. Failing example: a cut at the first `)` or on whitespace would give another
        // start, parent or use for the last three.
        for comm in ["claude", "tmux: server", "tmux: (server)", "a) b)", "x (y) z"] {
            let stat = LINE.replace("{comm}", comm);
            assert_eq!(parse_proc_start_ticks(&stat).as_deref(), Some("987654"), "{comm}");
            assert_eq!(parse_proc_name_and_parent(&stat), (comm.to_string(), 900), "{comm}");
            let used = parse_proc_use(&stat).unwrap_or_else(|| panic!("{comm}"));
            assert_eq!((used.ticks, used.rss_pages, used.start), (16, 300, 987_654), "{comm}");
        }
    }

    #[test]
    fn a_line_that_does_not_parse_gives_nothing_from_every_reader() {
        for stat in ["", "17 S 1 17 17 0 -1", "17 (init) S 1 17 17", "17 (init)"] {
            assert_eq!(parse_proc_start_ticks(stat), None, "{stat}");
            assert_eq!(parse_proc_use(stat), None, "{stat}");
        }
        assert_eq!(parse_proc_name_and_parent(""), (String::new(), 0));
    }

    #[test]
    fn proc_start_ticks_comes_from_the_last_closing_parenthesis() {
        // The samples are real `/proc/<pid>/stat` lines cut after `starttime`. Failing examples: a line too short, and one with no comm. Passing: a plain comm, a thread that took a
        // pid over, and a comm with a space and parentheses (why the cut is at the last `") "`).
        let cases: [(&str, &str, Option<&str>); 6] = [
            (
                "a plain command",
                "1665838 (claude) S 1241405 1665838 1665838 34816 1665838 4194304 91831 0 6 0 1183 199 0 0 20 0 24 0 4234772",
                Some("4234772"),
            ),
            (
                "a thread that took the pid over",
                "1094 (tailscaled) S 1 1015 1015 0 -1 4194624 21021 13301 393 35 19148 31763 2 0 20 0 25 0 3580",
                Some("3580"),
            ),
            (
                "a comm with a space and parentheses in it",
                "4242 (tmux: (server)) S 1 4242 4242 0 -1 4194560 900 0 0 0 12 4 0 0 20 0 1 0 987654",
                Some("987654"),
            ),
            (
                "a line with too few fields",
                "17 (init) S 1 17 17 0 -1 4194560 900",
                None,
            ),
            ("a line with no comm at all", "17 S 1 17 17 0 -1", None),
            ("nothing", "", None),
        ];
        for (name, stat, expected) in cases {
            assert_eq!(parse_proc_start_ticks(stat).as_deref(), expected, "{name}");
        }
    }

    #[test]
    fn the_name_and_the_parent_are_read_from_a_stat_line() {
        // Passing: a plain name; a name with whitespace and parentheses. Failing: a line with no parent field (0), nothing at all.
        let cases = [
            ("17 (init) S 1 17 17", ("init", 1)),
            ("4242 (tmux: (server)) S 900 4242", ("tmux: (server)", 900)),
            ("17 (init) S", ("init", 0)),
            ("", ("", 0)),
        ];
        for (stat, (name, parent)) in cases {
            assert_eq!(parse_proc_name_and_parent(stat), (name.to_string(), parent), "{stat}");
        }
    }

    fn used(ticks: u64, rss_pages: u64, start: u64) -> ProcUse {
        ProcUse {
            ticks,
            rss_pages,
            start,
        }
    }

    /// A line of `/proc/<pid>/stat` as the kernel prints it: pid, (comm), then field 3 on. utime=100 stime=20 cutime=7 cstime=3 starttime=555 rss=300.
    const STAT: &str = "4242 (claude) S 1 4242 4242 34816 4242 4194560 12345 6789 0 0 100 20 7 3 20 0 11 0 555 123456789 300 18446744073709551615 1 1 0 0 0 0 0 4096 17 3 0 0 0 0 0";

    #[test]
    fn a_stat_line_gives_the_ticks_of_the_process_and_its_reaped_children_the_start_and_the_pages() {
        assert_eq!(parse_proc_use(STAT), Some(used(100 + 20 + 7 + 3, 300, 555)));
        // A name with spaces and parentheses does not shift the fields (the cut is at the last parenthesis).
        let odd = STAT.replace("(claude)", "(tmux: server) (x)");
        assert_eq!(parse_proc_use(&odd), parse_proc_use(STAT));
        // Failing examples: a line cut short, a field that is not a number, an empty text.
        assert_eq!(parse_proc_use("4242 (claude) S 1 4242"), None);
        assert_eq!(parse_proc_use(&STAT.replace(" 100 20 ", " x 20 ")), None);
        assert_eq!(parse_proc_use(""), None);
    }

    #[test]
    fn this_process_is_read_from_the_machine_where_there_is_a_proc() {
        if crate::not_run::have(
            &[("/proc", std::path::Path::new("/proc/self/stat").is_file())],
            "the reading of this process",
        ) {
            let stat = read(std::process::id()).expect("stat");
            assert!(parse_proc_start_ticks(&stat).is_some());
            assert_eq!(read(u32::MAX - 1), None);
        }
    }
}
