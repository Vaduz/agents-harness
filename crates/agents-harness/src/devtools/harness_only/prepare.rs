//! Preparing the clone harness-only checks: closing the environment, placing the executable in the location of the pinned
//! version, and running `init` and committing what it wrote. The checks run in the clone are in `checks`.

use std::path::{Path, PathBuf};
use std::time::Instant;

use super::{Stop, stop};
use crate::devtools::closed_clone::{closed_env, commit_all, place_at, require_closed, run, seconds};

/// The version passed to init. It becomes the name of the closed mise location (the github backend strips the leading
/// v). A prerelease version cannot be used for pinning (init rejects it → docs/decisions/sync.md#prerelease-のバージョンは固定に使えずsync-と-init-が拒む), so a provisional
/// non-prerelease version is used.
const TAG: &str = "v0.0.0";

/// Places the executable in the location of the provisional version `TAG` and returns the executable in that location (the
/// form and the name of the location are in `place_at`).
fn place(scratch: &Path, source: &Path) -> Result<PathBuf, String> {
    place_at(scratch, source, TAG)
}

/// The closed environment for `scratch`, after checking that it is closed.
pub(super) fn closed_scratch_env(scratch: &Path, mise: &Path) -> Result<Vec<(String, String)>, String> {
    let env = closed_env(scratch, mise)?;
    require_closed(&env, scratch)?;
    Ok(env)
}

/// Places the executable in the location for the pinned version, and adds the time taken to `timings`.
pub(super) fn place_executable(
    scratch: &Path,
    source: &Path,
    from_package_dir: bool,
    timings: &mut Vec<String>,
) -> Result<PathBuf, String> {
    let start = Instant::now();
    let placed = place(scratch, source)?;
    let what = if from_package_dir {
        "--package-dir の harness を置いた"
    } else {
        "この実行ファイルを置いた"
    };
    timings.push(format!("実行ファイルの配置 {} 秒（{what}）", seconds(start)));
    Ok(placed)
}

/// Makes the clone under `scratch`, `git init`s it, and runs `init --no-template --version` with the placed executable.
/// Returns the clone. Adds the time of `init` to `timings`.
pub(super) fn init_clone(
    scratch: &Path,
    placed: &Path,
    env: &[(String, String)],
    timings: &mut Vec<String>,
) -> Result<PathBuf, Stop> {
    let tree = scratch.join("tree");
    std::fs::create_dir_all(&tree).map_err(|err| stop(format!("clone を作れない: {err}")))?;
    run(&["git", "init", "-q", "."], &tree, env);
    let program = placed.to_string_lossy().into_owned();
    let start = Instant::now();
    let (code, out) = run(&[&program, "init", "--no-template", "--version", TAG], &tree, env);
    timings.push(format!("init {} 秒", seconds(start)));
    if code != 0 {
        return Err(("init が失敗した".to_string(), vec![out]));
    }
    Ok(tree)
}

/// Commits what `init` wrote (with the git hook off) and checks that the working tree is clean afterwards.
pub(super) fn commit_init(tree: &Path, env: &[(String, String)]) -> Result<(), Stop> {
    commit_all(tree, env, "harness-only: init").map_err(|failure| {
        (
            "init したものを commit できなかった".to_string(),
            vec![failure.output, failure.dirty],
        )
    })
}
