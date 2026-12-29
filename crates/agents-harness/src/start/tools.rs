//! The programs a launch needs on PATH (tmux and tmuxp), and what to say when one is missing (→ docs/decisions/restart.md#harness-start-は-tmux-と-tmuxp-が-path-に無ければ何も作る前に止まる).

use crate::msg;
use crate::pin::exe::which;

/// Prints a line for each missing program and returns true if there is one.
pub(super) fn stop_if_missing() -> bool {
    let mut lines = Vec::new();
    if which("tmux").is_none() {
        lines.push(msg!(
            "start.no_tmux",
            "tmux が PATH に無い。OS のパッケージマネージャでインストールする（apt install tmux・brew install tmux など）"
        ));
    }
    if which("tmuxp").is_none() {
        lines.push(no_tmuxp());
    }
    for line in &lines {
        eprintln!("{line}");
    }
    !lines.is_empty()
}

/// The message for when tmuxp is not installed.
pub(super) fn no_tmuxp() -> String {
    msg!(
        "start.no_tmuxp",
        "tmuxp（tmux の配置を読み込むツール）が無い。インストール: mise use -g uv pipx:tmuxp（ほかの方法は https://tmuxp.git-pull.com/installation/ ）"
    )
}
