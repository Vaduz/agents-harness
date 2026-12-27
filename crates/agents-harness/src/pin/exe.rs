//! Executables: looked up from PATH, the one in a location of the pinned version, the one running now, and their version.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use crate::data;
use crate::process::timed::run_with_timeout;

use super::DIST;

/// An executable looked up from PATH only (Python's `shutil.which()`). If the name contains `/`, that path is looked at.
pub fn which(name: &str) -> Option<PathBuf> {
    if name.contains('/') {
        return is_executable(Path::new(name)).then(|| PathBuf::from(name));
    }
    let path = env::var_os("PATH").filter(|path| !path.is_empty())?;
    env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|candidate| is_executable(candidate))
}

pub fn is_executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(path).is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}

/// The executable in the location (the harness directly under it).
pub fn place_executable(place: &Path) -> PathBuf {
    place.join(data::EXECUTABLE)
}

/// The executable currently running.
pub fn current_exe() -> Option<PathBuf> {
    env::current_exe().ok().and_then(|path| path.canonicalize().ok())
}

/// Whether the currently running executable is the executable of that location.
pub fn runs_from(place: &Path) -> bool {
    let placed = place_executable(place);
    current_exe().is_some_and(|exe| placed.canonicalize().is_ok_and(|placed| placed == exe))
}

/// The version that `exe` answers to `--version`, asked in `cwd`. None if it cannot be run or does not answer as the harness does.
pub fn reported_version(exe: &Path, cwd: &Path) -> Option<String> {
    let done = run_with_timeout(exe, &["--version"], cwd, 30)?;
    done.stdout.trim().strip_prefix(&format!("{DIST} ")).map(str::to_string)
}

/// The version of the executable in the location (its own build version for itself, the answer of `--version` otherwise). Empty if it cannot be read.
pub fn place_version(place: &Path) -> String {
    if runs_from(place) {
        return env!("CARGO_PKG_VERSION").to_string();
    }
    reported_version(&place_executable(place), place).unwrap_or_default()
}
