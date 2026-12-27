//! What each session and the machine use of the CPU and the memory: the sums and the differences between two looks. Pure: the caller reads `/proc` and passes in what it held (→ docs/decisions/architecture.md#watch-はマシンの資源とセッションごとの-cpuメモリの使用量を出す).
//!
//! A session's use is that of its process and every process below it (the shell a tool runs in, `cargo`, `rustc`, a dev server). The CPU is the difference of the sum of `utime + stime + cutime + cstime` over those
//! processes between two looks, divided by the time between them. `cutime` and `cstime` are what the process's reaped children used, so a child that started and ended between two looks (a `rustc` under `cargo test`) is
//! in the sum of the parent that waited for it, where a sum of live processes alone would miss it. 100% is one core, as `top` shows it.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::procstat::ProcUse;
use crate::watch::core::ps::ProcInfo;

/// For each session root, the pids of the processes that count for it: the root and everything below it, **except** what lies below another session. A nested session (an agent started by an agent) is a
/// root of its own and is not counted twice. Processes under no root are in no list: they count only in the machine's total. A pid `ps` did not list is not found, so it is not here.
pub fn members_of(procs: &[ProcInfo], roots: &BTreeSet<u32>) -> BTreeMap<u32, Vec<u32>> {
    let mut children: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for proc in procs {
        children.entry(proc.ppid).or_default().push(proc.pid);
    }
    let mut out = BTreeMap::new();
    for root in roots {
        let mut members = Vec::new();
        let mut seen = BTreeSet::new();
        let mut queue = VecDeque::from([*root]);
        while let Some(current) = queue.pop_front() {
            if current == 0 || !seen.insert(current) {
                continue;
            }
            // A root other than the first belongs to its own list.
            if current != *root && roots.contains(&current) {
                continue;
            }
            members.push(current);
            queue.extend(children.get(&current).into_iter().flatten().copied());
        }
        out.insert(*root, members);
    }
    out
}

/// The sums over one session's processes at one look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Total {
    pub ticks: u64,
    pub rss_pages: u64,
    /// How many of the processes were read. A process that ended before its file was read is not.
    pub processes: u32,
    /// `starttime` of the root, None when the root itself could not be read.
    pub root_start: Option<u64>,
}

/// The sum over `members` (the root first) of what was read. A process that could not be read (gone, or another user's) is left out and counts for nothing, which is not the same as using nothing: the count says how many were read.
pub fn total_of(members: &[u32], read: &BTreeMap<u32, ProcUse>) -> Total {
    let mut total = Total {
        ticks: 0,
        rss_pages: 0,
        processes: 0,
        root_start: members.first().and_then(|root| read.get(root)).map(|used| used.start),
    };
    for used in members.iter().filter_map(|pid| read.get(pid)) {
        total.ticks = total.ticks.saturating_add(used.ticks);
        total.rss_pages = total.rss_pages.saturating_add(used.rss_pages);
        total.processes += 1;
    }
    total
}

/// The CPU use of a session between two looks, in percent of one core, or None when there is nothing to compare: no earlier look, a root that was reused (`starttime` differs), a root that cannot be read, or no time passed.
/// A sum that went down (a process left the session's tree with its time: a daemon whose parent ended, or a child reaped by something outside) is 0 and not negative: the use of the processes that stayed is unknown, and a
/// negative use is not a thing.
pub fn cpu_percent(before: Option<&Total>, after: &Total, elapsed_ms: i64, ticks_per_second: u64) -> Option<f64> {
    let before = before?;
    if elapsed_ms <= 0 || ticks_per_second == 0 {
        return None;
    }
    let (earlier, later) = (before.root_start?, after.root_start?);
    if earlier != later {
        return None;
    }
    let used = after.ticks.saturating_sub(before.ticks);
    Some(used as f64 * 100.0 * 1000.0 / (ticks_per_second as f64 * elapsed_ms as f64))
}

/// One session's use, as it is drawn and printed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SessionUse {
    /// Percent of one core (100 is one core, 250 is two and a half). None until a second look.
    pub cpu_percent: Option<f64>,
    /// The resident set of the session's processes, in bytes. Shared pages are counted once for each process that maps them, so the sum is an upper bound.
    pub rss_bytes: u64,
    /// How many processes were read (the agent and what runs below it).
    pub processes: u32,
}

/// The use of a session from two looks.
pub fn session_use(
    before: Option<&Total>,
    after: &Total,
    elapsed_ms: i64,
    ticks_per_second: u64,
    page_bytes: u64,
) -> SessionUse {
    SessionUse {
        cpu_percent: cpu_percent(before, after, elapsed_ms, ticks_per_second),
        rss_bytes: after.rss_pages.saturating_mul(page_bytes),
        processes: after.processes,
    }
}

/// The space of one file system: what a program that is not root can still use, and the whole size, in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiskUse {
    pub free: u64,
    pub total: u64,
}

impl DiskUse {
    /// The line, in percent of the whole: a free space under it is low.
    pub const LOW_PERCENT: u64 = 10;

    /// Whether the free space is under a tenth of the whole: the line to turn the machine row yellow, which is the CPU's and the memory's 90% turned over, and the one the watch tells the Organizer at. A relative line, so that a small disk and a large one
    /// are alike.
    pub fn is_low(self) -> bool {
        u128::from(self.free) * 100 < u128::from(self.total) * u128::from(Self::LOW_PERCENT)
    }

    /// The free space as a percentage of the whole.
    pub fn free_percent(self) -> f64 {
        self.free as f64 * 100.0 / self.total as f64
    }
}

/// The machine's use: the CPU over all cores since the last look, the load, the memory, and the space of the file system the watch runs in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MachineUse {
    /// Percent of all cores together (100 is every core busy). None until a second look.
    pub cpu_percent: Option<f64>,
    pub cores: u32,
    /// The load averages over 1, 5 and 15 minutes.
    pub load: [f64; 3],
    pub memory_total: u64,
    pub memory_available: u64,
    /// None where the file system could not be read, or reports no size: the other parts are drawn without it.
    pub disk: Option<DiskUse>,
}

/// The first line of `/proc/stat` and the number of cores: (the ticks that were busy, the ticks in all) and how many `cpuN` lines there are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CpuTimes {
    pub busy: u64,
    pub all: u64,
    pub cores: u32,
}

/// `/proc/stat`: the aggregate `cpu` line gives the times (user, nice, system, idle, iowait, irq, softirq, steal), of which `idle` and `iowait` are not busy; the `cpuN` lines give the number of cores. `guest` and `guest_nice` are
/// inside `user` and `nice` already, so they are not added again. None when there is no `cpu` line with the first four numbers.
pub fn parse_cpu_times(stat: &str) -> Option<CpuTimes> {
    let mut aggregate = None;
    let mut cores = 0;
    for line in stat.lines() {
        let mut words = line.split_whitespace();
        match words.next() {
            Some("cpu") => {
                let numbers: Vec<u64> = words.take(8).map_while(|word| word.parse().ok()).collect();
                if numbers.len() >= 4 {
                    aggregate = Some(numbers);
                }
            }
            Some(name)
                if name
                    .strip_prefix("cpu")
                    .is_some_and(|rest| rest.bytes().all(|b| b.is_ascii_digit())) =>
            {
                cores += 1;
            }
            _ => {}
        }
    }
    let numbers = aggregate?;
    let all: u64 = numbers.iter().sum();
    let idle = numbers[3] + numbers.get(4).copied().unwrap_or(0);
    Some(CpuTimes {
        busy: all.saturating_sub(idle),
        all,
        cores,
    })
}

/// The machine's CPU use between two looks, in percent of all cores, or None with nothing to compare (no earlier look, or no tick passed).
pub fn machine_cpu_percent(before: Option<CpuTimes>, after: CpuTimes) -> Option<f64> {
    let before = before?;
    let all = after.all.checked_sub(before.all).filter(|all| *all > 0)?;
    let busy = after.busy.saturating_sub(before.busy).min(all);
    Some(busy as f64 * 100.0 / all as f64)
}

/// `MemTotal` and `MemAvailable` of `/proc/meminfo`, in bytes (the file says kB, which is 1024 bytes). `MemAvailable` is what can be given to a program without swapping, which is the number to watch; free memory alone
/// counts the page cache as used. None when either is missing (a kernel before 3.14 has no `MemAvailable`).
pub fn parse_meminfo(text: &str) -> Option<(u64, u64)> {
    let kilobytes = |key: &str| -> Option<u64> {
        let line = text.lines().find(|line| line.starts_with(key))?;
        line[key.len()..]
            .trim()
            .trim_end_matches("kB")
            .trim()
            .parse::<u64>()
            .ok()
    };
    Some((
        kilobytes("MemTotal:")?.checked_mul(1024)?,
        kilobytes("MemAvailable:")?.checked_mul(1024)?,
    ))
}

/// The three load averages at the head of `/proc/loadavg`. None when they do not parse.
pub fn parse_loadavg(text: &str) -> Option<[f64; 3]> {
    let mut words = text.split_whitespace();
    let mut load = [0.0; 3];
    for slot in &mut load {
        *slot = words.next()?.parse().ok()?;
    }
    Some(load)
}

/// Everything one look at the resources found: the machine and each session by pid (the key of the session rows).
#[derive(Clone, Debug, PartialEq)]
pub struct ResourceSnapshot {
    pub machine: Option<MachineUse>,
    pub sessions: BTreeMap<u32, SessionUse>,
}

fn number(value: Option<f64>) -> serde_json::Value {
    // One decimal is the least that tells 0.4 from 0 and is not noise; a value that is not finite becomes null.
    value
        .filter(|value| value.is_finite())
        .map_or(serde_json::Value::Null, |value| {
            serde_json::json!((value * 10.0).round() / 10.0)
        })
}

impl SessionUse {
    pub fn to_json(self) -> serde_json::Value {
        serde_json::json!({
            "cpuPercent": number(self.cpu_percent),
            "rssBytes": self.rss_bytes,
            "processes": self.processes,
        })
    }
}

impl MachineUse {
    pub fn to_json(self) -> serde_json::Value {
        serde_json::json!({
            "cpuPercent": number(self.cpu_percent),
            "cores": self.cores,
            "load": self.load,
            "memoryTotalBytes": self.memory_total,
            "memoryAvailableBytes": self.memory_available,
            "diskFreeBytes": self.disk.map(|disk| disk.free),
            "diskTotalBytes": self.disk.map(|disk| disk.total),
        })
    }
}

impl ResourceSnapshot {
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "machine": self.machine.map(MachineUse::to_json),
            "sessions": self.sessions.iter().map(|(pid, used)| (pid.to_string(), (*used).to_json())).collect::<serde_json::Map<_, _>>(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proc(pid: u32, ppid: u32) -> ProcInfo {
        ProcInfo {
            pid,
            ppid,
            command: String::new(),
            pgid: None,
            sid: None,
        }
    }

    fn roots(pids: &[u32]) -> BTreeSet<u32> {
        pids.iter().copied().collect()
    }

    fn used(ticks: u64, rss_pages: u64, start: u64) -> ProcUse {
        ProcUse {
            ticks,
            rss_pages,
            start,
        }
    }

    #[test]
    fn the_members_of_a_session_are_its_process_and_everything_below_and_nothing_else() {
        // 10 is a session with a shell 11, which runs cargo 12, which runs rustc 13 and 14. 20 is another session. 30 belongs to no session.
        let procs = [
            proc(1, 0),
            proc(10, 1),
            proc(11, 10),
            proc(12, 11),
            proc(13, 12),
            proc(14, 12),
            proc(20, 1),
            proc(30, 1),
        ];
        let members = members_of(&procs, &roots(&[10, 20]));
        assert_eq!(members[&10], [10, 11, 12, 13, 14]);
        assert_eq!(members[&20], [20]);
        // A process of no session is in no list.
        assert!(members.values().flatten().all(|pid| *pid != 30 && *pid != 1));
    }

    #[test]
    fn a_session_started_by_a_session_is_counted_once_for_the_nearest_one() {
        // 10 starts a shell 11 which starts the session 40, which starts a build 41. The build is 40's; 10 keeps the shell.
        let procs = [proc(10, 1), proc(11, 10), proc(40, 11), proc(41, 40)];
        let members = members_of(&procs, &roots(&[10, 40]));
        assert_eq!(members[&10], [10, 11]);
        assert_eq!(members[&40], [40, 41]);
    }

    #[test]
    fn a_cycle_in_an_inconsistent_snapshot_ends_and_a_root_ps_did_not_list_is_its_own_list() {
        // pid 5 and 6 point at each other (rows read at different moments); the walk ends. A root that `ps` did not list still has its own entry, so it can be read from /proc.
        let procs = [proc(5, 6), proc(6, 5)];
        let members = members_of(&procs, &roots(&[5, 99]));
        assert_eq!(members[&5], [5, 6]);
        assert_eq!(members[&99], [99]);
    }

    #[test]
    fn the_total_adds_what_was_read_and_leaves_out_what_could_not_be_read() {
        let read = BTreeMap::from([(10, used(100, 50, 7)), (11, used(30, 20, 8)), (13, used(5, 1, 9))]);
        // 12 ended before its file was read.
        let total = total_of(&[10, 11, 12, 13], &read);
        assert_eq!(
            total,
            Total {
                ticks: 135,
                rss_pages: 71,
                processes: 3,
                root_start: Some(7)
            }
        );
        // The root itself unreadable: no start, and the rest still counts.
        let total = total_of(&[99, 11], &read);
        assert_eq!((total.root_start, total.processes, total.ticks), (None, 1, 30));
    }

    #[test]
    fn the_cpu_is_the_ticks_used_between_two_looks_over_the_time_and_100_is_one_core() {
        let total = |ticks, start| Total {
            ticks,
            rss_pages: 0,
            processes: 1,
            root_start: Some(start),
        };
        // 100 ticks per second: 250 ticks in 1 second is 2.5 cores, 25 ticks in 500 ms is half a core.
        assert_eq!(
            cpu_percent(Some(&total(1000, 1)), &total(1250, 1), 1000, 100),
            Some(250.0)
        );
        assert_eq!(
            cpu_percent(Some(&total(1000, 1)), &total(1025, 1), 500, 100),
            Some(50.0)
        );
        assert_eq!(
            cpu_percent(Some(&total(1000, 1)), &total(1000, 1), 1000, 100),
            Some(0.0)
        );
        // A sum that went down (a daemon left the tree with its time) is 0, not negative.
        assert_eq!(cpu_percent(Some(&total(1000, 1)), &total(900, 1), 1000, 100), Some(0.0));
        // Nothing to compare: the first look, a reused root (the start differs), a root that cannot be read, no time passed.
        assert_eq!(cpu_percent(None, &total(1250, 1), 1000, 100), None);
        assert_eq!(cpu_percent(Some(&total(1000, 1)), &total(1250, 2), 1000, 100), None);
        let unread = Total {
            root_start: None,
            ..total(1250, 1)
        };
        assert_eq!(cpu_percent(Some(&total(1000, 1)), &unread, 1000, 100), None);
        assert_eq!(cpu_percent(Some(&unread), &total(1250, 1), 1000, 100), None);
        assert_eq!(cpu_percent(Some(&total(1000, 1)), &total(1250, 1), 0, 100), None);
        assert_eq!(cpu_percent(Some(&total(1000, 1)), &total(1250, 1), 1000, 0), None);
    }

    #[test]
    fn a_child_that_started_and_ended_between_two_looks_is_in_the_sum_through_its_parent() {
        // The shell 11 is alive at both looks. A rustc 13 (80 ticks) ran and ended in between; the shell waited for it, so its `cutime` went up by 80. Summing only the live processes would see 0.
        let before = total_of(
            &[10, 11],
            &BTreeMap::from([(10, used(500, 1, 7)), (11, used(10, 1, 8))]),
        );
        let after = total_of(
            &[10, 11],
            &BTreeMap::from([(10, used(500, 1, 7)), (11, used(10 + 80, 1, 8))]),
        );
        assert_eq!(cpu_percent(Some(&before), &after, 1000, 100), Some(80.0));
        // A child that was alive at the first look (50 ticks) and ended before the second is in the sum at the first, and in its parent's `cutime` at the second with its 80 in all: only the 30 it added between is the use.
        let before = total_of(
            &[10, 11, 13],
            &BTreeMap::from([(10, used(500, 1, 7)), (11, used(10, 1, 8)), (13, used(50, 1, 9))]),
        );
        let after = total_of(
            &[10, 11],
            &BTreeMap::from([(10, used(500, 1, 7)), (11, used(10 + 80, 1, 8))]),
        );
        assert_eq!(cpu_percent(Some(&before), &after, 1000, 100), Some(30.0));
    }

    #[test]
    fn the_session_use_has_the_memory_in_bytes_and_no_cpu_before_a_second_look() {
        let total = Total {
            ticks: 10,
            rss_pages: 250,
            processes: 4,
            root_start: Some(1),
        };
        let first = session_use(None, &total, 1000, 100, 4096);
        assert_eq!(
            first,
            SessionUse {
                cpu_percent: None,
                rss_bytes: 250 * 4096,
                processes: 4
            }
        );
    }

    #[test]
    fn the_machine_cpu_is_the_busy_share_of_the_ticks_between_two_looks() {
        let text = |user: u64, idle: u64, iowait: u64| {
            format!(
                "cpu  {user} 0 0 {idle} {iowait} 0 0 0 0 0\ncpu0 1 0 0 1 0 0 0 0 0 0\ncpu1 1 0 0 1 0 0 0 0 0 0\ncpu2 0 0 0 0 0 0 0 0 0 0\nintr 5\nctxt 5\n"
            )
        };
        let before = parse_cpu_times(&text(100, 800, 100)).unwrap();
        assert_eq!((before.busy, before.all, before.cores), (100, 1000, 3));
        // 300 busy ticks and 100 idle (of which 20 waiting for the disk, which is not busy) between the looks.
        let after = parse_cpu_times(&text(400, 880, 120)).unwrap();
        assert_eq!(machine_cpu_percent(Some(before), after), Some(75.0));
        // Nothing to compare, and the same look twice.
        assert_eq!(machine_cpu_percent(None, after), None);
        assert_eq!(machine_cpu_percent(Some(after), after), None);
        // Failing examples: no cpu line, a cpu line with fewer than four numbers.
        assert_eq!(parse_cpu_times("intr 5\n"), None);
        assert_eq!(parse_cpu_times("cpu  1 2 3\n"), None);
    }

    #[test]
    fn the_memory_is_read_in_bytes_and_a_missing_available_is_not_guessed() {
        let meminfo =
            "MemTotal:       65536000 kB\nMemFree:         1000 kB\nMemAvailable:   32768000 kB\nBuffers: 1 kB\n";
        assert_eq!(parse_meminfo(meminfo), Some((65_536_000 * 1024, 32_768_000 * 1024)));
        assert_eq!(parse_meminfo("MemTotal: 1 kB\nMemFree: 1 kB\n"), None);
        assert_eq!(parse_meminfo(""), None);
    }

    #[test]
    fn the_load_is_the_first_three_numbers() {
        assert_eq!(parse_loadavg("0.52 1.25 2.50 3/1000 12345\n"), Some([0.52, 1.25, 2.5]));
        assert_eq!(parse_loadavg("0.52 1.25"), None);
        assert_eq!(parse_loadavg("a b c"), None);
    }
}
