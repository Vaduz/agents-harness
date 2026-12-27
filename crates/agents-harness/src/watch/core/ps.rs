//! Reading the output of `ps` and of `/proc/<pid>/cmdline`, and walking the process tree they describe. Pure: running `ps` belongs to `io`.
//!
//! Its samples are kept as the tables below.

use std::collections::{BTreeMap, BTreeSet};

/// One process, with only what is needed to walk the tree and to tell which session it belongs to. `pgid` and `sid` are None where `ps` did not print them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcInfo {
    pub pid: u32,
    pub ppid: u32,
    pub command: String,
    /// The process group id.
    pub pgid: Option<u32>,
    /// The session id (what `setsid` gives a process of its own).
    pub sid: Option<u32>,
}

/// The formats of `ps -A -o` to try, widest first: (the `-o` argument, the number of optional numeric columns). `sid` tells a server's own children from a job it
/// started in a session of its own, `pgid` is the next best thing where a `ps` does not print sessions, and the three-column form is what every `ps` prints.
pub const PS_FORMATS: [(&str, usize); 3] = [
    ("pid=,ppid=,pgid=,sid=,command=", 2),
    ("pid=,ppid=,pgid=,command=", 1),
    ("pid=,ppid=,command=", 0),
];

/// Takes the leading number off `text` (after skipping spaces). Returns the number and the rest.
fn leading_number(text: &str) -> Option<(u32, &str)> {
    let text = text.trim_start();
    let end = text.find(|ch: char| !ch.is_ascii_digit()).unwrap_or(text.len());
    if end == 0 {
        return None;
    }
    let number = text[..end].parse().ok()?;
    // A number must be followed by a space (a digit run glued to letters, like `7z`, is not a column).
    let rest = &text[end..];
    rest.starts_with(char::is_whitespace).then_some((number, rest))
}

/// Parses `ps -A -o pid=,ppid=[,pgid=[,sid=]],command=`, which prints no header.
///
/// `extra` says how many of the two optional columns were asked for, because a command line is free to begin with digits (`7zip …`) and counting them would be a
/// guess. A row whose asked-for columns did not come back as numbers is skipped, like one with no pid: a guessed session id is worse than a missing row, because it
/// decides what gets stopped.
pub fn parse_ps_table(stdout: &str, extra: usize) -> Vec<ProcInfo> {
    let mut out = Vec::new();
    for line in stdout.lines() {
        let Some((pid, rest)) = leading_number(line) else {
            continue;
        };
        let Some((ppid, mut rest)) = leading_number(rest) else {
            continue;
        };
        let mut middle = Vec::new();
        let mut ok = true;
        for _ in 0..extra {
            if let Some((number, after)) = leading_number(rest) {
                middle.push(number);
                rest = after;
            } else {
                ok = false;
                break;
            }
        }
        let command = rest.trim();
        if !ok || command.is_empty() {
            continue;
        }
        out.push(ProcInfo {
            pid,
            ppid,
            command: command.to_string(),
            pgid: middle.first().copied(),
            sid: middle.get(1).copied(),
        });
    }
    out
}

/// Parses `ps -o pid=,etime= -p <pids>` into pid → seconds since it started.
///
/// `etime` is `[[dd-]hh:]mm:ss`. `etimes` (seconds) exists only in procps on Linux and not in the BSD `ps` on macOS, so `etime` is parsed by hand and works on both. An unreadable
/// row is dropped: an uptime is one decorative column.
pub fn parse_etime_table(stdout: &str) -> BTreeMap<u32, u64> {
    let mut out = BTreeMap::new();
    for line in stdout.lines() {
        let mut words = line.split_whitespace();
        let (Some(pid), Some(etime), None) = (words.next(), words.next(), words.next()) else {
            continue;
        };
        let (Ok(pid), Some(seconds)) = (pid.parse::<u32>(), etime_seconds(etime)) else {
            continue;
        };
        out.insert(pid, seconds);
    }
    out
}

fn etime_seconds(etime: &str) -> Option<u64> {
    let (days, clock) = match etime.split_once('-') {
        Some((days, clock)) => (days.parse::<u64>().ok()?, clock),
        None => (0, etime),
    };
    let parts: Vec<u64> = clock.split(':').map(|part| part.parse().ok()).collect::<Option<_>>()?;
    let (hours, minutes, seconds) = match parts[..] {
        [minutes, seconds] => (0, minutes, seconds),
        [hours, minutes, seconds] => (hours, minutes, seconds),
        _ => return None,
    };
    Some(((days * 24 + hours) * 60 + minutes) * 60 + seconds)
}

/// The argv from the bytes of `/proc/<pid>/cmdline`: NUL-terminated strings. Empty when the process has no argv (a kernel thread) or the bytes are empty.
pub fn parse_proc_cmdline(raw: &[u8]) -> Vec<String> {
    let mut parts: Vec<String> = raw
        .split(|byte| *byte == 0)
        .map(|part| String::from_utf8_lossy(part).to_string())
        .collect();
    parts.pop();
    parts
}

/// A pid and its ancestors up to the root, starting with the pid itself. A `seen` set guards against a cycle: `ppid` comes from a snapshot that can be inconsistent when
/// processes exit between rows.
pub fn ancestor_chain(procs: &[ProcInfo], pid: u32) -> Vec<u32> {
    let parents: BTreeMap<u32, u32> = procs.iter().map(|proc| (proc.pid, proc.ppid)).collect();
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    let mut current = Some(pid);
    while let Some(at) = current {
        if at == 0 || !seen.insert(at) {
            break;
        }
        out.push(at);
        current = parents.get(&at).copied();
    }
    out
}

/// A pid and everything below it, parents before their children. The pid itself is always first, even when the snapshot knows nothing about it: a `ps` that could not be
/// read must not turn stopping one process into stopping none.
pub fn process_tree(procs: &[ProcInfo], pid: u32) -> Vec<u32> {
    let mut children: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for proc in procs {
        children.entry(proc.ppid).or_default().push(proc.pid);
    }
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    let mut queue = std::collections::VecDeque::from([pid]);
    while let Some(current) = queue.pop_front() {
        if current == 0 || !seen.insert(current) {
            continue;
        }
        out.push(current);
        queue.extend(children.get(&current).into_iter().flatten().copied());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proc(pid: u32, ppid: u32) -> ProcInfo {
        ProcInfo {
            pid,
            ppid,
            command: "x".to_string(),
            pgid: None,
            sid: None,
        }
    }

    #[test]
    fn the_argv_is_read_from_the_cmdline_bytes() {
        assert_eq!(parse_proc_cmdline(b"/bin/sh\0-c\0x y\0"), ["/bin/sh", "-c", "x y"]);
        assert!(parse_proc_cmdline(b"").is_empty());
    }

    #[test]
    fn a_ps_table_is_read_with_the_columns_that_were_asked_for() {
        let five = [
            "   1665838 1241405 1665838 1665838 node /home/user/.local/bin/claude",
            "   1665900 1665838 1665900 1665838 sh -c bun run dev",
            "   1665901 1665900 1665901 1665901 bun run write-article",
        ]
        .join("\n");
        let rows = parse_ps_table(&five, 2);
        assert_eq!(rows.len(), 3);
        assert_eq!(
            rows[0],
            ProcInfo {
                pid: 1_665_838,
                ppid: 1_241_405,
                command: "node /home/user/.local/bin/claude".to_string(),
                pgid: Some(1_665_838),
                sid: Some(1_665_838),
            }
        );
        assert_eq!((rows[1].pgid, rows[1].sid), (Some(1_665_900), Some(1_665_838)));
        let group = parse_ps_table("  42 1 42 bun run dev", 1);
        assert_eq!(
            group,
            [ProcInfo {
                pid: 42,
                ppid: 1,
                command: "bun run dev".to_string(),
                pgid: Some(42),
                sid: None
            }]
        );
        let plain = parse_ps_table("  42 1 bun run dev", 0);
        assert_eq!(
            (plain[0].command.as_str(), plain[0].pgid, plain[0].sid),
            ("bun run dev", None, None)
        );
    }

    #[test]
    fn a_leading_number_in_the_command_is_not_a_column() {
        // Why the column count is passed rather than counted: `7z` must not be read as a session id.
        let rows = parse_ps_table("  42 1 7z a archive.7z big.log", 0);
        assert_eq!(rows[0].command, "7z a archive.7z big.log");
        // The same line asked with a column: the first word `7z` is glued to a letter, so the row is skipped, not guessed.
        assert!(parse_ps_table("  42 1 7z a archive.7z big.log", 1).is_empty());
    }

    #[test]
    fn a_line_that_is_not_a_process_row_is_skipped() {
        // Failing examples: an error line, a session column that is not a number, and a row with no command. Passing: the real row after the error line.
        let rows = parse_ps_table("ps: illegal option\n  42 1 42 42 bun run dev", 2);
        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0].pid, rows[0].sid), (42, Some(42)));
        assert!(parse_ps_table("  42 1 42 ? bun run dev", 2).is_empty());
        assert!(parse_ps_table("  42 1", 0).is_empty());
    }

    #[test]
    fn etime_is_read_by_hand_in_every_shape() {
        let table = "  10 32:14\n  11 01:02:03\n  12 3-04:05:06\n  13 garbage\n  14 5\n  15 1-02:03\n";
        let out = parse_etime_table(table);
        assert_eq!(out.get(&10), Some(&(32 * 60 + 14)));
        assert_eq!(out.get(&11), Some(&(3600 + 2 * 60 + 3)));
        assert_eq!(out.get(&12), Some(&((3 * 24 + 4) * 3600 + 5 * 60 + 6)));
        // Failing examples: an unreadable word and a bare number. Passing: days with no hours.
        assert!(!out.contains_key(&13) && !out.contains_key(&14));
        assert_eq!(out.get(&15), Some(&((24 * 60 + 2) * 60 + 3)));
    }

    #[test]
    fn the_ancestors_are_walked_to_the_root_and_a_cycle_ends() {
        let tree = [proc(1, 0), proc(100, 1), proc(200, 100), proc(300, 200)];
        assert_eq!(ancestor_chain(&tree, 300), [300, 200, 100, 1]);
        assert_eq!(ancestor_chain(&tree, 999), [999]);
        assert_eq!(ancestor_chain(&[proc(10, 11), proc(11, 10)], 10), [10, 11]);
        assert_eq!(ancestor_chain(&[proc(7, 7)], 7), [7]);
        assert!(ancestor_chain(&tree, 0).is_empty());
    }

    #[test]
    fn the_process_tree_is_a_pid_and_everything_below_it() {
        let tree = [
            proc(1, 0),
            proc(100, 1),
            proc(200, 100),
            proc(300, 200),
            proc(301, 200),
            proc(400, 300),
            proc(900, 1),
        ];
        assert_eq!(process_tree(&tree, 200), [200, 300, 301, 400]);
        assert_eq!(process_tree(&tree, 400), [400]);
        assert_eq!(process_tree(&tree, 900), [900]);
        // Failing examples: a `ps` that could not be read must not turn one stop into none, a cycle must not hang, and pid 0 is not a process.
        assert_eq!(process_tree(&[], 200), [200]);
        assert_eq!(process_tree(&[proc(10, 11), proc(11, 10)], 10), [10, 11]);
        assert_eq!(process_tree(&[proc(7, 7)], 7), [7]);
        assert!(process_tree(&tree, 0).is_empty());
    }
}
