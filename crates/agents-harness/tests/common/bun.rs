//! The real bun, and linking it into the PATH of a launched executable.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::{repo_root, text};

/// The real bun (declared in mise, or on the PATH). None if absent.
pub fn real_bun() -> Option<PathBuf> {
    let found = Command::new("mise")
        .args(["which", "bun"])
        .output()
        .ok()
        .filter(|out| out.status.success());
    let path = found.map(|out| text(&out.stdout).trim().to_string()).or_else(|| {
        std::env::var_os("PATH").and_then(|path| {
            std::env::split_paths(&path)
                .map(|dir| dir.join("bun"))
                .find(|path| path.is_file())
                .map(|path| path.display().to_string())
        })
    })?;
    Some(PathBuf::from(path)).filter(|path| path.is_file())
}

/// The real bun and the typescript in `tests/node_modules` of the harness clone (the directory of the package). Says why
/// and returns None if either is absent, so the caller returns without running.
pub fn real_bun_and_typescript() -> Option<(PathBuf, PathBuf)> {
    let Some(bun) = real_bun() else {
        eprintln!("no bun, so the set with the real bun is not run");
        return None;
    };
    let typescript = repo_root().join("tests/node_modules/typescript");
    if !typescript.join("package.json").is_file() {
        eprintln!(
            "tests/node_modules has no typescript (cd tests && bun install), so the set with the real typescript is not run"
        );
        return None;
    }
    Some((bun, typescript))
}

/// Puts a link to `bun` named `bun` in `bin` (created if absent), for a PATH that holds only `bin`. A link that is already
/// there is kept.
pub fn link_bun(bin: &Path, bun: &Path) {
    fs::create_dir_all(bin).unwrap();
    let link = bin.join("bun");
    if !link.exists() {
        std::os::unix::fs::symlink(bun, &link).unwrap();
    }
}
