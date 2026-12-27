//! Which of a server's descendants may be stopped with it. Pure.
//!
//! Stopping a server means stopping the process tree it built, because a dev server that forks a compiler leaves the port held if the child outlives it. But a tree is not the same thing as
//! a server's own work: a job the server *started* (spawned with `setsid`, a task the user asked it to run) is a descendant by parentage and nothing else, and SIGTERM to it throws away
//! however long it has been running.
//!
//! **The discriminator is the session id, not the parent.** `setsid` gives the child a session of its own that its own children inherit; an ordinary child shares the server's session
//! however deep it sits. So the tree is collected first and then narrowed to the server's own session. Where `ps` prints no session the process group says almost the same thing, and
//! where it prints neither the whole tree is stopped, which is what this did before, and holding the port is the worse failure of the two.
//!
//! Named after what it answers, not where it is called: the npm script server and the detached server both ask it, and a typed kill of a *task* deliberately does not.

use std::collections::{BTreeMap, BTreeSet};

use super::ps::{ProcInfo, process_tree};

/// A process being left running, for the event log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeftBehind {
    pub pid: u32,
    pub command: String,
}

/// Which column the sessions were read from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    Sid,
    Pgid,
}

/// The decision: what to stop, what is left, and what it was read from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KillSet {
    /// The pids to signal, the server's own first.
    pub pids: Vec<u32>,
    /// The **roots** of the subtrees left alone: the ones whose parent is being stopped. Their own children are left too, and naming each of them would bury the one line that matters.
    pub leaving: Vec<LeftBehind>,
    /// Which column the sessions were read from, or None when neither was there and the whole tree is being stopped. The caller warns on None.
    pub by: Option<By>,
}

/// The server's session, and which column it came from.
fn session_of(server: Option<&ProcInfo>) -> Option<(u32, By)> {
    let server = server?;
    if let Some(sid) = server.sid {
        return Some((sid, By::Sid));
    }
    server.pgid.map(|pgid| (pgid, By::Pgid))
}

/// The pids to stop along with `pid`, and the ones deliberately left running.
///
/// **A process whose own session cannot be read is stopped.** Not knowing is not proof that it is somebody else's: a descendant left behind by mistake goes on holding the port, which is the
/// failure this whole path exists to prevent. Only a session that is demonstrably different is spared.
pub fn server_kill_set(procs: &[ProcInfo], pid: u32) -> KillSet {
    let tree = process_tree(procs, pid);
    let by_pid: BTreeMap<u32, &ProcInfo> = procs.iter().map(|proc| (proc.pid, proc)).collect();
    let Some((key, by)) = session_of(by_pid.get(&pid).copied()) else {
        return KillSet {
            pids: tree,
            leaving: Vec::new(),
            by: None,
        };
    };
    let mut pids = Vec::new();
    let mut dropped = BTreeSet::new();
    for member in &tree {
        let own = by_pid.get(member).and_then(|proc| match by {
            By::Sid => proc.sid,
            By::Pgid => proc.pgid,
        });
        // The server itself is stopped whatever its row says, and so is anything the snapshot has nothing to say about.
        if *member == pid || own.is_none() || own == Some(key) {
            pids.push(*member);
        } else {
            dropped.insert(*member);
        }
    }
    let kept: BTreeSet<u32> = pids.iter().copied().collect();
    KillSet {
        leaving: roots(&tree, &dropped, &kept, &by_pid),
        pids,
        by: Some(by),
    }
}

/// The tops of the left-behind subtrees, in tree order. Only the top of each: its children are left with it, and one line per descendant would bury the one the reader needs.
fn roots(
    tree: &[u32],
    dropped: &BTreeSet<u32>,
    kept: &BTreeSet<u32>,
    by_pid: &BTreeMap<u32, &ProcInfo>,
) -> Vec<LeftBehind> {
    tree.iter()
        .filter_map(|member| {
            let row = by_pid.get(member)?;
            (dropped.contains(member) && kept.contains(&row.ppid)).then(|| LeftBehind {
                pid: *member,
                command: row.command.clone(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A shorthand row: pid, ppid, sid (also used as the group), and what it is.
    fn row(pid: u32, ppid: u32, sid: Option<u32>, command: &str) -> ProcInfo {
        ProcInfo {
            pid,
            ppid,
            command: command.to_string(),
            pgid: sid,
            sid,
        }
    }

    fn left(pid: u32, command: &str) -> LeftBehind {
        LeftBehind {
            pid,
            command: command.to_string(),
        }
    }

    #[test]
    fn the_kill_set_of_every_shape_of_tree() {
        struct Case {
            name: &'static str,
            procs: Vec<ProcInfo>,
            pid: u32,
            pids: Vec<u32>,
            leaving: Vec<LeftBehind>,
            by: Option<By>,
        }
        let cases = vec![
            Case {
                name: "a plain tree, all in the server session",
                procs: vec![
                    row(100, 1, Some(100), "bun run dev"),
                    row(101, 100, Some(100), "next-server"),
                    row(102, 101, Some(100), "esbuild --service"),
                    row(200, 1, Some(200), "somebody else"),
                ],
                pid: 100,
                pids: vec![100, 101, 102],
                leaving: vec![],
                by: Some(By::Sid),
            },
            Case {
                // The row this exists for: a job the server started in a session of its own, six minutes into an LLM call, and its own child.
                name: "a detached job and its child are left running",
                procs: vec![
                    row(100, 1, Some(100), "bun run dev"),
                    row(101, 100, Some(100), "next-server"),
                    row(300, 100, Some(300), "bun run write-article"),
                    row(301, 300, Some(300), "claude -p write"),
                ],
                pid: 100,
                pids: vec![100, 101],
                leaving: vec![left(300, "bun run write-article")],
                by: Some(By::Sid),
            },
            Case {
                name: "only the top of a left-behind subtree is named",
                procs: vec![
                    row(100, 1, Some(100), "bun run dev"),
                    row(300, 100, Some(300), "bun run write-article"),
                    row(301, 300, Some(300), "claude -p write"),
                    row(302, 301, Some(300), "node fetch"),
                ],
                pid: 100,
                pids: vec![100],
                leaving: vec![left(300, "bun run write-article")],
                by: Some(By::Sid),
            },
            Case {
                name: "two separate detached jobs are two lines",
                procs: vec![
                    row(100, 1, Some(100), "bun run dev"),
                    row(300, 100, Some(300), "bun run write-article"),
                    row(400, 100, Some(400), "bun run build-index"),
                ],
                pid: 100,
                pids: vec![100],
                leaving: vec![left(300, "bun run write-article"), left(400, "bun run build-index")],
                by: Some(By::Sid),
            },
            Case {
                name: "a ps without sid falls back to the process group",
                procs: vec![
                    ProcInfo {
                        pid: 100,
                        ppid: 1,
                        command: "bun run dev".to_string(),
                        pgid: Some(100),
                        sid: None,
                    },
                    ProcInfo {
                        pid: 101,
                        ppid: 100,
                        command: "next-server".to_string(),
                        pgid: Some(100),
                        sid: None,
                    },
                    ProcInfo {
                        pid: 300,
                        ppid: 100,
                        command: "bun run write-article".to_string(),
                        pgid: Some(300),
                        sid: None,
                    },
                ],
                pid: 100,
                pids: vec![100, 101],
                leaving: vec![left(300, "bun run write-article")],
                by: Some(By::Pgid),
            },
            Case {
                name: "a ps with neither stops the whole tree, as it did before",
                procs: vec![
                    row(100, 1, None, "bun run dev"),
                    row(101, 100, None, "next-server"),
                    row(300, 100, None, "bun run write-article"),
                ],
                pid: 100,
                pids: vec![100, 101, 300],
                leaving: vec![],
                by: None,
            },
            Case {
                name: "a server the snapshot does not know stops whatever tree there is",
                procs: vec![row(200, 1, Some(200), "somebody else")],
                pid: 100,
                pids: vec![100],
                leaving: vec![],
                by: None,
            },
            Case {
                // Not knowing is not proof that it is somebody else's, and a descendant left behind by mistake goes on holding the port.
                name: "a descendant with no session of its own is stopped",
                procs: vec![
                    row(100, 1, Some(100), "bun run dev"),
                    row(101, 100, None, "next-server"),
                ],
                pid: 100,
                pids: vec![100, 101],
                leaving: vec![],
                by: Some(By::Sid),
            },
            Case {
                // A server started under `setsid` is its own session leader; everything it forks is in it.
                name: "a server that is its own session leader keeps its children",
                procs: vec![
                    row(100, 1, Some(100), "next-watch server"),
                    row(101, 100, Some(100), "next dev"),
                    row(102, 101, Some(100), "swc"),
                ],
                pid: 100,
                pids: vec![100, 101, 102],
                leaving: vec![],
                by: Some(By::Sid),
            },
            Case {
                name: "the server stopped is stopped whatever its own row says about another session",
                procs: vec![
                    row(100, 1, Some(7), "bun run dev"),
                    row(101, 100, Some(7), "next-server"),
                    row(300, 100, Some(300), "job"),
                ],
                pid: 100,
                pids: vec![100, 101],
                leaving: vec![left(300, "job")],
                by: Some(By::Sid),
            },
        ];
        for case in cases {
            assert_eq!(
                server_kill_set(&case.procs, case.pid),
                KillSet {
                    pids: case.pids,
                    leaving: case.leaving,
                    by: case.by
                },
                "{}",
                case.name
            );
        }
    }
}
