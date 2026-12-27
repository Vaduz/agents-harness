//! The profile line of `harness workers list`: for each claude Worker, the profile the settings give its number and the values of its last request
//! (→ docs/decisions/restart.md#worker-のモデルと-effort-は番号が奇数か偶数かで設定のプロファイルを選ぶ).

use crate::worker_panes::WorkerPane;
use crate::{config, msg};

/// For each claude Worker, the line that says the profile the settings give its number and what its session last asked for (Worker number → line). Empty when the settings write no profile, so that a repository without
/// one gets the list as it was.
pub(super) fn profile_lines(workers: &[WorkerPane]) -> std::collections::BTreeMap<u32, String> {
    let mut lines = std::collections::BTreeMap::new();
    let values = config::section::values("launch", &config::defaults::defaults("launch"));
    let written = [1, 2]
        .iter()
        .any(|number| crate::launch::profile::profile_for(&values, *number).is_ok_and(|profile| !profile.is_empty()));
    if !written {
        return lines;
    }
    let mut sessions = crate::message::io::peers::Sessions::new();
    for worker in workers {
        let Some((pid, "claude")) = worker.agent else {
            continue;
        };
        let configured = match crate::launch::profile::profile_for(&values, worker.number) {
            Ok(profile) => profile.describe(),
            Err(why) => why,
        };
        let running = sessions
            .peer_of(pid, &worker.pane)
            .and_then(|peer| super::set::running::running_of(&peer.session_id))
            .map_or_else(
                || msg!("workers.list_running_unknown", "まだ読めない"),
                |running| running.describe(),
            );
        lines.insert(
            worker.number,
            msg!(
                "workers.list_profile",
                "プロファイル: 設定 {configured}・直近のリクエスト {running}",
                configured = configured,
                running = running
            ),
        );
    }
    lines
}
