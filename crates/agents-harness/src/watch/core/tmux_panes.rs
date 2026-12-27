//! Matching tmux panes to the processes running inside them. Pure: it reads the output of `tmux list-panes` and a snapshot of `ps`, and touches neither.
//!
//! Restarting an agent session is "have the pane start again and type the command", so what must be known is which pane and whether the pane survives the session ending.
//! `pane_pid` is the pane's root process, usually a shell, and the agent is a descendant of it (measured: for `%3|3359|claude`, 3359 is the shell and the agent is
//! its child), so pids are not matched directly: the ancestors are walked and the first pane that matches wins.

use std::collections::BTreeMap;

use super::ps::{ProcInfo, ancestor_chain};

/// One pane.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TmuxPane {
    /// The id, of the form `%3`. Unique within tmux and stable for the pane's life.
    pub id: String,
    /// The pane's root process (`pane_pid`).
    pub pid: u32,
    /// What the pane runs in the foreground now (`pane_current_command`).
    pub command: String,
}

/// The panes of the output of `tmux list-panes -a -F <crate::pane_listing::format()>` (or `display-message -p` with it). The line is read by `crate::pane_listing::parse`; this keeps the rows that are panes of a process
/// the dashboard can follow: an id of the form `%3`, a pid that is a number, a command that is not empty. A row that does not is skipped: one broken line does not make the other panes unusable.
pub fn parse_tmux_panes(stdout: &str) -> Vec<TmuxPane> {
    crate::pane_listing::parse(stdout)
        .into_iter()
        .filter_map(|row| {
            let digits = row
                .pane
                .strip_prefix('%')
                .filter(|rest| !rest.is_empty() && rest.bytes().all(|byte| byte.is_ascii_digit()));
            let pid = u32::try_from(row.pid?).ok()?;
            let command = row.command.trim();
            (digits.is_some() && !command.is_empty()).then(|| TmuxPane {
                id: row.pane.clone(),
                pid,
                command: command.to_string(),
            })
        })
        .collect()
}

/// The pane a pid is in: walking the ancestors, the first one that matches, which is the innermost pane. None when the process belongs to no pane, meaning it runs outside tmux.
fn pane_of_pid<'a>(panes: &'a [TmuxPane], procs: &[ProcInfo], pid: u32) -> Option<&'a TmuxPane> {
    if panes.is_empty() {
        return None;
    }
    let by_pid: BTreeMap<u32, &TmuxPane> = panes.iter().map(|pane| (pane.pid, pane)).collect();
    ancestor_chain(procs, pid)
        .into_iter()
        .find_map(|ancestor| by_pid.get(&ancestor).copied())
}

/// Where a session is, for its row: the pane it is in, and whether that pane can be used for a restart. The two differ for a session that is the pane's own command: a message can be typed into that pane, but
/// stopping the session closes it (`restartable_pane`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Placement {
    /// None when the session runs outside tmux.
    pub pane: Option<String>,
    /// Never true without a pane.
    pub restartable: bool,
}

/// The `Placement` of the session with this pid.
pub fn placement(panes: &[TmuxPane], procs: &[ProcInfo], pid: u32) -> Placement {
    Placement {
        pane: pane_of_pid(panes, procs, pid).map(|pane| pane.id.clone()),
        restartable: restartable_pane(panes, procs, pid).is_some(),
    }
}

/// The name out of a command line (`/usr/bin/zsh -l` and a login shell's `-zsh` both give `zsh`). tmux normalises `pane_current_command` the same way, so the two can be compared.
fn command_name(command: &str) -> String {
    let head = command.split_whitespace().next().unwrap_or("");
    let base = head.rsplit('/').next().unwrap_or(head);
    base.strip_prefix('-').unwrap_or(base).to_string()
}

/// A pane a restart can use, and the command line of its root process.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RestartPane {
    pub pane: TmuxPane,
    /// The root process's command line, which is what tells that the pane has come back.
    pub root_command: String,
}

/// Whether a session can be restarted in its pane, or None when it cannot. Three things rule it out.
///
/// - It is in no pane at all, meaning it runs outside tmux.
/// - The pane's root **is** the session, which happens when the agent was started as the pane's own command. Stopping it closes the pane, and nothing is left to type into.
/// - The root process cannot be read, or is the same CLI nested inside itself. Either way there is no way to tell that the pane has come back.
pub fn restartable_pane(panes: &[TmuxPane], procs: &[ProcInfo], pid: u32) -> Option<RestartPane> {
    let pane = pane_of_pid(panes, procs, pid)?;
    if pane.pid == pid {
        return None;
    }
    let root_command = procs.iter().find(|proc| proc.pid == pane.pid)?.command.clone();
    if let Some(own) = procs.iter().find(|proc| proc.pid == pid)
        && command_name(&root_command) == command_name(&own.command)
    {
        return None;
    }
    Some(RestartPane {
        pane: pane.clone(),
        root_command,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::proc_info;

    fn pane(id: &str, pid: u32, command: &str) -> TmuxPane {
        TmuxPane {
            id: id.to_string(),
            pid,
            command: command.to_string(),
        }
    }

    #[test]
    fn the_list_of_panes_is_read_and_a_broken_line_is_skipped() {
        let row = |id: &str, pid: &str, command: &str| [id, "s", "@1", "w", pid, command, "/p", ""].join("~|~");
        let out = [
            row("%3", "3359", "claude"),
            row("%4", "3400", "tmux: server"),
            "nonsense".to_string(),
            row("%x", "1", "sh"),
            row("%5", "abc", "sh"),
            row("%6", "77", ""),
            String::new(),
        ]
        .join("\n");
        assert_eq!(
            parse_tmux_panes(&out),
            [pane("%3", 3359, "claude"), pane("%4", 3400, "tmux: server")]
        );
        assert!(parse_tmux_panes("").is_empty());
    }

    #[test]
    fn a_command_name_drops_the_path_the_arguments_and_a_login_dash() {
        for (command, name) in [
            ("/usr/bin/zsh -l", "zsh"),
            ("-zsh", "zsh"),
            ("zsh", "zsh"),
            ("  claude --resume x", "claude"),
            ("", ""),
        ] {
            assert_eq!(command_name(command), name, "{command}");
        }
    }

    /// A shell (200) in a pane `%3`, and an agent (300) under it, with an unrelated pane `%9`.
    fn world() -> (Vec<TmuxPane>, Vec<ProcInfo>) {
        (
            vec![pane("%3", 200, "claude"), pane("%9", 900, "zsh")],
            vec![
                proc_info(1, 0, "init"),
                proc_info(200, 1, "-zsh"),
                proc_info(300, 200, "claude --resume abc"),
                proc_info(310, 300, "node helper"),
                proc_info(900, 1, "-zsh"),
                proc_info(950, 1, "claude"),
            ],
        )
    }

    #[test]
    fn a_pid_is_matched_through_its_ancestors_to_the_innermost_pane() {
        let (panes, procs) = world();
        // Passing examples: the agent, and a child of the agent. Failing examples: a process in no pane, and no panes at all (tmux absent).
        assert_eq!(pane_of_pid(&panes, &procs, 300).map(|p| p.id.as_str()), Some("%3"));
        assert_eq!(pane_of_pid(&panes, &procs, 310).map(|p| p.id.as_str()), Some("%3"));
        assert_eq!(pane_of_pid(&panes, &procs, 950), None);
        assert_eq!(pane_of_pid(&[], &procs, 300), None);
        // The innermost wins: a pane whose shell sits inside another pane's process (tmux inside tmux).
        let nested = [pane("%1", 200, "tmux"), pane("%2", 300, "zsh")];
        assert_eq!(pane_of_pid(&nested, &procs, 310).map(|p| p.id.as_str()), Some("%2"));
    }

    #[test]
    fn a_session_keeps_its_pane_when_that_pane_cannot_be_used_for_a_restart() {
        let (panes, procs) = world();
        let at = |pane: &str, restartable| Placement {
            pane: Some(pane.to_string()),
            restartable,
        };
        // A child of the pane's shell: in the pane, and restartable.
        assert_eq!(placement(&panes, &procs, 300), at("%3", true));
        // The pane's root is the session itself: in the pane all the same, and not restartable.
        assert_eq!(placement(&[pane("%3", 300, "claude")], &procs, 300), at("%3", false));
        // The root is the same CLI nested: likewise.
        let nested = vec![proc_info(200, 1, "claude"), proc_info(300, 200, "claude --resume abc")];
        assert_eq!(placement(&panes, &nested, 300), at("%3", false));
        // Outside tmux: neither.
        assert_eq!(placement(&panes, &procs, 950), Placement::default());
    }

    #[test]
    fn a_session_is_restartable_only_when_its_pane_survives_it() {
        let (panes, procs) = world();
        let ok = restartable_pane(&panes, &procs, 300).expect("restartable");
        assert_eq!((ok.pane.id.as_str(), ok.root_command.as_str()), ("%3", "-zsh"));
        // Failing example: outside tmux.
        assert!(restartable_pane(&panes, &procs, 950).is_none());
        // Failing example: the pane's root is the session itself, so stopping it closes the pane.
        let own = [pane("%3", 300, "claude")];
        assert!(restartable_pane(&own, &procs, 300).is_none());
        // Failing example: the root is the same CLI nested inside itself, so the pane's return cannot be told.
        let nested = vec![proc_info(200, 1, "claude"), proc_info(300, 200, "claude --resume abc")];
        assert!(restartable_pane(&panes, &nested, 300).is_none());
        // Failing example: the root process is not in the snapshot.
        assert!(restartable_pane(&panes, &[proc_info(300, 200, "claude")], 300).is_none());
    }
}
