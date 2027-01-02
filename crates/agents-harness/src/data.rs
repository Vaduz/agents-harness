//! The bundled delivery data (the tracked files of src/agents_harness/ that build.rs copied to OUT_DIR/data).
//!
//! Paths are relative to src/agents_harness/. The development subcommand
//! `__bundled` lists all bundled paths and their sha256 (not shown in the `--help` table. docs/development.md#開発用のビルドと-bootstrap).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use include_dir::{Dir, DirEntry, include_dir};

use crate::sha256;

/// Returns, as a string literal, the location (relative to the repository root) where the data delivered by the harness repository (the package) is placed. It is a macro so that
/// `concat!` can build constant paths. Code that names this location goes through here or the 2 constants below (→
/// docs/decisions/architecture.md#届けるデータの置き場は移さず定数を-1-か所にする). build.rs and bootstrap (sh) cannot read the crate's
/// modules, so they hold the same value themselves.
macro_rules! package_dir {
    () => {
        "src/agents_harness"
    };
}
pub(crate) use package_dir;

/// Returns, as a string literal, the name of the harness repository on GitHub (`<owner>/<name>`). It is a macro so that `concat!` can build the tool name of the pin
/// (`github:<owner>/<name>`) from it. The pin and the rendering of the locations of files that are not delivered (`i18n::refs`) both name it, so it is held here, in a leaf.
macro_rules! repository {
    () => {
        "Vaduz/agents-harness"
    };
}
pub(crate) use repository;

/// The name of the harness repository on GitHub (`<owner>/<name>`).
pub const REPOSITORY: &str = repository!();

/// The location (relative to the repository root) where the data delivered by the harness repository is placed. Bundled paths are relative to it.
pub const PACKAGE_DIR: &str = package_dir!();
/// `PACKAGE_DIR` with a trailing `/`. The prefix for extracting a bundled path from a path relative to the repository root.
pub const PACKAGE_PREFIX: &str = concat!(package_dir!(), "/");

/// The name of the executable (the name of the CLI). Placed directly under the location of a pinned version. It is held
/// here, a leaf that reads no other module, because modules of every kind (the pin, the doctor, the rendering of messages) name
/// it (→ docs/decisions/architecture.md#module-の循環は共有部品を葉の置き場へ出して解く).
pub const EXECUTABLE: &str = "harness";

static DATA: Dir<'static> = include_dir!("$OUT_DIR/data");

/// The (path, content) of the bundled files. In path order.
pub fn files() -> Vec<(String, &'static [u8])> {
    let mut out = Vec::new();
    collect(&DATA, &mut out);
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn collect(dir: &'static Dir<'static>, out: &mut Vec<(String, &'static [u8])>) {
    for entry in dir.entries() {
        match entry {
            DirEntry::Dir(sub) => collect(sub, out),
            DirEntry::File(file) => out.push((file.path().to_string_lossy().replace('\\', "/"), file.contents())),
        }
    }
}

/// The content of a bundled file (a path relative to src/agents_harness/). None if absent.
pub fn get(path: &str) -> Option<&'static [u8]> {
    DATA.get_file(path).map(include_dir::File::contents)
}

/// Reads the content of a bundled file as UTF-8. None if absent or unreadable.
pub fn text(path: &str) -> Option<&'static str> {
    get(path).and_then(|bytes| std::str::from_utf8(bytes).ok())
}

/// All tracked paths of the package (without content. The list build.rs wrote).
pub fn package_paths() -> Vec<&'static str> {
    static LIST: &str = include_str!(concat!(env!("OUT_DIR"), "/package-files.txt"));
    LIST.lines().filter(|line| !line.is_empty()).collect()
}

/// `__bundled`: lists all bundled files in the form "sha256  path" (the same form as sha256sum).
pub fn print_bundled() -> i32 {
    for (path, contents) in files() {
        println!("{}  {path}", sha256::hex(contents));
    }
    0
}

/// Moves the modification time of a file written to the location that a development subcommand bundles to after the build that produced this executable
/// (→ docs/decisions/devtools.md#生成物を書き直したら時刻が-build-より前に戻らないよう進める). cargo reruns build.rs only when an input's time is newer than the time build.rs was launched (the time of `run/stdout` next to OUT_DIR),
/// and bootstrap rebuilds only when a file is newer than the executable. If a file is written right after the clock was set back, its
/// time falls before the build, and both miss the rewrite, so the bundle stays stale. If the time is already later than both, nothing is done. When it could
/// not be advanced, only the reason is printed, and the write is not undone.
pub fn stamp_after_build(path: &Path) {
    let mut references = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        references.extend(build_outputs(&exe));
        references.push(exe);
    }
    if let Err(err) = stamp_after(path, &references) {
        eprintln!(
            "{} の時刻を進められない: {err}（build し直しで同梱し直すには、touch してから build する）",
            path.display()
        );
    }
}

/// The `run/stdout` files of build.rs that cargo placed for the executable `exe` (`<profile>/build/agents-harness/<hash>/run/stdout`, the layout of cargo 1.100).
/// An executable cargo placed in the profile directory (`<profile>/harness`) finds them under its own directory; the unit-test executable, which cargo 1.100 builds inside
/// `<profile>/build/agents-harness/<hash>/out/`, finds them among the sibling directories of its own. They are found from the path of the running executable, not from
/// `env!("OUT_DIR")`, which would embed the absolute path of the build location in the executable and make the bytes depend on where it was built
/// (→ docs/decisions/release.md#release-の資産は-cargo-zigbuild-で作り同じ-commit-から同じバイト列になる形にする).
fn build_outputs(exe: &Path) -> Vec<PathBuf> {
    let name_is = |dir: &Path, name: &str| dir.file_name().is_some_and(|found| found == name);
    let mut found = Vec::new();
    for dir in exe.ancestors().skip(1).take(4) {
        let own = if name_is(dir, "agents-harness") && dir.parent().is_some_and(|parent| name_is(parent, "build")) {
            dir.to_path_buf()
        } else {
            dir.join("build/agents-harness")
        };
        let Ok(entries) = fs::read_dir(own) else {
            continue;
        };
        for entry in entries.flatten() {
            let output = entry.path().join("run/stdout");
            if !found.contains(&output) {
                found.push(output);
            }
        }
    }
    found
}

/// If the time of `path` is at or before that of any of `references` (only those that exist), sets it to 1 second after the latest of them. true if advanced.
fn stamp_after(path: &Path, references: &[PathBuf]) -> io::Result<bool> {
    let Some(floor) = references
        .iter()
        .filter_map(|reference| fs::metadata(reference).and_then(|meta| meta.modified()).ok())
        .max()
    else {
        return Ok(false);
    };
    let file = fs::OpenOptions::new().write(true).open(path)?;
    if file.metadata()?.modified()? > floor {
        return Ok(false);
    }
    file.set_modified(floor + Duration::from_secs(1))?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::time::{Duration, SystemTime};

    use crate::tempdir::TempDir;

    /// Whether `out_dir` (OUT_DIR) is in the layout cargo uses from 1.100: `<profile>/build/agents-harness/<hash>/out`. The layout before 1.100 is
    /// `<profile>/build/agents-harness-<hash>/out`. The tests below read build.rs's output at the 1.100 location only
    /// (→ docs/decisions/release.md#release-の資産は-cargo-zigbuild-で作り同じ-commit-から同じバイト列になる形にする), so another cargo makes them fail with no sign of why.
    fn in_pinned_layout(out_dir: &Path) -> bool {
        // From the end: out, the hash directory (any name), agents-harness, build.
        let names: Vec<_> = out_dir
            .components()
            .rev()
            .take(4)
            .map(std::path::Component::as_os_str)
            .collect();
        matches!(names[..], [out, _, own, build] if out == "out" && own == "agents-harness" && build == "build")
    }

    /// Fails with the cause and the command if this test executable was not built by a cargo with that layout (the one mise pins). Called first by the tests that read build.rs's output.
    fn require_pinned_layout() {
        let out_dir = Path::new(env!("OUT_DIR"));
        assert!(
            in_pinned_layout(out_dir),
            "the output location of build.rs ({}) is not in the layout of cargo 1.100 or later (<profile>/build/agents-harness/<hash>/out). mise pins the cargo of this repository. Run it with `mise exec -- cargo test` (cargo run without mise is a different version with a different layout)",
            out_dir.display()
        );
    }

    #[test]
    fn pinned_layout_is_told_from_the_one_before_cargo_1_100() {
        // The layout of cargo 1.100.0 (measured with cargo 1.100.0, 2026-12-06).
        assert!(in_pinned_layout(Path::new(
            "/w/target/debug/build/agents-harness/2a28ac14a1738826/out"
        )));
        assert!(in_pinned_layout(Path::new(
            "/w/target/x86_64-unknown-linux-gnu/release/build/agents-harness/2a28ac14a1738826/out"
        )));
        // Example that fails: the layout of cargo 1.99.1 (measured with cargo 1.99.1, 2026-12-06), and a path that is not a build location at all.
        assert!(!in_pinned_layout(Path::new(
            "/w/target/debug/build/agents-harness-2a28ac14a1738826/out"
        )));
        assert!(!in_pinned_layout(Path::new(
            "/w/target/debug/build/ring/2a28ac14a1738826/out"
        )));
        assert!(!in_pinned_layout(Path::new(
            "/w/target/debug/build/agents-harness/2a28ac14a1738826/run"
        )));
        assert!(!in_pinned_layout(Path::new("/out")));
    }

    /// The `run/stdout` that cargo placed next to OUT_DIR (`<hash>/out`) for build.rs: its standard output.
    fn build_output_path() -> PathBuf {
        Path::new(env!("OUT_DIR")).with_file_name("run/stdout")
    }

    /// The standard output of build.rs.
    fn build_output() -> Option<String> {
        std::fs::read_to_string(build_output_path()).ok()
    }

    /// The path of this clone's git index. None if git cannot be launched.
    fn git_index() -> Option<PathBuf> {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let out = Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["rev-parse", "--git-path", "index"])
            .output()
            .ok()
            .filter(|out| out.status.success())?;
        let path = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
        Some(if path.is_absolute() { path } else { repo.join(path) })
    }

    /// Whether the output of build.rs passes `path` to cargo as a condition for rerunning (paths are compared by their real paths).
    fn watches(output: &str, path: &Path) -> bool {
        let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        let want = real(path);
        output
            .lines()
            .filter_map(|line| line.strip_prefix("cargo::rerun-if-changed="))
            .any(|given| real(Path::new(given)) == want)
    }

    #[test]
    fn build_script_watches_the_git_index() {
        // The bundled files are decided by the git index, so build.rs passes the index to cargo as a rerun condition. Without it, a file that has existed since before the previous
        // build is not re-bundled by just git add
        // (→ docs/decisions/devtools.md#同梱ファイルの変更は-git-の-index-も見て-build-を回し直す). Not checked on a machine without git.
        let Some(index) = git_index() else {
            crate::not_run::case(
                "git names no index for this source tree",
                "the rerun condition of the build",
            );
            return;
        };
        require_pinned_layout();
        let output = build_output().expect("no output of build.rs");
        assert!(
            watches(&output, &index),
            "build.rs does not pass the git index ({}) as a rerun condition:\n{output}",
            index.display()
        );
        // Example that fails: output with the index line removed. The line of the location's directory alone does not pick up changes to the index.
        let without: Vec<&str> = output.lines().filter(|line| !watches(line, &index)).collect();
        assert!(without.len() < output.lines().count());
        assert!(!watches(&without.join("\n"), &index));
    }

    #[test]
    fn build_outputs_find_the_output_that_cargo_placed() {
        // The stamp must not embed the build location (env!("OUT_DIR")) in the executable, so it finds the `run/stdout` of build.rs from the path of the
        // running executable. It has to find the one cargo placed (the one next to OUT_DIR), or the stamp has nothing to compare with and does nothing
        // (→ docs/decisions/release.md#release-の資産は-cargo-zigbuild-で作り同じ-commit-から同じバイト列になる形にする).
        require_pinned_layout();
        let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        let placed = real(&build_output_path());
        let found: Vec<PathBuf> = super::build_outputs(&std::env::current_exe().unwrap())
            .iter()
            .map(|path| real(path))
            .collect();
        assert!(found.contains(&placed), "{} is not in {found:?}", placed.display());
        // Example that does not fail: an executable outside a built clone has no output to find.
        let scratch = TempDir::new("agents-harness-outputs-").unwrap();
        assert!(super::build_outputs(&scratch.path.join("harness")).is_empty());
        // Only the directories of this crate count: the outputs of other packages are not taken.
        let release = scratch.path.join("release");
        fs::create_dir_all(release.join("build/agents-harness/1a2b/run")).unwrap();
        fs::create_dir_all(release.join("build/ring/3c4d/run")).unwrap();
        fs::write(release.join("build/agents-harness/1a2b/run/stdout"), "x").unwrap();
        fs::write(release.join("build/ring/3c4d/run/stdout"), "x").unwrap();
        assert_eq!(
            super::build_outputs(&release.join("harness")),
            vec![release.join("build/agents-harness/1a2b/run/stdout")]
        );
        // The unit-test executable cargo 1.100 builds inside `build/agents-harness/<hash>/out/` finds the output of the sibling directory.
        fs::create_dir_all(release.join("build/agents-harness/5e6f/out")).unwrap();
        assert!(
            super::build_outputs(&release.join("build/agents-harness/5e6f/out/harness-5e6f"))
                .contains(&release.join("build/agents-harness/1a2b/run/stdout"))
        );
    }

    fn set_time(path: &Path, at: SystemTime) {
        fs::OpenOptions::new()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(at)
            .unwrap();
    }

    fn time_of(path: &Path) -> SystemTime {
        fs::metadata(path).unwrap().modified().unwrap()
    }

    #[test]
    fn stamp_moves_a_file_written_before_the_build_past_it() {
        // A file written right after the clock was set back has a time at or before the build (the time build.rs was launched, and the executable), so both cargo and
        // bootstrap miss the rewrite
        // (→ docs/decisions/devtools.md#生成物を書き直したら時刻が-build-より前に戻らないよう進める). After writing, advance it to later than that time.
        let scratch = TempDir::new("agents-harness-stamp-").unwrap();
        let output = scratch.path.join("output");
        let exe = scratch.path.join("harness");
        let written = scratch.path.join("harness-template.toml");
        for path in [&output, &exe, &written] {
            fs::write(path, "x\n").unwrap();
        }
        let missing = scratch.path.join("missing");
        let references = [output.clone(), exe.clone(), missing.clone()];
        let build = SystemTime::now() - Duration::from_secs(60);
        set_time(&output, build);
        set_time(&exe, build - Duration::from_secs(1));
        // Example that fails: written after build.rs was launched, but the clock was set back about 2 seconds in between (the time is at or before the output of build.rs).
        set_time(&written, build - Duration::from_millis(950));
        assert!(time_of(&written) <= time_of(&output));
        assert!(super::stamp_after(&written, &references).unwrap());
        assert!(time_of(&written) > time_of(&output));
        assert_eq!(fs::read_to_string(&written).unwrap(), "x\n");
        // The same time is also missed (cargo reruns only when newer), so advance it.
        set_time(&written, build);
        assert!(super::stamp_after(&written, &references).unwrap());
        assert!(time_of(&written) > time_of(&output));
        // If the executable is newer, make it later than that (bootstrap builds only when newer than the executable).
        set_time(&exe, build + Duration::from_secs(5));
        set_time(&written, build + Duration::from_secs(3));
        assert!(super::stamp_after(&written, &references).unwrap());
        assert!(time_of(&written) > time_of(&exe));
        // Example that does not fail: if it is already later than both, do not move it.
        let later = build + Duration::from_secs(30);
        set_time(&written, later);
        assert!(!super::stamp_after(&written, &references).unwrap());
        assert_eq!(time_of(&written), later);
        // Without any reference (an executable outside the built clone), do nothing.
        set_time(&written, build - Duration::from_secs(2));
        assert!(!super::stamp_after(&written, std::slice::from_ref(&missing)).unwrap());
        assert_eq!(time_of(&written), build - Duration::from_secs(2));
    }
}
