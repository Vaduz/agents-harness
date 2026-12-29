//! Building the targets: the checks before the build (the working tree, the tag's commit, the build tools), the flags that
//! make the bytes of the executable the same on any machine, and the build of one target.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::{BINARY, NO_TAG, PACKAGE, TARGET_DIR, zig_target};
use crate::devtools::release_rows::{Row, git, head, worktree_row};

/// The mise configuration that declares the build tools (zig and cargo-zigbuild).
const TOOLS_REL: &str = ".config/mise/conf.d/rust-dev.toml";

/// Flushes its own standard output and standard error before launching a child process (to keep the output in order).
fn flush_output() {
    let _ = std::io::stdout().flush();
    let _ = std::io::stderr().flush();
}

/// Launches `mise exec -- <argv>` at the clone root, and on success returns the standard output (surrounding whitespace
/// removed).
fn mise_exec(mise: &Path, root: &Path, argv: &[&str]) -> Option<String> {
    let out = Command::new(mise)
        .args(["exec", "--"])
        .args(argv)
        .current_dir(root)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// The rows for what is checked before the build (the working tree, the tag's commit, the build tools).
pub(super) fn preflight(root: &Path, mise: &Path, name: &str, no_tag: bool) -> Vec<Row> {
    let mut rows = vec![worktree_row(root)];
    let head_sha = git(root, &["rev-parse", "HEAD"]).1.trim().to_string();
    if no_tag {
        rows.push(Row::pass(format!(
            "tag の commit: チェックしていない（--no-tag。HEAD {} から作る）",
            head(&head_sha, 8)
        )));
    } else {
        let (found, sha) = git(
            root,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("refs/tags/{name}^{{commit}}"),
            ],
        );
        let sha = sha.trim().to_string();
        rows.push(if !found || sha.is_empty() {
            Row::fail(format!(
                "tag の commit: ローカルに {name} が無い（tag を作らずに確認するときは {NO_TAG}）"
            ))
        } else if sha != head_sha {
            Row::fail(format!(
                "tag の commit: {}（HEAD {} と違う。tag の commit を checkout してから実行する）",
                head(&sha, 8),
                head(&head_sha, 8)
            ))
        } else {
            Row::pass(format!("tag の commit: HEAD と同じ（{}）", head(&sha, 8)))
        });
    }
    for (label, argv) in [
        ("zig", &["zig", "version"][..]),
        ("cargo-zigbuild", &["cargo-zigbuild", "--version"][..]),
    ] {
        rows.push(match mise_exec(mise, root, argv) {
            Some(answer) if !answer.is_empty() => Row::pass(format!("{label}: {answer}")),
            _ => Row::fail(format!(
                "{label}: 起動できない（{TOOLS_REL} のツールを mise install でインストールする）"
            )),
        });
    }
    rows
}

/// The directory cargo keeps the downloaded crates in (`$CARGO_HOME`, or `$HOME/.cargo` when unset). None if neither is set.
pub(super) fn cargo_home() -> Option<PathBuf> {
    std::env::var_os("CARGO_HOME")
        .or_else(|| std::env::var_os("HOME").map(|home| Path::new(&home).join(".cargo").into_os_string()))
        .map(PathBuf::from)
}

/// The rustflags the build is given, in the form of `CARGO_ENCODED_RUSTFLAGS` (separated by 0x1f). They replace `RUSTFLAGS`,
/// so that the bytes of the executable do not depend on the environment of the machine that builds it
/// (→ docs/decisions/release.md#release-の資産は-cargo-zigbuild-で作り同じ-commit-から同じバイト列になる形にする).
///
/// - The paths of the downloaded crates (`<cargo_home>/registry/src`, and `<cargo_home>/git/checkouts` for a git dependency)
///   are embedded in the panic locations of the dependencies, so they are rewritten to fixed names.
/// - For apple-darwin, zig is given `-s`. The wrapper of cargo-zigbuild always passes `-g` to `zig cc`, so zig writes the debug map (the
///   N_OSO entries, which hold the names of the temporary directories of rustc) and calculates the LC_UUID, and with it the hash of the ad-hoc
///   signature, from it. Even though strip removes the entries later, the LC_UUID differs at every build.
fn rustflags(target: &str, cargo_home: Option<&Path>) -> String {
    let mut flags = Vec::new();
    if let Some(home) = cargo_home {
        for (place, fixed) in [("registry/src", REGISTRY_SRC), ("git/checkouts", GIT_CHECKOUTS)] {
            flags.push(format!("--remap-path-prefix={}={fixed}", home.join(place).display()));
        }
    }
    if target.ends_with("-apple-darwin") {
        flags.push("-Clink-arg=-s".to_string());
    }
    flags.join("\x1f")
}

/// What the paths of the downloaded crates are rewritten to.
const REGISTRY_SRC: &str = "/cargo/registry/src";
const GIT_CHECKOUTS: &str = "/cargo/git/checkouts";

/// Builds one target and returns the path of the resulting executable. A linux-gnu target is given to cargo-zigbuild with the
/// glibc version (`zig_target`); the output directory of cargo has the name without it.
pub(super) fn build(mise: &Path, root: &Path, target: &str) -> Result<PathBuf, String> {
    let target_dir = root.join(TARGET_DIR);
    println!("build: {target}");
    flush_output();
    let status = Command::new(mise)
        .args([
            "exec",
            "--",
            "cargo",
            "zigbuild",
            "--release",
            "--locked",
            "--target",
            &zig_target(target),
        ])
        .arg("--target-dir")
        .arg(&target_dir)
        .args(["-p", PACKAGE])
        .current_dir(root)
        .env_remove("RUSTFLAGS")
        .env("CARGO_ENCODED_RUSTFLAGS", rustflags(target, cargo_home().as_deref()))
        .status()
        .map_err(|err| format!("build: {target}（mise を起動できない: {err}）"))?;
    if !status.success() {
        let code = status.code().map_or("signal".to_string(), |code| code.to_string());
        return Err(format!("build: {target}（終了コード {code}）"));
    }
    let binary = target_dir.join(target).join("release").join(BINARY);
    if !binary.is_file() {
        return Err(format!("build: {target}（{} が無い）", binary.display()));
    }
    Ok(binary)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rustflags_rewrite_the_crate_path_and_strip_zig_only_for_darwin() {
        // The path of the downloaded crates is rewritten for every target, and zig is given -s only for apple-darwin.
        let home = Path::new("/home/someone/.cargo");
        let remap = "--remap-path-prefix=/home/someone/.cargo/registry/src=/cargo/registry/src\x1f\
                     --remap-path-prefix=/home/someone/.cargo/git/checkouts=/cargo/git/checkouts";
        assert_eq!(rustflags("x86_64-unknown-linux-gnu", Some(home)), remap);
        assert_eq!(
            rustflags("aarch64-apple-darwin", Some(home)),
            format!("{remap}\x1f-Clink-arg=-s")
        );
        // Without a place for the crates there is nothing to rewrite.
        assert_eq!(rustflags("aarch64-unknown-linux-gnu", None), "");
        assert_eq!(rustflags("aarch64-apple-darwin", None), "-Clink-arg=-s");
    }
}
