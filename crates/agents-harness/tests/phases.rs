//! The decision table of `harness phases` and of the `session_start` phase (→ docs/decisions/phases.md#決まった時点フェーズに回すコマンドを設定に書き確認なしで回す). Failing and passing examples are kept in pairs
//! (→ src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ).
//!
//! The other three phases are in tests/tasks.rs (`task_accept`) and tests/workers.rs (`worker_add` and `worker_remove`), which have the Organizer and the Workers. Here the clone is a temporary one with the settings committed,
//! the environment is emptied, and the PATH holds only git, so nothing outside is reached.

mod common;

// The files are under tests/phases/ (a `mod` in this file would look for them in tests/). `phases` tests `harness phases`
// (src/phases/), `session_start_tools` tests the hook `session-start-tools` (src/hooks/session_start_tools.rs).
#[path = "phases"]
mod cases {
    mod phases;
    mod session_start_tools;
}

use std::fs;
use std::path::PathBuf;

use common::{Scratch, git, git_as, git_tree};

pub(crate) const CONFIG: &str = ".config/agent-harness.toml";

/// A clone with `config` committed (`None`: no settings at all). The marker of the commands is a file beside the clone.
pub(crate) fn clone_with(scratch: &Scratch, config: Option<&str>) -> PathBuf {
    let files: Vec<(&str, &str)> = config.map(|text| (CONFIG, text)).into_iter().collect();
    let root = git_tree(scratch, &files);
    if config.is_some() {
        git_as(&root, "probe", &["commit", "-q", "-m", "settings"]);
    } else {
        fs::write(root.join("README"), "x\n").unwrap();
        git(&root, &["add", "README"]);
        git_as(&root, "probe", &["commit", "-q", "-m", "init"]);
    }
    root
}
