//! Reading `ss -x` and the descriptors of a few processes: which process is at the other end of a process's unix socket. Pure: running `ss` and reading `/proc` belong to `io`.
//!
//! `/proc/net/unix` lists a socket's inode but not its peer's, so it cannot answer this. `ss -x` (sock_diag) prints, for each socket, its own inode and the inode of its peer, and answers at once; the part that is
//! slow is `-p`, which makes the kernel count the descriptors of every process (0.9 s here, and several seconds when run side by side or under load). So the holders are read from `/proc/<pid>/fd` of the
//! pids asked about only (`socket:[inode]`), and the two are joined on the inode: pid → the pids at the other end. The answer is the one `ss -xp` gave, for those pids. **Linux only**: elsewhere there
//! is no `ss` or no `/proc`, and the caller carries on without links.

use std::collections::{BTreeMap, BTreeSet};

/// For each pid, the pids at the other end of its unix sockets.
pub type UnixPeers = BTreeMap<u32, BTreeSet<u32>>;

/// For each socket inode, the pids that hold it (a socket inherited through a fork is held by several).
pub type SocketHolders = BTreeMap<u64, BTreeSet<u32>>;

/// One line of `ss -x`: the inode of a socket and the inode of its peer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnixLink {
    pub inode: u64,
    pub peer: u64,
}

/// Reads `ss -x`. The columns are `Netid State Recv-Q Send-Q Local-Address Local-Inode Peer-Address Peer-Inode`; they are read from the right, because a local address that is a path may contain spaces. The header,
/// a line with too few columns, and a line whose inodes are not numbers are skipped.
pub fn parse_ss_links(stdout: &str) -> Vec<UnixLink> {
    let mut links = Vec::new();
    for line in stdout.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        if words.len() < 8 {
            continue;
        }
        if let (Ok(inode), Ok(peer)) = (
            words[words.len() - 3].parse::<u64>(),
            words[words.len() - 1].parse::<u64>(),
        ) {
            links.push(UnixLink { inode, peer });
        }
    }
    links
}

/// The inode of a socket from the target of `/proc/<pid>/fd/<n>` (`socket:[12345]`). None for anything else (a file, a pipe, an anonymous inode).
pub fn socket_inode(target: &str) -> Option<u64> {
    target.strip_prefix("socket:[")?.strip_suffix(']')?.parse().ok()
}

/// Joins the two sides of each connection: pid → the pids that hold the peer socket. A process is never its own peer here (a pair made and held by one process says nothing about another).
pub fn peer_pids(links: &[UnixLink], holders: &SocketHolders) -> UnixPeers {
    let mut peers = UnixPeers::new();
    for link in links {
        let (Some(mine), Some(others)) = (holders.get(&link.inode), holders.get(&link.peer)) else {
            continue;
        };
        for pid in mine {
            for other in others.iter().filter(|other| *other != pid) {
                peers.entry(*pid).or_default().insert(*other);
            }
        }
    }
    peers
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Real lines of `ss -x` (iproute2 6.1.0, 2026-10-16) with a terminal `codex` (3516759) connected to its `codex app-server` (3518985): the terminal's end is `40633017`, and the app-server's accepted
    /// end is `40622771` (it carries the listening path as its local address). The remaining lines are what sits around them: a pair the terminal made for itself, and a pair inside the app-server.
    const SAMPLE: &str = r"Netid State Recv-Q Send-Q                                                                                    Local Address:Port    Peer Address:Port
u_str ESTAB 0      0                                                                                            * 40646725            * 40646724
u_str ESTAB 0      0                                                                                            * 40631521            * 40631522
u_str ESTAB 0      0                                                                                            * 40631522            * 40631521
u_str ESTAB 0      0                                                                                            * 40633017            * 40622771
u_str ESTAB 0      0      /tmp/codex-daemon-1000/2114381f5d75b817d73b1a0d7f8b8cb114f93900b82d6d2e446d65ae1e4cce50 40622771            * 40633017
u_str ESTAB 0      0                                                                                            * 40646724            * 40646725
";

    /// Who holds each inode of `SAMPLE` (what `/proc/<pid>/fd` says for the two pids): the terminal holds its own pair and its end of the connection, the app-server its own pair and the accepted end.
    fn sample_holders() -> SocketHolders {
        let terminal = 3_516_759;
        let server = 3_518_985;
        [
            (40_646_725, terminal),
            (40_646_724, terminal),
            (40_631_521, server),
            (40_631_522, server),
            (40_633_017, terminal),
            (40_622_771, server),
        ]
        .into_iter()
        .map(|(inode, pid)| (inode, BTreeSet::from([pid])))
        .collect()
    }

    #[test]
    fn a_terminal_and_the_app_server_it_is_connected_to_find_each_other() {
        let links = parse_ss_links(SAMPLE);
        assert_eq!(links.len(), 6, "the header is not a link");
        assert_eq!(
            links[3],
            UnixLink {
                inode: 40_633_017,
                peer: 40_622_771
            }
        );
        assert_eq!(
            links[4],
            UnixLink {
                inode: 40_622_771,
                peer: 40_633_017
            },
            "a local address that is a path is read from the right"
        );
        let peers = peer_pids(&links, &sample_holders());
        // Passing: each end finds the other. Failing: the pairs a process holds both ends of say nothing about another process, so neither gains a peer from them.
        assert_eq!(peers.get(&3_516_759), Some(&BTreeSet::from([3_518_985])));
        assert_eq!(peers.get(&3_518_985), Some(&BTreeSet::from([3_516_759])));
        assert_eq!(peers.len(), 2);
    }

    #[test]
    fn a_socket_held_by_several_processes_gives_each_of_them_the_peer_and_the_peer_all_of_them() {
        // A descriptor inherited through a fork is held by two pids (1 and 2), and the other end by a third (3).
        let links = [UnixLink { inode: 100, peer: 200 }, UnixLink { inode: 200, peer: 100 }];
        let holders: SocketHolders = [(100, BTreeSet::from([1, 2])), (200, BTreeSet::from([3]))].into();
        let peers = peer_pids(&links, &holders);
        assert_eq!(peers.get(&1), Some(&BTreeSet::from([3])));
        assert_eq!(peers.get(&2), Some(&BTreeSet::from([3])));
        assert_eq!(peers.get(&3), Some(&BTreeSet::from([1, 2])));
    }

    #[test]
    fn lines_that_cannot_be_read_are_skipped_not_guessed() {
        let cases: [(&str, &str, usize); 6] = [
            (
                "the header",
                "Netid State Recv-Q Send-Q Local Address:Port Peer Address:Port",
                0,
            ),
            ("an inode that is not a number", "u_str ESTAB 0 0 * x * 101", 0),
            ("too few columns", "u_str ESTAB 101", 0),
            ("a socket line", "u_str ESTAB 0 0 * 100 * 101", 1),
            (
                "a local path with a space in it",
                "u_str ESTAB 0 0 /run/my dir/sock 100 * 101",
                1,
            ),
            ("a listening socket (no peer)", "u_str LISTEN 0 4096 /run/x 100 * 0", 1),
        ];
        for (name, line, expected) in cases {
            assert_eq!(parse_ss_links(line).len(), expected, "{name}");
        }
        assert_eq!(parse_ss_links(""), Vec::new());
    }

    #[test]
    fn a_connection_to_a_process_that_is_not_asked_about_gives_no_peer() {
        // Failing example: the peer's inode is held by a process that was not in the pids asked about (or could not be read), so there is nobody to name.
        let holders: SocketHolders = [(100, BTreeSet::from([1]))].into();
        assert!(peer_pids(&[UnixLink { inode: 100, peer: 999 }], &holders).is_empty());
    }

    #[test]
    fn only_the_target_of_a_socket_descriptor_gives_an_inode() {
        for (target, inode) in [
            ("socket:[40633017]", Some(40_633_017)),
            ("socket:[0]", Some(0)),
            ("pipe:[123]", None),
            ("anon_inode:[eventpoll]", None),
            ("socket:[x]", None),
            ("socket:[12", None),
            ("/dev/null", None),
            ("", None),
        ] {
            assert_eq!(socket_inode(target), inode, "{target:?}");
        }
    }
}
