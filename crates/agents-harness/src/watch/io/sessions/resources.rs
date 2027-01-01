//! Reading the CPU and the memory the sessions and the machine use, from `/proc` (→ docs/decisions/architecture.md#watch-はマシンの資源とセッションごとの-cpuメモリの使用量を出す).
//!
//! It reads `/proc/<pid>/stat` only for the processes below the sessions (the tree of the `ps` table the sessions reader already holds), not for every process on the machine, and `/proc/stat`, `/proc/meminfo` and `/proc/loadavg`
//! once. It sends nothing and writes nothing. With no `/proc` (macOS) there is nothing to read, and the result is None: the section is not drawn.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::CString;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::procstat::{self, ProcUse, parse_proc_use};
use crate::watch::core::ps::ProcInfo;
use crate::watch::core::sessions::resources::{
    CpuTimes, DiskUse, MachineUse, ResourceSnapshot, Total, machine_cpu_percent, members_of, parse_cpu_times,
    parse_loadavg, parse_meminfo, session_use, total_of,
};

/// The unit of the kernel's clock ticks (`CLK_TCK`, 100 on every Linux in use), and the size of a page. They come from the OS and not from a constant, so a kernel built otherwise is read right.
fn system_units() -> (u64, u64) {
    // SAFETY: sysconf only reads a system constant and touches no memory.
    let ticks = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
    // SAFETY: as above.
    let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    (
        u64::try_from(ticks).ok().filter(|ticks| *ticks > 0).unwrap_or(100),
        u64::try_from(page).ok().filter(|page| *page > 0).unwrap_or(4096),
    )
}

/// The reader of the resources, with what the last look held (the sums per session and the machine's ticks) so that the next look can take the difference.
pub struct ResourceReader {
    ticks_per_second: u64,
    page_bytes: u64,
    before: BTreeMap<u32, Total>,
    cpu_before: Option<CpuTimes>,
    /// When the last look read `/proc`, by a monotonic clock. The wall clock the caller holds is taken before the sessions' transcripts are read, which can take hundreds of milliseconds the first time, so it is not the time between two reads of `/proc`.
    at: Option<Instant>,
    /// Where the free space is read: the directory the watch was started in, which is the clone. One file system only; a `TMPDIR` or a state directory on another one is not looked at.
    disk_path: Option<PathBuf>,
}

impl Default for ResourceReader {
    fn default() -> Self {
        Self::new()
    }
}

impl ResourceReader {
    pub fn new() -> ResourceReader {
        let (ticks_per_second, page_bytes) = system_units();
        ResourceReader {
            ticks_per_second,
            page_bytes,
            before: BTreeMap::new(),
            cpu_before: None,
            at: None,
            disk_path: std::env::current_dir().ok(),
        }
    }

    /// The same reader that reads the space of the file system `path` is on (the tests give one; the watch uses the directory it runs in).
    #[cfg(test)]
    pub fn with_disk_path(mut self, path: &Path) -> ResourceReader {
        self.disk_path = Some(path.to_path_buf());
        self
    }

    /// One look: the use of each session in `roots` (the processes of the rows the sessions reader found, with their descendants in `procs`) and of the machine. None where there is no `/proc`.
    /// The time between two looks is measured here, when `/proc` is read.
    pub fn sample(&mut self, procs: &[ProcInfo], roots: &BTreeSet<u32>) -> Option<ResourceSnapshot> {
        if !Path::new("/proc/self/stat").is_file() {
            return None;
        }
        let started = Instant::now();
        let elapsed_ms = self.at.map_or(0, |at| {
            i64::try_from(started.duration_since(at).as_millis()).unwrap_or(i64::MAX)
        });
        let members = members_of(procs, roots);
        let mut totals = BTreeMap::new();
        let mut sessions = BTreeMap::new();
        for (root, pids) in &members {
            let read: BTreeMap<u32, ProcUse> = pids
                .iter()
                .filter_map(|pid| {
                    let used = parse_proc_use(&procstat::read(pid)?)?;
                    Some((*pid, used))
                })
                .collect();
            let total = total_of(pids, &read);
            sessions.insert(
                *root,
                session_use(
                    self.before.get(root),
                    &total,
                    elapsed_ms,
                    self.ticks_per_second,
                    self.page_bytes,
                ),
            );
            totals.insert(*root, total);
        }
        let times = fs::read_to_string("/proc/stat")
            .ok()
            .and_then(|text| parse_cpu_times(&text));
        let disk = self.disk_path.as_deref().and_then(disk_use);
        let machine = machine_use(times, self.cpu_before, disk);
        self.before = totals;
        self.cpu_before = times;
        self.at = Some(started);
        Some(ResourceSnapshot { machine, sessions })
    }
}

/// The machine's use from this look's `/proc/stat` and the last one's. None when the memory cannot be read: a machine row without its memory has nothing to say that `top` says better.
fn machine_use(times: Option<CpuTimes>, before: Option<CpuTimes>, disk: Option<DiskUse>) -> Option<MachineUse> {
    let times = times?;
    let (memory_total, memory_available) = parse_meminfo(&fs::read_to_string("/proc/meminfo").ok()?)?;
    let load = fs::read_to_string("/proc/loadavg")
        .ok()
        .and_then(|text| parse_loadavg(&text))
        .unwrap_or([0.0; 3]);
    Some(MachineUse {
        cpu_percent: machine_cpu_percent(before, times),
        cores: times.cores,
        load,
        memory_total,
        memory_available,
        disk,
    })
}

/// The space of the file system `path` is on, by `statvfs`. The free space is `f_bavail` × `f_frsize`, what `df` calls Avail and a program that is not root can use (`f_bfree` also counts what is kept for root); the whole is `f_blocks` × `f_frsize`.
/// None when `statvfs` fails, or the file system reports no size (a size of 0 has no share to say).
pub fn disk_use(path: &Path) -> Option<DiskUse> {
    let path = CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut found = std::mem::MaybeUninit::<libc::statvfs>::zeroed();
    // SAFETY: `path` is a NUL-terminated string that lives through the call, and `found` is a writable `statvfs` that the call fills in.
    if unsafe { libc::statvfs(path.as_ptr(), found.as_mut_ptr()) } != 0 {
        return None;
    }
    // SAFETY: `statvfs` returned 0, so it has filled `found` in (and it was zeroed before anyway).
    let found = unsafe { found.assume_init() };
    // The widths of these fields differ between the systems (32 bits for the block counts on macOS), so they are taken as `u64` by a cast that is not a conversion on Linux.
    #[allow(clippy::unnecessary_cast, clippy::cast_lossless)]
    let (unit, free, blocks) = (found.f_frsize as u64, found.f_bavail as u64, found.f_blocks as u64);
    let total = blocks.checked_mul(unit).filter(|total| *total > 0)?;
    Some(DiskUse {
        free: free.checked_mul(unit)?.min(total),
        total,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};

    /// Kills the process group when dropped, so that a failed assertion does not leave the busy loop running.
    struct Group(i32);

    impl Drop for Group {
        fn drop(&mut self) {
            // SAFETY: kill only sends SIGKILL to the process group this test started.
            unsafe {
                libc::kill(-self.0, libc::SIGKILL);
            }
        }
    }

    fn proc(pid: u32, ppid: u32) -> ProcInfo {
        ProcInfo {
            pid,
            ppid,
            command: String::new(),
            pgid: None,
            sid: None,
        }
    }

    /// The space is read from the path given, and a path that cannot be read gives no disk and leaves the machine's other parts (the pair: a path that exists, and one that does not).
    #[test]
    fn the_disk_is_read_from_the_given_path_and_only_the_disk_goes_where_it_cannot_be_read() {
        if !Path::new("/proc/self/stat").is_file() {
            crate::not_run::tool("/proc", "the use of resources");
            return;
        }
        let here = std::env::temp_dir();
        let space = disk_use(&here).expect("statvfs of the temporary directory");
        assert!(space.total > 0 && space.free <= space.total, "{space:?}");
        assert_eq!(disk_use(Path::new("/no/such/place/for/statvfs")), None);
        let roots = BTreeSet::new();
        let read = |reader: &mut ResourceReader| reader.sample(&[], &roots).expect("proc").machine.expect("machine");
        let mut found = ResourceReader::new().with_disk_path(&here);
        assert!(read(&mut found).disk.is_some());
        let mut missing = ResourceReader::new().with_disk_path(Path::new("/no/such/place/for/statvfs"));
        let machine = read(&mut missing);
        assert!(
            machine.disk.is_none() && machine.cores >= 1 && machine.memory_total > 0,
            "{machine:?}"
        );
    }

    /// Only where a `/proc` exists. A shell is the session's root and burns a core in a child for a while; the second look finds it in the root's use, and the first look has no CPU.
    #[test]
    fn a_child_burning_a_core_shows_in_the_use_of_the_process_it_runs_under_and_not_in_another() {
        if !Path::new("/proc/self/stat").is_file() {
            crate::not_run::tool("/proc", "the use of resources");
            return;
        }
        // The shell leads a process group of its own, so that the whole group can be killed at the end: killing the shell alone leaves the busy loop it started running on its own.
        let mut shell = Command::new("sh")
            .args(["-c", "(while :; do :; done) & wait"])
            .stdout(Stdio::null())
            .process_group(0)
            .spawn()
            .expect("sh");
        let root = shell.id();
        let group = Group(i32::try_from(root).expect("pid"));
        let table = crate::watch::io::processes::PsReader::new().snapshot().procs;
        // Another root that burns nothing: a `sleep`.
        let idle = Command::new("sleep")
            .arg("5")
            .stdout(Stdio::null())
            .spawn()
            .expect("sleep");
        let table: Vec<ProcInfo> = table.into_iter().chain([proc(idle.id(), 1)]).collect();
        let roots = BTreeSet::from([root, idle.id()]);
        let mut reader = ResourceReader::new();
        let first = reader.sample(&table, &roots).expect("proc");
        assert_eq!(first.sessions[&root].cpu_percent, None);
        assert!(first.sessions[&root].processes >= 1);
        // On a loaded machine (a load average above the cores) the busy loop gets a fraction of a core, so a fixed floor of 40% fails there. What must hold is smaller and does not depend on the load: the
        // process that runs the loop shows some CPU, and the one that sleeps shows none. So look again, a moment apart, until a look shows that (for up to `EVENT_LIMIT`), and take the last look.
        let mut last = None;
        let until = std::time::Instant::now() + crate::test_support::EVENT_LIMIT;
        while std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(500));
            let table = crate::watch::io::processes::PsReader::new().snapshot().procs;
            let table: Vec<ProcInfo> = table.into_iter().chain([proc(idle.id(), 1)]).collect();
            let look = reader.sample(&table, &roots).expect("proc");
            let busy = look.sessions[&root].cpu_percent.expect("cpu");
            let quiet = look.sessions[&idle.id()].cpu_percent.expect("cpu");
            let seen = busy >= 2.0 && quiet < busy / 2.0;
            last = Some((look, busy, quiet));
            if seen {
                break;
            }
        }
        let (second, busy, quiet) = last.expect("a look");
        assert!(busy >= 2.0, "{busy}");
        assert!(quiet < busy / 2.0, "{quiet} against {busy}");
        assert!(second.sessions[&root].processes >= 2, "the shell and its burner");
        let machine = second.machine.expect("machine");
        assert!(machine.cores >= 1 && machine.memory_total > machine.memory_available);
        drop(group);
        let _ = shell.wait();
        let mut idle = idle;
        let _ = idle.kill();
        let _ = idle.wait();
    }

    #[test]
    fn a_pid_that_cannot_be_read_is_a_session_with_no_processes_and_no_cpu() {
        if !Path::new("/proc/self/stat").is_file() {
            crate::not_run::tool("/proc", "the use of resources");
            return;
        }
        let gone = u32::MAX - 1;
        let mut reader = ResourceReader::new();
        let roots = BTreeSet::from([gone]);
        reader.sample(&[], &roots).expect("proc");
        let second = reader.sample(&[], &roots).expect("proc");
        assert_eq!(second.sessions[&gone].processes, 0);
        assert_eq!(second.sessions[&gone].cpu_percent, None);
    }
}
