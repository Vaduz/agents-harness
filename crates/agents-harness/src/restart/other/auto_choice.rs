//! What `worker_on_close = "auto"` chooses for one pane: restart it when the CLI the session runs is behind the installed one, and send `/clear` when it is not (or cannot be judged)
//! (→ docs/decisions/restart.md#担当が終わった-worker-のペインは遅れていれば建て直し遅れていなければ-clear-を送る). "Behind" is the judgment of the watcher's automatic restart of a behind session
//! (`watch::core::sessions::auto_restart::is_behind_installed`), used as it is: there are not two judgments. This file holds the choice (pure) and the reading of the two versions it is made from.

use super::target::TargetPane;
use crate::clock::now_ms;
use crate::msg;
use crate::watch::core::sessions::auto_restart::is_behind_installed;
use crate::watch::core::tools::{Standing, standing};
use crate::watch::io::sessions::SessionsReader;
use crate::watch::io::tool_versions::read_installed;

/// The two versions the choice is made from, and what it chose.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    /// The version the session started with, None when it could not be read.
    pub running: Option<String>,
    /// The installed version (`<command> --version`), None when it could not be read.
    pub installed: Option<String>,
    /// How the two rank.
    pub standing: Standing,
    /// Restart the pane (behind), or send `/clear` (anything else).
    pub restart: bool,
}

/// The choice for a session that runs `running` when `installed` is installed. Anything but exactly "behind" is `/clear`: a version that is unreadable, newer, or cannot be ranked does not restart the pane.
pub fn choose(running: Option<&str>, installed: Option<&str>) -> Choice {
    Choice {
        running: running.map(str::to_string),
        installed: installed.map(str::to_string),
        standing: standing(running, installed),
        restart: is_behind_installed(running, installed),
    }
}

/// Reads the two versions for `target` and chooses: the version the session runs comes from the sessions reader (`harness sessions` reads the same row), and the installed one from `<agent> --version` (what the
/// watcher's version row runs). A version that cannot be read is None, which is not behind.
pub fn read(target: &TargetPane) -> Choice {
    let pid = u32::try_from(target.pid).unwrap_or(0);
    let running = SessionsReader::from_env()
        .read(now_ms(), std::process::id())
        .into_iter()
        .find(|row| row.pid == pid)
        .and_then(|row| row.version);
    let installed = read_installed(target.agent).ok();
    choose(running.as_deref(), installed.as_deref())
}

/// The word for a version that could not be read.
fn version_text(version: Option<&str>) -> String {
    version.map_or_else(|| msg!("restart.auto_unreadable", "読めない"), str::to_string)
}

/// The line that says which two versions were compared.
pub fn versions_line(agent: &str, choice: &Choice) -> String {
    msg!(
        "restart.auto_versions",
        "{agent} のバージョン: 動いているもの {running}・インストール済み {installed}",
        agent = agent,
        running = version_text(choice.running.as_deref()),
        installed = version_text(choice.installed.as_deref())
    )
}

/// The line that says what was chosen and why.
pub fn decision_line(choice: &Choice) -> String {
    match (choice.restart, choice.standing) {
        (true, _) => msg!(
            "restart.auto_behind",
            "動いているバージョンがインストール済みより古いので、ペインを再起動する（watch の、遅れたセッションの自動の再起動と同じ判定）"
        ),
        (false, Standing::Current) => msg!(
            "restart.auto_current",
            "動いているバージョンはインストール済みと同じなので、ペインは再起動せず、/clear を送る"
        ),
        (false, _) => msg!(
            "restart.auto_unjudged",
            "古いかを判定できない（片方を読めないか、インストール済みより新しいか、順序を決められない）ので、古くないとみなして /clear を送る"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_session_exactly_behind_the_installed_version_restarts_the_pane() {
        // Failing example (restart): the running version is older than the installed one, as a number and not as text (2.1.9 is older than 2.1.10).
        let behind = choose(Some("2.1.9"), Some("2.1.10"));
        assert!(behind.restart && behind.standing == Standing::Behind, "{behind:?}");
        // Passing examples next to it (`/clear`): the same version, a newer one than installed, a newer prerelease, one that cannot be ranked, and each of the two unreadable.
        for (running, installed) in [
            (Some("2.1.10"), Some("2.1.10")),
            (Some("2.1.11"), Some("2.1.10")),
            (Some("2.1.11-beta.1"), Some("2.1.10")),
            (Some("nightly"), Some("2.1.10")),
            (None, Some("2.1.10")),
            (Some("2.1.9"), None),
            (None, None),
        ] {
            let found = choose(running, installed);
            assert!(!found.restart, "{running:?} {installed:?}: {found:?}");
        }
    }

    #[test]
    fn the_choice_is_the_watchers_judgment_for_every_pair() {
        // There is one judgment of "behind": the choice and the watcher's candidate selection give the same answer for each pair.
        for running in [Some("2.1.9"), Some("2.1.10"), Some("2.1.11"), Some("x"), None] {
            for installed in [Some("2.1.10"), Some("bad"), None] {
                assert_eq!(
                    choose(running, installed).restart,
                    is_behind_installed(running, installed)
                );
            }
        }
    }

    #[test]
    fn the_lines_name_the_two_versions_and_the_reason() {
        let behind = choose(Some("2.1.9"), Some("2.1.10"));
        assert!(
            versions_line("claude", &behind).contains("2.1.9") && versions_line("claude", &behind).contains("2.1.10")
        );
        assert!(decision_line(&behind).contains("古いので"));
        let current = choose(Some("2.1.10"), Some("2.1.10"));
        assert!(decision_line(&current).contains("同じなので") && decision_line(&current).contains("/clear"));
        let unread = choose(None, Some("2.1.10"));
        assert!(versions_line("claude", &unread).contains("読めない"));
        assert!(decision_line(&unread).contains("判定できない") && decision_line(&unread).contains("/clear"));
    }
}
