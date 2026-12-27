//! Which processes hold a TCP port open for listening. Linux only: it reads `/proc/net/tcp`, `/proc/net/tcp6` and `/proc/<pid>/fd`, and returns nothing elsewhere.
//!
//! **This is evidence, not a decision.** A pid found here says only that the process holds the port; whether it is the server of a repository is the caller's question
//! (`crates/agents-harness/src/watch/io/detached_server.rs`). Another user's process cannot be matched to its socket (its `fd` is unreadable), so it is not found, which is the safe direction.

use std::collections::BTreeSet;
use std::fs;

/// The socket inodes in a `/proc/net/tcp` table that are in LISTEN state on `port`.
pub fn listening_inodes(table: &str, port: u16) -> Vec<u64> {
    table
        .lines()
        .skip(1)
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            // fields: sl local_address rem_address st tx_queue:rx_queue tr:tm->when retrnsmt uid timeout inode
            if fields.len() < 10 || fields[3] != "0A" {
                return None;
            }
            let local_port = u16::from_str_radix(fields[1].rsplit_once(':')?.1, 16).ok()?;
            if local_port != port {
                return None;
            }
            fields[9].parse::<u64>().ok().filter(|inode| *inode != 0)
        })
        .collect()
}

/// The inodes of the sockets in LISTEN state on `port`, ascending. A read of two small tables, cheap enough to ask every second.
pub fn listening_socket_inodes(port: u16) -> Vec<u64> {
    let inodes: BTreeSet<u64> = ["/proc/net/tcp", "/proc/net/tcp6"]
        .iter()
        .filter_map(|path| fs::read_to_string(path).ok())
        .flat_map(|table| listening_inodes(&table, port))
        .collect();
    inodes.into_iter().collect()
}

/// The pids (of this user) that hold one of `inodes`, ascending. **This walks every `/proc/<pid>/fd`**, the expensive part: ask it only when the inodes are new.
pub fn pids_holding(inodes: &[u64]) -> Vec<u32> {
    if inodes.is_empty() {
        return Vec::new();
    }
    let wanted: BTreeSet<u64> = inodes.iter().copied().collect();
    let Ok(entries) = fs::read_dir("/proc") else {
        return Vec::new();
    };
    let mut pids: Vec<u32> = entries
        .flatten()
        .filter_map(|entry| entry.file_name().to_string_lossy().parse::<u32>().ok())
        .filter(|pid| holds_any(*pid, &wanted))
        .collect();
    pids.sort_unstable();
    pids
}

/// Whether one process still holds one of `inodes`: a walk of that process's own descriptors only.
pub fn still_holds(pid: u32, inodes: &[u64]) -> bool {
    holds_any(pid, &inodes.iter().copied().collect())
}

fn holds_any(pid: u32, inodes: &BTreeSet<u64>) -> bool {
    let Ok(fds) = fs::read_dir(format!("/proc/{pid}/fd")) else {
        return false;
    };
    fds.flatten().any(|fd| {
        fs::read_link(fd.path())
            .ok()
            .and_then(|target| {
                target
                    .to_string_lossy()
                    .strip_prefix("socket:[")?
                    .strip_suffix(']')?
                    .parse::<u64>()
                    .ok()
            })
            .is_some_and(|inode| inodes.contains(&inode))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n\
   0: 0100007F:10E1 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 55555 1 0000000000000000 100 0 0 10 0\n\
   1: 0100007F:10E1 0100007F:9999 01 00000000:00000000 00:00000000 00000000  1000        0 66666 1 0000000000000000 100 0 0 10 0\n\
   2: 0100007F:0BB8 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 77777 1 0000000000000000 100 0 0 10 0\n";

    #[test]
    fn only_a_listening_socket_on_the_port_is_found() {
        assert_eq!(
            listening_inodes(TABLE, 4321),
            vec![55555],
            "0x10E1 is 4321; the established one is not listening"
        );
        assert_eq!(listening_inodes(TABLE, 3000), vec![77777]);
        assert!(listening_inodes(TABLE, 8080).is_empty());
        assert!(listening_inodes("", 4321).is_empty());
    }

    // Measures the walk. Run by hand: `cargo test -p agents-harness listeners::tests::cost_of_the_walk -- --ignored --nocapture`; the descriptor count is `ls /proc/*/fd 2>/dev/null | wc -l`.
    #[test]
    #[ignore = "measures the cost of a walk of /proc; run by hand"]
    fn cost_of_the_walk() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().unwrap().port();
        let inodes = listening_socket_inodes(port);
        let started = std::time::Instant::now();
        let found = pids_holding(&inodes);
        let walk = started.elapsed();
        let started = std::time::Instant::now();
        let still = still_holds(std::process::id(), &inodes);
        let one = started.elapsed();
        let started = std::time::Instant::now();
        let _ = listening_socket_inodes(port);
        let tables = started.elapsed();
        eprintln!(
            "walk of every process: {walk:?} (found {found:?}); one process: {one:?} ({still}); tables: {tables:?}"
        );
    }

    #[test]
    fn a_real_listener_is_found_by_its_pid() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().unwrap().port();
        assert!(pids_holding(&listening_socket_inodes(port)).contains(&std::process::id()));
        drop(listener);
        assert!(!pids_holding(&listening_socket_inodes(port)).contains(&std::process::id()));
    }
}
