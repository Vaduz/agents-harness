//! The root of the target repository (`find_root`), and whether it is the harness repository.
//!
//! The root is decided only here. Tools and hooks receive the root from here and do not derive it from the position of
//! their own files. The location of the executable is where the tools are placed, and is not necessarily the target of
//! checks or updates (→ docs/decisions/architecture.md#リポジトリのルートは対象の-clone-から-1-か所で決める, which also
//! has the reasons for what is taken as the ground). The order of precedence that a user sees is in
//! src/agents_harness/docs/layout.md#コマンドが対象にするリポジトリ.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The session's project as declared by the host.
const PROJECT_DIR_ENV: &str = "CLAUDE_PROJECT_DIR";
/// The crate name of the harness repository (`[package] name` of `HARNESS_MARKER`).
pub const HARNESS_DIST: &str = "agents-harness";
/// The marker of the harness repository (relative to the root). A delivered bootstrap is also recognized by the line
/// `name = "agents-harness"` of the same file.
pub const HARNESS_MARKER: &str = "crates/agents-harness/Cargo.toml";

/// The top of the git working tree that `start` belongs to (the nearest ancestor that has `.git`). None outside git.
///
/// `.git` is a directory, and in a worktree or a submodule it is a file. Both are looked at. git is not launched. The
/// guard passes through here on every Bash call, so it does not pay the cost of launching git each time. Environment
/// variables such as `GIT_DIR` are not looked at either. A process started from a git hook inherits them, and looking
/// at them would answer the repository the environment variable points to instead of the cwd (the same reason as
/// `scrubGitEnv` in `src/agents_harness/_lib/git.ts`).
fn worktree_top(start: &Path) -> Option<PathBuf> {
    start
        .ancestors()
        .find(|dir| dir.join(".git").exists())
        .map(Path::to_path_buf)
}

/// Python's `pathlib.Path(path).resolve()` (resolves even a path that does not exist: the longest existing head is
/// resolved to the real path, and the rest is appended as written). A relative path is taken from the cwd. None if the
/// cwd cannot be read.
pub fn resolve(path: &Path) -> Option<PathBuf> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        env::current_dir().ok()?.join(path)
    };
    let mut existing = absolute;
    let mut rest: Vec<std::ffi::OsString> = Vec::new();
    let resolved = loop {
        if let Ok(found) = fs::canonicalize(&existing) {
            break found;
        }
        match existing.parent().map(Path::to_path_buf) {
            Some(parent) => {
                rest.push(
                    existing
                        .file_name()
                        .map_or_else(|| "..".into(), std::ffi::OsStr::to_os_string),
                );
                existing = parent;
            }
            None => break existing,
        }
    };
    let mut out = resolved;
    for part in rest.into_iter().rev() {
        match part.to_str() {
            Some("..") => {
                out.pop();
            }
            Some(".") => {}
            _ => out.push(part),
        }
    }
    Some(out)
}

/// The root of the target repository. If the starting point (`start`, the cwd if omitted) is inside the clone of
/// `CLAUDE_PROJECT_DIR`, that; otherwise the top of the starting point's working tree. If the starting point belongs to
/// no git clone, `CLAUDE_PROJECT_DIR`. None if it is not decided.
pub fn find_root_from(start: Option<&Path>) -> Option<PathBuf> {
    let origin = match start {
        Some(start) => resolve(start),
        None => env::current_dir().ok().and_then(|dir| resolve(&dir)),
    };
    let project = env::var_os(PROJECT_DIR_ENV)
        .filter(|dir| !dir.is_empty())
        .and_then(|dir| resolve(Path::new(&dir)))
        .filter(|dir| dir.join(".git").exists());
    let Some(origin) = origin else { return project };
    if let Some(project) = &project
        && origin.starts_with(project)
    {
        return Some(project.clone());
    }
    worktree_top(&origin).or(project)
}

/// The root of this process's target repository (the cwd if not decided, and `/` if there is no cwd either).
pub fn find_root() -> PathBuf {
    find_root_from(None)
        .or_else(|| env::current_dir().ok().and_then(|dir| resolve(&dir)))
        .unwrap_or_else(|| PathBuf::from("/"))
}

/// The root of this process's target repository (decided only once).
pub fn root() -> &'static Path {
    static ROOT: OnceLock<PathBuf> = OnceLock::new();
    ROOT.get_or_init(find_root)
}

/// Whether `root` is the harness repository. Recognized by `[package] name` of `HARNESS_MARKER`.
pub fn declares_harness(root: &Path) -> bool {
    let Ok(text) = fs::read_to_string(root.join(HARNESS_MARKER)) else {
        return false;
    };
    let Ok(table) = text.parse::<toml::Table>() else {
        return false;
    };
    table
        .get("package")
        .and_then(|project| project.get("name"))
        .and_then(|name| name.as_str())
        == Some(HARNESS_DIST)
}

/// The location of ledger TOML files (the manifest of the seed list, the feature registry). Inside the package in the
/// harness repository, and otherwise under `.agents/harness/` (it is not delivered, so it is absent).
pub fn ledger_path(name: &str, root: &Path) -> PathBuf {
    if declares_harness(root) {
        root.join(crate::data::PACKAGE_DIR).join(name)
    } else {
        root.join(".agents/harness").join(name)
    }
}
