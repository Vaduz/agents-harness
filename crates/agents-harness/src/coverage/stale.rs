//! Removes the old executables that the measuring tool of Rust would read into the report (→
//! src/agents_harness/docs/code-checks.md#カバレッジのツールと実行).
//!
//! `cargo llvm-cov` builds the report from every executable under the build directory whose name is a target of the
//! workspace followed by a hash. It does not ask which of them the run has just built. Cargo 1.100.0 puts the executables in
//! `build/<package>/<hash>/out`, and the ones that an earlier cargo put in `debug/deps` stay there: neither cargo nor the
//! `cargo clean --package` that the tool runs before it measures touches `debug/deps` (measured in a small crate). An old
//! executable is never run, but it carries the line numbers of the source it was built from, so its lines count as "not
//! run" in the report, and a changed line of today's source that lands on one of them (a comment, a blank, a signature) is
//! counted as a line the tests did not run.
//!
//! Every executable of a workspace target is therefore removed before the measurement. The tool removes and builds the
//! current ones in the same run (measured with cargo-llvm-cov 0.9.1), so the removal costs no build; the files of
//! other packages (the build scripts and the third-party crates) stay.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

/// How the tool decides its directories, as far as this module needs it (→ `Workspace::new` of cargo-llvm-cov 0.9.1): the
/// environment variables `CARGO_LLVM_COV_TARGET_DIR` and `CARGO_LLVM_COV_BUILD_DIR`, then `cargo metadata`.
#[derive(Default)]
pub struct Settings {
    pub target_dir: Option<String>,
    pub build_dir: Option<String>,
}

impl Settings {
    pub fn from_env() -> Settings {
        let read = |key: &str| std::env::var(key).ok().filter(|value| !value.is_empty());
        Settings {
            target_dir: read("CARGO_LLVM_COV_TARGET_DIR"),
            build_dir: read("CARGO_LLVM_COV_BUILD_DIR"),
        }
    }
}

/// The directories the tool searches for executables (`<…>/debug`), and the names of the workspace targets, read from the
/// output of `cargo metadata --no-deps --format-version 1`. None when the output cannot be read.
pub fn places(metadata: &str, settings: &Settings, cwd: &Path) -> Option<(Vec<PathBuf>, BTreeSet<String>)> {
    let metadata: Value = serde_json::from_str(metadata).ok()?;
    let target = metadata.get("target_directory")?.as_str()?;
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Some(dir) = &settings.target_dir {
        let target_dir = cwd.join(dir);
        roots.push(match &settings.build_dir {
            Some(build) => cwd.join(build),
            None => target_dir.clone(),
        });
        roots.push(target_dir);
    } else {
        roots.push(Path::new(target).join("llvm-cov-target"));
        if let Some(build) = metadata.get("build_directory").and_then(Value::as_str) {
            roots.push(Path::new(build).join("llvm-cov-target"));
        }
    }
    let mut dirs: Vec<PathBuf> = Vec::new();
    for root in roots {
        let dir = root.join("debug");
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    let mut names = BTreeSet::new();
    for package in metadata.get("packages")?.as_array()? {
        if let Some(name) = package.get("name").and_then(Value::as_str) {
            names.insert(crate_name(name));
        }
        for target in package.get("targets").and_then(Value::as_array).into_iter().flatten() {
            let build_script = target
                .get("kind")
                .and_then(Value::as_array)
                .is_some_and(|kinds| kinds.iter().any(|kind| kind == "custom-build"));
            if let (false, Some(name)) = (build_script, target.get("name").and_then(Value::as_str)) {
                names.insert(crate_name(name));
            }
        }
    }
    Some((dirs, names))
}

/// A name with `-` read as `_`, the form the executables' names use.
fn crate_name(name: &str) -> String {
    name.replace('-', "_")
}

/// Whether the file name is a workspace target's name, with or without `lib` in front and a `-<hex>` hash behind (the form
/// the tool matches).
fn is_target_file(file: &OsStr, names: &BTreeSet<String>) -> bool {
    let Some(file) = file.to_str() else { return false };
    // Everything from the first dot is the extension (`.d`, `.rlib`, `.so`, `.exe`).
    let stem = file.split('.').next().unwrap_or(file);
    let stem = crate_name(stem);
    let bare = |name: &str| names.contains(name) || name.strip_prefix("lib").is_some_and(|rest| names.contains(rest));
    if bare(&stem) {
        return true;
    }
    match stem.rsplit_once('_') {
        // The hash follows a `-`, which `crate_name` has turned into `_`. A target name that ends in `_<hex>` is the
        // bare form above.
        Some((base, hash)) if !hash.is_empty() && hash.bytes().all(|b| b.is_ascii_hexdigit()) => bare(base),
        _ => false,
    }
}

fn is_executable(path: &Path) -> bool {
    let Ok(metadata) = fs::metadata(path) else { return false };
    if !metadata.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        matches!(path.extension().and_then(OsStr::to_str), Some("exe" | "dll"))
    }
}

/// Whether the directory is somewhere the tool does not look for executables: Cargo's incremental data and fingerprints,
/// and the directory a build script writes to (`build/<package>-<hash>/out` of the first layout of the build directory; in
/// the second layout `out` is where the compiled files go, unless the unit has a `run` directory).
fn is_skipped(dir: &Path) -> bool {
    let Some(name) = dir.file_name().and_then(OsStr::to_str) else {
        return false;
    };
    if matches!(name, "incremental" | ".fingerprint" | "fingerprint") {
        return true;
    }
    if name != "out" {
        return false;
    }
    let Some(unit) = dir.parent() else { return false };
    let under_build = unit
        .ancestors()
        .skip(1)
        .take(2)
        .any(|ancestor| ancestor.file_name().is_some_and(|name| name == "build"));
    under_build && (unit.join("run").exists() || !unit.join("fingerprint").exists())
}

/// The executables under `dir` that belong to a workspace target, in any layout.
pub fn find(dir: &Path, names: &BTreeSet<String>) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(current) = pending.pop() {
        let Ok(entries) = fs::read_dir(&current) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() {
                if !is_skipped(&path) {
                    pending.push(path);
                }
            } else if is_target_file(&entry.file_name(), names)
                && !matches!(path.extension().and_then(OsStr::to_str), Some("d" | "rlib" | "rmeta"))
                && is_executable(&path)
            {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

/// Removes them, and returns how many were removed. A file that cannot be removed is left: the report then holds its lines, and
/// the verdict is as it was.
pub fn remove(files: &[PathBuf]) -> usize {
    files.iter().filter(|file| fs::remove_file(file).is_ok()).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    const METADATA: &str = r#"{"target_directory":"/w/target","build_directory":"/w/target","packages":[
        {"name":"agents-harness","targets":[
            {"name":"agents_harness","kind":["lib"]},
            {"name":"harness","kind":["bin"]},
            {"name":"cli","kind":["test"]},
            {"name":"build-script-build","kind":["custom-build"]}]}]}"#;

    fn names() -> BTreeSet<String> {
        places(METADATA, &Settings::default(), Path::new("/w")).unwrap().1
    }

    #[test]
    fn the_names_are_the_package_and_its_targets_without_the_build_script() {
        assert_eq!(
            names().into_iter().collect::<Vec<_>>(),
            ["agents_harness", "cli", "harness"]
        );
    }

    #[test]
    fn the_directories_follow_the_tool_environment_then_cargo() {
        let at = |settings: &Settings, cwd: &str| places(METADATA, settings, Path::new(cwd)).unwrap().0;
        assert_eq!(
            at(&Settings::default(), "/w"),
            [PathBuf::from("/w/target/llvm-cov-target/debug")],
            "the same directory twice is one"
        );
        let split = r#"{"target_directory":"/w/target","build_directory":"/b","packages":[]}"#;
        assert_eq!(
            places(split, &Settings::default(), Path::new("/w")).unwrap().0,
            [
                PathBuf::from("/w/target/llvm-cov-target/debug"),
                PathBuf::from("/b/llvm-cov-target/debug")
            ]
        );
        let set = Settings {
            target_dir: Some("out/cov".to_string()),
            build_dir: None,
        };
        assert_eq!(at(&set, "/w"), [PathBuf::from("/w/out/cov/debug")]);
        let both = Settings {
            target_dir: Some("/t".to_string()),
            build_dir: Some("b".to_string()),
        };
        assert_eq!(
            at(&both, "/w"),
            [PathBuf::from("/w/b/debug"), PathBuf::from("/t/debug")]
        );
        assert!(places("not json", &Settings::default(), Path::new("/w")).is_none());
    }

    #[test]
    fn a_file_is_a_target_file_with_or_without_lib_and_a_hash() {
        let names = names();
        let is = |file: &str| is_target_file(OsStr::new(file), &names);
        // Passing examples.
        assert!(is("cli-0a1b2c3d4e5f6071"));
        assert!(is("agents_harness-1f"));
        assert!(is("agents-harness-1f"));
        assert!(is("libagents_harness-1f.so"));
        assert!(is("harness"));
        // Failing examples: another package, a hash that is not hex, a longer name.
        assert!(!is("serde-0a1b2c3d4e5f6071"));
        assert!(!is("cli-zz"));
        assert!(!is("cli_extra-0a1b"));
        assert!(!is("build_script_build-0a1b"));
    }

    #[cfg(unix)]
    fn touch(root: &Path, rel: &str, executable: bool) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "x").unwrap();
        let mode = if executable { 0o755 } else { 0o644 };
        fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
        path
    }

    #[cfg(unix)]
    #[test]
    fn old_executables_of_the_workspace_go_in_both_layouts_and_the_other_files_stay() {
        let work = crate::tempdir::TempDir::new("agents-harness-stale-").unwrap();
        let debug = work.path.join("debug");
        let stale = [
            // The first layout (`deps`), the second (`build/<package>/<hash>/out`), and the executable placed beside them.
            touch(&debug, "deps/cli-aaaa", true),
            touch(&debug, "deps/agents_harness-bbbb", true),
            touch(&debug, "build/agents-harness/c1/out/cli-c1", true),
            touch(&debug, "harness", true),
        ];
        let kept = [
            touch(&debug, "deps/serde-aaaa", true),
            touch(&debug, "deps/libserde-aaaa.rlib", true),
            touch(&debug, "deps/cli-aaaa.d", true),
            touch(&debug, "deps/cli-cccc", false),
            touch(&debug, "build/serde/d1/out/build_script_build-d1", true),
            touch(&debug, "build/agents-harness-e1/out/cli-e1", true),
            touch(&debug, "incremental/cli-ffff/cli", true),
            touch(&debug, ".fingerprint/cli-aaaa/cli", true),
        ];
        // The second layout: `out` holds compiled files unless the unit has a fingerprint and a run directory.
        fs::create_dir_all(debug.join("build/agents-harness/c1/fingerprint")).unwrap();
        let found = find(&debug, &names());
        assert_eq!(found, {
            let mut expected = stale.to_vec();
            expected.sort();
            expected
        });
        assert_eq!(remove(&found), 4);
        assert!(stale.iter().all(|path| !path.exists()));
        assert!(kept.iter().all(|path| path.exists()), "{kept:?}");
        // Nothing is left to remove, so a second pass removes nothing.
        assert!(find(&debug, &names()).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn a_missing_directory_has_nothing_and_a_file_that_cannot_go_is_not_counted() {
        assert!(find(Path::new("/nonexistent-agents-harness-dir"), &names()).is_empty());
        assert_eq!(remove(&[PathBuf::from("/nonexistent-agents-harness-dir/cli-aa")]), 0);
    }
}
