//! The existing Worker clones whose pin is older than the handover, which stop the launch (→ docs/decisions/sync.md#固定が引き継ぎより古い-clone-には-worker-のペインを開かず-clone-を進めてからにする).
//!
//! The judgment is `pin::launch_gate`, shared with `workers add` and `restart --new`. Here the clones are listed like the ones without the role prompt or the wiring: only the existing clones (a clone that
//! does not exist yet is prepared from origin, and looked at again after that), before tmux is started.

use std::io::Write;
use std::path::PathBuf;

use super::Setup;
use crate::msg;
use crate::pin::launch_gate::{HANDOVER_SINCE, below_handover};

/// The existing Worker clones of `setup` whose pin is below the handover, with the pin as written.
pub(super) fn old(setup: &Setup) -> Vec<(PathBuf, String)> {
    setup
        .workers
        .iter()
        .chain(setup.added.iter().map(|(_, clone)| clone))
        .filter(|clone| clone.is_dir())
        .filter_map(|clone| below_handover(clone).map(|pin| (clone.clone(), pin)))
        .collect()
}

/// Prints why the launch stops for the clones with an old pin, and how to fix it.
pub(super) fn stop_for(old: &[(PathBuf, String)]) {
    let _ = std::io::stdout().flush();
    eprintln!(
        "{}",
        msg!(
            "start.old_pin",
            "固定したバージョンが {since} より古い clone があるので、tmux を起動しない。このバージョンより前は、名前を指定して実行した harness を clone の bootstrap に引き継がない。起動すると、そのペインの PATH は古いバージョンのままになり、clone の固定を上げた後も、ハーネスが案内するコマンド（harness tasks report など）がそのバージョンで実行されて失敗する",
            since = HANDOVER_SINCE
        )
    );
    for (clone, pin) in old {
        eprintln!(
            "{}",
            msg!(
                "start.old_pin_clone",
                "  {clone}（固定 {pin}）",
                clone = clone.display(),
                pin = pin
            )
        );
    }
    eprintln!(
        "{}",
        msg!(
            "start.old_pin_fix",
            "直し方: その clone のセッションか人が、その clone で git pull --ff-only を実行する（harness start は他の clone のワーキングツリーを変更しない）。固定が上がった後に、harness start を実行し直す"
        )
    );
}

/// `--check`: prints the clones with an old pin under the line that gives their count, and returns whether there are any. Nothing is printed when there are none, so that a launch with no such clone looks as it always did.
pub(super) fn print_plan(setup: &Setup) -> bool {
    let old = old(setup);
    let clones: Vec<&std::path::Path> = old.iter().map(|(clone, _)| clone.as_path()).collect();
    if !clones.is_empty() {
        super::check::print_paths(
            msg!(
                "start.plan_old_pin",
                "固定したバージョンが {since} より古い clone: {count} 件",
                since = HANDOVER_SINCE,
                count = clones.len()
            ),
            &clones,
        );
    }
    !clones.is_empty()
}

/// The sentence added to the end of `--check` when a clone has an old pin (empty when none has).
pub(super) fn checked_note(old: bool) -> String {
    if old {
        msg!(
            "start.checked_old_pin",
            "固定したバージョンが古い clone があるので、--check を外して実行すると tmux を起動せずに終了する。"
        )
    } else {
        String::new()
    }
}
