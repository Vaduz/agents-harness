//! Talking to tmux for the Worker manager, and finding the Worker panes of a session.
//!
//! A pane is a Worker pane if it carries the pane option `@agents-harness-worker` (set by `workers add` and by `start`), whether or not an agent runs in it (an agent that ended leaves
//! its pane with a shell, which still counts), or, for panes that the layout of tmuxp opened without the option, if an agent runs below the pane's shell and its cwd is a clone
//! `<name><number>` next to the Organizer's clone. A pane with no option and no agent is never counted, wherever its shell is: it is a shell that a person opened
//! (→ docs/decisions/restart.md#worker-の数は設定の最小と最大の範囲で-harness-workers-が足し引きする).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::agent_process::{pane_agents, process_table};
use crate::pane_listing;
use crate::process::tmux::{COMMAND_SECONDS, Tmux};
use crate::watch::io::processes::proc_cwd;
use crate::worker_clone::{clone_number, clone_path};

/// The pane option that marks a Worker pane with its clone number.
pub use crate::pane_listing::WORKER_OPTION as OPTION;

/// The tmux of the Worker manager: the server selected by `socket` (the `-L` / `-S` arguments of the launcher's passthrough; empty means the server `TMUX` names or the default socket names).
pub fn tmux(socket: Vec<String>) -> Tmux {
    Tmux::new(COMMAND_SECONDS).with_server_args(socket)
}

/// A Worker pane: the clone number, the pane and its window, the agent below its shell (pid and name, if one runs), and the clone.
#[derive(Debug, Clone)]
pub struct WorkerPane {
    pub number: u32,
    pub pane: String,
    pub window_id: String,
    pub window_name: String,
    pub agent: Option<(i64, &'static str)>,
    pub clone: PathBuf,
}

/// The clone number and the clone of a pane, or None if the pane is not a Worker pane. `working` is where the pane works (the agent's cwd if one runs, otherwise the shell's path),
/// `has_agent` is whether an agent runs below its shell, and `marked` is the value of the pane option (empty if the pane has none).
///
/// `other_repo` is whether `working` is inside a repository that is neither the Organizer's clone nor one of its Worker clones. A mark does not name a clone of another repository: such a pane
/// belongs to another session's repository, so it is not counted. A mark with no known place (a shell that moved to `/tmp`, an agent that ended) still names the clone by its number.
fn worker_clone(
    working: &Path,
    has_agent: bool,
    marked: &str,
    parent: &Path,
    name: &str,
    other_repo: bool,
) -> Option<(u32, PathBuf)> {
    let from_dir = clone_number(working, parent, name);
    match marked.parse::<u32>().ok().filter(|number| *number >= 1) {
        Some(_) if from_dir.is_none() && other_repo => None,
        Some(number) => from_dir.or_else(|| Some((number, clone_path(parent, name, number)))),
        None if has_agent => from_dir,
        None => None,
    }
}

/// Whether `working` is inside a git work tree (a `.git` in it or above it) other than the Organizer's clone `organizer`. The Worker clones are told apart by the caller through `clone_number`.
fn in_other_repo(working: &Path, organizer: &Path) -> bool {
    if working.starts_with(organizer) {
        return false;
    }
    working.ancestors().any(|dir| dir.join(".git").exists())
}

/// One pane of a `list-panes` listing, as tmux says it: the pane and its window, the pid of its shell (None if tmux printed something else), where the shell is, and the value of the pane option (empty if none).
#[derive(Debug, Clone)]
pub struct PaneRow {
    pub pane: String,
    pub window_id: String,
    pub window_name: String,
    pub shell: Option<i64>,
    pub path: String,
    pub marked: String,
}

/// The panes of the session `session` (a tmux session id or name), in the order tmux lists them. This reads the line with `pane_listing::parse`, the one reading of a `list-panes` line: every reader of a session's panes (`workers`, `restart --worker`,
/// `stop`, `start`) goes through it, so none of them reads the line another way.
pub fn list_panes(tmux: &Tmux, session: &str) -> Result<Vec<PaneRow>, String> {
    let listing = tmux.out(&["list-panes", "-s", "-t", session, "-F", &pane_listing::format()])?;
    Ok(pane_listing::parse(&listing)
        .into_iter()
        .map(|row| PaneRow {
            pane: row.pane,
            window_id: row.window_id,
            window_name: row.window_name,
            shell: row.pid,
            path: row.path,
            marked: row.marked,
        })
        .collect())
}

/// The Worker panes among `rows` (the panes of a session, see `list_panes`), in their order. `parent` and `name` are where the Organizer's clone is and its directory name, and `table` is the process table
/// (`process_table`) the agents below the shells are found in. This is the one rule for "the pane of Worker N": `workers`, `restart --worker` and `stop` all go through it.
pub fn workers_in(
    rows: &[PaneRow],
    parent: &Path,
    name: &str,
    table: &BTreeMap<i64, (String, i64)>,
) -> Vec<WorkerPane> {
    let parent = std::fs::canonicalize(parent).unwrap_or_else(|_| parent.to_path_buf());
    let mut out = Vec::new();
    for row in rows {
        let agent = row.shell.and_then(|shell| pane_agents(shell, table).into_iter().next());
        let working = agent
            .and_then(|(pid, _)| u32::try_from(pid).ok().and_then(proc_cwd))
            .unwrap_or_else(|| PathBuf::from(&row.path));
        let working = std::fs::canonicalize(&working).unwrap_or(working);
        let other_repo = in_other_repo(&working, &parent.join(name));
        let Some((number, clone)) = worker_clone(&working, agent.is_some(), &row.marked, &parent, name, other_repo)
        else {
            continue;
        };
        out.push(WorkerPane {
            number,
            pane: row.pane.clone(),
            window_id: row.window_id.clone(),
            window_name: row.window_name.clone(),
            agent,
            clone,
        });
    }
    out
}

/// The Worker panes of the session `session` (a tmux session id or name), in the order tmux lists them: `workers_in` of `list_panes`.
pub fn find_workers(tmux: &Tmux, session: &str, parent: &Path, name: &str) -> Result<Vec<WorkerPane>, String> {
    Ok(workers_in(&list_panes(tmux, session)?, parent, name, &process_table()))
}

/// The names of the windows of the session.
pub fn window_names(tmux: &Tmux, session: &str) -> Result<Vec<String>, String> {
    let listing = tmux.out(&["list-windows", "-t", session, "-F", "#{window_name}"])?;
    Ok(listing.lines().map(ToString::to_string).collect())
}

/// The `-L <name>` and `-S <path>` arguments (with their values) among the arguments given to the launcher for tmuxp. They select the tmux server, so the Workers the launcher adds
/// must go to the same one.
pub fn socket_args(passthrough: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut index = 0;
    while index < passthrough.len() {
        let arg = &passthrough[index];
        if (arg == "-L" || arg == "-S") && index + 1 < passthrough.len() {
            out.push(arg.clone());
            out.push(passthrough[index + 1].clone());
            index += 2;
        } else {
            index += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::strings;

    #[test]
    fn a_pane_is_a_worker_pane_by_its_mark_or_by_an_agent_working_in_a_worker_clone() {
        type Row = (&'static str, bool, &'static str, Option<(u32, &'static str)>);
        let parent = Path::new("/home/me/Code");
        // (where the pane works, whether an agent runs in it, the value of the pane option, expected number and clone)
        let rows: &[Row] = &[
            // Passing examples: an agent of a pane that has no option (a layout of before the option) is counted by its cwd.
            ("/home/me/Code/repo2", true, "", Some((2, "/home/me/Code/repo2"))),
            ("/home/me/Code/repo3/src", true, "", Some((3, "/home/me/Code/repo3"))),
            // A marked pane is counted with or without an agent, which is what lets a pane whose agent ended be reduced.
            ("/home/me/Code/repo2", false, "2", Some((2, "/home/me/Code/repo2"))),
            ("/home/me/Code/repo2", true, "2", Some((2, "/home/me/Code/repo2"))),
            // The mark names the clone when the shell has moved elsewhere.
            ("/tmp", false, "4", Some((4, "/home/me/Code/repo4"))),
            // Failing examples: a shell that a person opened, with no option and no agent, wherever it is.
            ("/home/me/Code/repo2", false, "", None),
            ("/home/me/Code/repo2/src", false, "", None),
            ("/home/me/Code/repo", false, "", None),
            // An agent outside the Worker clones (the Organizer's own agent) and an option that is not a number.
            ("/home/me/Code/repo", true, "", None),
            ("/home/me/Code/repo2", false, "x", None),
            ("/home/me/Code/repo2", false, "0", None),
        ];
        for (working, has_agent, marked, want) in rows {
            let got = worker_clone(Path::new(working), *has_agent, marked, parent, "repo", false);
            let want = want.map(|(number, clone)| (number, PathBuf::from(clone)));
            assert_eq!(got, want, "{working} {has_agent} {marked:?}");
        }
    }

    #[test]
    fn a_marked_pane_working_in_another_repository_is_not_a_worker_pane_of_this_one() {
        let parent = Path::new("/home/me/Code");
        // Failing example: marked, but working in another repository.
        assert_eq!(
            worker_clone(Path::new("/home/me/tmp/x/repo2"), false, "2", parent, "repo", true),
            None
        );
        // Passing examples: the same repository's Worker clone, and a mark with no repository in sight.
        let own = Some((2, PathBuf::from("/home/me/Code/repo2")));
        assert_eq!(
            worker_clone(Path::new("/home/me/Code/repo2"), false, "2", parent, "repo", true),
            own
        );
        assert_eq!(worker_clone(Path::new("/tmp"), false, "2", parent, "repo", false), own);
    }

    #[test]
    fn in_other_repo_reads_the_git_entry_above_the_place() {
        let dir = std::env::temp_dir().join(format!("in-other-repo-{}", std::process::id()));
        let other = dir.join("other/src");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::create_dir_all(dir.join("other/.git")).unwrap();
        assert!(in_other_repo(&other, &dir.join("repo")));
        assert!(!in_other_repo(&dir, &dir.join("repo")));
        assert!(!in_other_repo(&dir.join("repo/x"), &dir.join("repo")));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn only_the_server_selecting_arguments_are_taken_from_the_passthrough() {
        let rows: &[(&[&str], &[&str])] = &[
            (&["-L", "scratch", "-y"], &["-L", "scratch"]),
            (&["-d", "-S", "/tmp/s", "-L", "x"], &["-S", "/tmp/s", "-L", "x"]),
            (&["-y", "-d"], &[]),
            // A flag without its value is not a selection.
            (&["-L"], &[]),
        ];
        for (args, want) in rows {
            assert_eq!(socket_args(&strings(args)), strings(want), "{args:?}");
        }
    }
}
