//! Which OS process is an agent (`claude` or `codex`), and how to walk to one: the names, how a process is told to be one (its name or the first word of its argv), the first one found
//! walking up the parents, the shallowest one below a shell, whether a process is below another, and when a process started. It only reads `/proc` (through `watch::io::processes`) and answers about processes;
//! what a restart, a pane or a command does with the agent is the reader's own (→ docs/decisions/architecture.md#エージェントのプロセスと-tmux-の部品は-crate-直下に置く).

use std::collections::BTreeMap;

use crate::watch::io::processes::{proc_cmdline, proc_name_and_parent, proc_start_ticks, proc_table};

/// Agents that can be restarted (process names).
pub const AGENTS: &[&str] = &["claude", "codex"];

/// Python's `pathlib.PurePath(path).name` (the last part. `.` and empty parts are not counted).
pub fn base_name(path: &str) -> &str {
    path.split('/')
        .rfind(|part| !part.is_empty() && *part != ".")
        .unwrap_or("")
}

/// If the process name or the first name of argv is one of the agents, that name.
pub fn agent_of(name: &str, argv: &[String]) -> Option<&'static str> {
    let head = argv.first().map_or("", |arg| base_name(arg));
    AGENTS.iter().copied().find(|agent| name == *agent || head == *agent)
}

/// The (pid, name) of the first agent (claude or codex) found by walking up the parents from `start`. None if there is none.
pub fn find_agent(start: i64) -> Option<(i64, &'static str)> {
    let mut pid = start;
    while pid > 1 {
        let (name, parent) = proc_name_and_parent(u32::try_from(pid).ok()?)?;
        if let Some(agent) = agent_of(&name, &proc_cmdline(pid as u32)) {
            return Some((pid, agent));
        }
        pid = i64::from(parent);
    }
    None
}

unsafe extern "C" {
    fn sysconf(name: i32) -> i64;
    fn getppid() -> i32;
}

/// The pid of the parent process.
pub fn parent_pid() -> i64 {
    // SAFETY: getppid takes no arguments and does not fail.
    i64::from(unsafe { getppid() })
}

/// `_SC_CLK_TCK` (linux).
const SC_CLK_TCK: i32 = 2;

/// The time a process started, in clock seconds since boot (starttime in `/proc/<pid>/stat` ÷ CLK_TCK). It is not converted to wall-clock time.
///
/// On WSL2, the conversion to wall-clock time (current time − `/proc/uptime` + starttime) drifts with time (measured on 2026-09-28:
/// 1 hour 26 minutes in 2 days; → docs/decisions/restart.md#restart-の名乗りは時計の誤差を見込んだウィンドウで比べる). The starttime itself agrees with CLOCK_BOOTTIME at the time of launch, within the 10 ms tick.
pub fn process_started_boot(pid: i64) -> Option<f64> {
    let ticks: f64 = proc_start_ticks(u32::try_from(pid).ok()?)?.parse().ok()?;
    clock_ticks_per_second().map(|per_second| ticks / per_second)
}

/// `CLK_TCK`, the number of ticks per second that `starttime` in `/proc/<pid>/stat` counts in.
pub fn clock_ticks_per_second() -> Option<f64> {
    // SAFETY: sysconf reads only the value of its argument.
    let per_second = unsafe { sysconf(SC_CLK_TCK) };
    (per_second > 0).then_some(per_second as f64)
}

/// The /proc processes' pid → (name, parent pid) (read by `processes::proc_table`).
pub(crate) fn process_table() -> BTreeMap<i64, (String, i64)> {
    proc_table()
        .into_iter()
        .map(|(pid, (name, parent))| (i64::from(pid), (name, i64::from(parent))))
        .collect()
}

/// The (pid, name) of the shallowest agent (claude or codex) among the descendants of the pane's shell. Descendants of an agent are not counted.
pub(crate) fn pane_agents(shell: i64, table: &BTreeMap<i64, (String, i64)>) -> Vec<(i64, &'static str)> {
    let mut children: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
    for (pid, (_name, parent)) in table {
        children.entry(*parent).or_default().push(*pid);
    }
    let mut found = Vec::new();
    let mut level = vec![shell];
    while !level.is_empty() && found.is_empty() {
        let mut next = Vec::new();
        for pid in &level {
            for child in children.get(pid).into_iter().flatten() {
                match agent_of(&table[child].0, &proc_cmdline(*child as u32)) {
                    Some(agent) => found.push((*child, agent)),
                    None => next.push(*child),
                }
            }
        }
        level = next;
    }
    found
}

/// Whether `pid` is a descendant of `ancestor` (`ancestor` itself is not included).
pub(crate) fn descends(pid: i64, ancestor: i64) -> bool {
    let mut current = pid;
    while current > 1 {
        let Some((_, parent)) = u32::try_from(current).ok().and_then(proc_name_and_parent) else {
            return false;
        };
        current = i64::from(parent);
        if current == ancestor {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descends_follows_parents() {
        // Itself is a descendant of the parent, and the parent is not a descendant of itself. Ancestors of pid 1 are not walked.
        let me = i64::from(std::process::id());
        let parent = parent_pid();
        assert!(descends(me, parent));
        assert!(!descends(parent, me));
        assert!(!descends(1, me));
    }

    /// A process table from (pid, name, parent pid). The pids are far above what the machine allocates, so the cmdline read for
    /// them is empty and only the process name decides.
    fn table_of(rows: &[(i64, &str, i64)]) -> BTreeMap<i64, (String, i64)> {
        rows.iter()
            .map(|(pid, name, parent)| (*pid + BASE, (name.to_string(), *parent + BASE)))
            .collect()
    }

    const BASE: i64 = 3_900_000_000;

    #[test]
    fn the_agent_of_a_pane_is_the_shallowest_one_below_its_shell() {
        // Passing example: one agent below the shell, found through a layer that is not an agent (a wrapper).
        let table = table_of(&[(11, "sh", 10), (12, "claude", 11), (20, "claude", 99)]);
        assert_eq!(pane_agents(10 + BASE, &table), vec![(12 + BASE, "claude")]);
        // The descendants of an agent are not counted (a claude that started another claude or a codex), so it stays one.
        let table = table_of(&[
            (11, "claude", 10),
            (12, "node", 11),
            (13, "codex", 12),
            (14, "claude", 11),
        ]);
        assert_eq!(pane_agents(10 + BASE, &table), vec![(11 + BASE, "claude")]);
        // An agent below the shallowest layer is not looked for once a shallower one is found.
        let table = table_of(&[(11, "sh", 10), (12, "codex", 10), (13, "claude", 11)]);
        assert_eq!(pane_agents(10 + BASE, &table), vec![(12 + BASE, "codex")]);
        // Failing examples: two agents on the same layer are both returned (the caller refuses when there is not exactly one), and
        // a pane with no agent below its shell returns none, however many processes there are elsewhere.
        let table = table_of(&[(11, "claude", 10), (12, "codex", 10)]);
        assert_eq!(
            pane_agents(10 + BASE, &table),
            vec![(11 + BASE, "claude"), (12 + BASE, "codex")]
        );
        let table = table_of(&[(11, "sh", 10), (12, "vim", 11), (20, "claude", 1)]);
        assert!(pane_agents(10 + BASE, &table).is_empty());
        assert!(pane_agents(10 + BASE, &BTreeMap::new()).is_empty());
    }

    #[test]
    fn started_boot_matches_boot_clock() {
        // starttime agrees with the clock since boot at the time of launch, within the tick (10 ms).
        for _ in 0..5 {
            let before = crate::clock::boot_now();
            let mut child = std::process::Command::new("sleep").arg("0.2").spawn().unwrap();
            let after = crate::clock::boot_now();
            let started = process_started_boot(i64::from(child.id()));
            let _ = child.wait();
            let started = started.expect("cannot read the start time");
            assert!(
                before - 0.05 <= started && started <= after + 0.05,
                "starttime differs from the since-boot clock at launch time: {started} (before {before:.3}, after {after:.3})"
            );
        }
        assert_eq!(
            find_agent(1),
            None,
            "found an agent although no ancestor is claude (pid 1)"
        );
        assert_eq!(base_name("/usr/bin/claude"), "claude");
        assert_eq!(base_name("claude"), "claude");
        assert_eq!(base_name("a/b/"), "b");
    }
}
