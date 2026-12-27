//! Making a Worker's clone from origin: the URL to clone from (`origin_url`) and the clone itself (`prepare`). `harness start` prepares the missing clones of the layout, and `harness workers add` prepares the next one.

use std::io::Write;
use std::path::Path;

use crate::{msg, process, pytext};

/// The URL of origin. For a clone without one (a local-only clone), it is cloned from that clone itself.
pub fn origin_url(root: &Path) -> String {
    // An exception of the wrapper (→ docs/decisions/architecture.md#git-の起動と-git_-を外す規則は-processgit-の-1-か所に置く): the start waits without a time limit, as before the move out of `start`.
    let done = process::git::command()
        .args(["remote", "get-url", "origin"])
        .current_dir(root)
        .output();
    match done {
        Ok(done) if done.status.success() && !pytext::strip(&String::from_utf8_lossy(&done.stdout)).is_empty() => {
            pytext::strip(&String::from_utf8_lossy(&done.stdout)).to_string()
        }
        _ => root.display().to_string(),
    }
}

/// Prepares the Worker clone if it does not exist. If git fails, returns one line with the failed command and its exit code (the form of the text of Python's
/// CalledProcessError).
pub fn prepare(worker: &Path, origin: &str, root: &Path) -> Result<(), String> {
    if worker.is_dir() {
        return Ok(());
    }
    println!(
        "{}",
        msg!(
            "start.preparing",
            "Worker の clone を用意する: {path}",
            path = worker.display()
        )
    );
    let _ = std::io::stdout().flush();
    let worker_text = worker.display().to_string();
    // An exception of the wrapper: `git clone` writes its progress to the terminal the caller reads (the standard output and error are inherited), and it has no time limit, because a clone of a large repository has no length to fix.
    let status = process::git::command()
        .args(["clone", origin, &worker_text])
        .current_dir(root)
        .status();
    let args = format!(
        "[{}]",
        ["git", "clone", origin, &worker_text]
            .iter()
            .map(|arg| crate::pytext::py_repr_str(arg))
            .collect::<Vec<_>>()
            .join(", ")
    );
    match status {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(format!(
            "subprocess.CalledProcessError: Command '{args}' returned non-zero exit status {}.",
            status.code().unwrap_or(-1)
        )),
        Err(err) => Err(msg!("start.git_spawn", "git を起動できない: {err}", err = err)),
    }
}
