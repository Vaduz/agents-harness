//! Decision table for release-assets
//! (→ docs/decisions/release.md#release-の資産は-cargo-zigbuild-で作り同じ-commit-から同じバイト列になる形にする). It holds failing examples and passing examples in pairs
//! (→ src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ).
//!
//! It builds a git clone in the harness form in a temporary directory, and places on PATH only a fake mise (it records
//! the arguments it is called with, answers `cargo tree`, `cargo metadata` and `rustc --print sysroot` for one fake
//! dependency, answers `zig env` and writes the manifests of the glibc probe of a fake zig, and for `exec -- cargo zigbuild` only places under `--target-dir` an sh that answers the version) and symlinks to real tools such as tar, gzip and sha256sum. It uses neither build nor the
//! network. The pairs for the rules of the tar.gz content (the set of files, owner, time, name) are unit tests in
//! src/devtools/release_assets/archive.rs, and those of the list of third-party notices are in
//! src/devtools/release_assets/licenses/tests.rs, and those of the glibc step in src/devtools/release_assets/licenses/glibc/tests.rs.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use common::{Scratch, fake_bin, run_isolated, text};

const TARGETS: [&str; 3] = [
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
    "aarch64-apple-darwin",
];
/// What cargo-zigbuild is given for a target: a linux-gnu target gets the pinned glibc version, the others are as they are.
fn zig(target: &str) -> String {
    if target.ends_with("-linux-gnu") {
        format!("{target}.2.17")
    } else {
        target.to_string()
    }
}
const WHO: [&str; 4] = [
    "-c",
    "user.email=release-assets@example.invalid",
    "-c",
    "user.name=release-assets",
];
/// The tools that the fake mise uses and the tools that release-assets launches (placed as symlinks in the PATH
/// location).
const TOOLS: [&str; 6] = ["git", "tar", "gzip", "sha256sum", "mkdir", "chmod"];
/// The fake mise. It appends the arguments it is called with, one line at a time, to `$FAKE_LOG`. If `FAKE_NO_ZIG` is
/// not empty, zig cannot be launched. The build of the target in `FAKE_FAIL_TARGET` (as cargo-zigbuild is given it) fails with 101.
/// The built harness answers `agents-harness $FAKE_VERSION`. Like cargo, it puts the output of `<triple>.<glibc>` in `<triple>`; the one
/// for linux-gnu holds the version names `GLIBC_2.2.5` and `GLIBC_$FAKE_GLIBC` (default 2.17) between NULs after an `exit 0` (the shell stops before them), as a dynamic executable does.
/// Every one also holds the names of the libc it links and the `malloc` it imports; with `FAKE_OWN_MALLOC` not empty it holds only `free`, as a static executable that carries its own libc does.
const FAKE_MISE: &str = r#"printf '%s\n' "$*" >> "$FAKE_LOG"
[ "$1" = exec ] && [ "$2" = -- ] || exit 2
shift 2
case "$1" in
  zig) [ -z "$FAKE_NO_ZIG" ] || exit 1; echo 0.15.2 ;;
  cargo-zigbuild) echo 'cargo-zigbuild 0.23.4' ;;
  rustc) printf '%s\n' "$FAKE_SYSROOT" ;;
  env)
    if [ "$2 $3" = "zig env" ]; then printf '    .lib_dir = "%s",\n' "$FAKE_ZIGLIB"; exit 0; fi
    cache=${2#ZIG_GLOBAL_CACHE_DIR=}
    mkdir -p "$cache/h"
    case "$*" in *"-target aarch64"*) printf '\004libc/glibc/sysdeps/aarch64/start-2.33.S\0\004libc/glibc/include/errno.h\0' > "$cache/h/start" ;; esac
    printf '\004libc/glibc/stdlib/atexit.c\0' > "$cache/h/other"
    ;;
  cargo)
    case "$2" in
      tree) printf 'agents-harness v1.0.0|\nfake-dep v1.0.0|MIT\n'; [ -z "$FAKE_NEW_DEP" ] || printf 'fake-new v2.0.0|MIT\n'; exit 0 ;;
      metadata) printf '{"packages":[{"name":"fake-dep","version":"1.0.0","manifest_path":"%s/Cargo.toml"},{"name":"fake-new","version":"2.0.0","manifest_path":"%s/Cargo.toml"}]}\n' "$FAKE_DEP" "$FAKE_DEP"; exit 0 ;;
    esac
    target=; dir=
    while [ $# -gt 0 ]; do
      case "$1" in --target) target=$2; shift ;; --target-dir) dir=$2; shift ;; esac
      shift
    done
    [ "$target" != "$FAKE_FAIL_TARGET" ] || exit 101
    triple=${target%%.*}
    mkdir -p "$dir/$triple/release"
    printf '#!/bin/sh\necho "agents-harness %s"\nexit 0\n# %s\n' "$FAKE_VERSION" "$target" > "$dir/$triple/release/harness"
    case "$triple" in *-linux-gnu) printf '\0GLIBC_2.2.5\0GLIBC_%s\0' "${FAKE_GLIBC:-2.17}" >> "$dir/$triple/release/harness" ;; esac
    if [ -z "$FAKE_OWN_MALLOC" ]; then
      case "$triple" in
        *-linux-*) printf '\0libc.so.6\0malloc\0free\0mallopt\0' >> "$dir/$triple/release/harness" ;;
        *-apple-darwin) printf '\0/usr/lib/libSystem.B.dylib\0_malloc\0' >> "$dir/$triple/release/harness" ;;
      esac
    else
      printf '\0free\0' >> "$dir/$triple/release/harness"
    fi
    chmod 755 "$dir/$triple/release/harness"
    ;;
  *) exit 127 ;;
esac"#;

/// A temporary clone (`<scratch>/work`), the PATH location (`<scratch>/tools`), and the record of the fake mise.
struct Tree {
    scratch: Scratch,
    work: PathBuf,
    tools: PathBuf,
    log: PathBuf,
}

/// Launches git with a fixed author, without reading the user's git settings.
fn g(root: &Path, args: &[&str]) -> String {
    let done = Command::new("git")
        .args(WHO)
        .args(args)
        .current_dir(root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .expect("git");
    assert!(done.status.success(), "git {args:?}: {}", text(&done.stderr));
    text(&done.stdout)
}

/// The real tool resolved from this test's PATH.
fn real_tool(name: &str) -> PathBuf {
    std::env::var_os("PATH")
        .and_then(|path| {
            std::env::split_paths(&path)
                .map(|dir| dir.join(name))
                .find(|path| path.is_file())
        })
        .unwrap_or_else(|| panic!("{name} is missing"))
}

const LIST: &str = "crates/agents-harness/src/devtools/release_assets/licenses.toml";
/// The files of the fake zig's lib directory, as (path, contents), and the digests the `[glibc]` section holds for them.
const ZIG_FILES: [(&str, &str); 3] = [
    ("libc/glibc/sysdeps/aarch64/start-2.33.S", "fake start\n"),
    ("libc/glibc/include/errno.h", "fake header\n"),
    ("libc/glibc/stdlib/atexit.c", "fake atexit\n"),
];
const GLIBC_SECTION: &str = "[glibc]\nfloor = \"2.17\"\nstart_source = \"46dd47d1b8a20fd1fea7439451d9751fa12264a80bb61974b45451be98eedb8b\"\nother_sources = \"347b75910719a78acf896811822b67b11757b2f04669e4f60863e9ab81dcbd71\"\n";
const TOOLS_FILE: &str = ".config/mise/conf.d/rust-dev.toml";

/// Writes into the clone what the notices are made from (our licence, the list, the tool declarations) and, beside the
/// clone, the fake dependency and sysroot. Returns the paths to commit.
fn write_notice_sources(work: &Path) -> [&'static str; 3] {
    let write = |path: PathBuf, text: &str| {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    };
    write(work.join("LICENSE"), "our licence\n");
    write(
        work.join(LIST),
        "[toolchain]\nrust = \"1.0.0\"\nzig = \"0.1.0\"\n[[crate]]\nname = \"fake-dep\"\nversion = \"1.0.0\"\nlicense = \"MIT\"\nfiles = [\"LICENSE\"]\n[[other]]\nname = \"fake-start\"\nlicense = \"LGPL-2.1-or-later\"\ntargets = [\"aarch64-unknown-linux-gnu\"]\nnotice = \"fake start notice\"\n",
    );
    let list = fs::read_to_string(work.join(LIST)).unwrap();
    write(work.join(LIST), &format!("{list}{GLIBC_SECTION}"));
    write(work.join(TOOLS_FILE), "[tools]\nrust = \"1.0.0\"\nzig = \"0.1.0\"\n");
    let beside = work.parent().unwrap();
    for (path, contents) in ZIG_FILES {
        write(beside.join("ziglib").join(path), contents);
    }
    write(beside.join("dep/LICENSE"), "licence of fake-dep\n");
    write(
        beside.join("sysroot/share/doc/rust/COPYRIGHT-library.html"),
        "<p>std notices</p>\n",
    );
    ["LICENSE", LIST, TOOLS_FILE]
}

/// Builds, in one commit, a clone in the harness form (the name in crates/agents-harness/Cargo.toml). If `harness` is false, it uses a different name.
fn tree(harness: bool) -> Tree {
    let scratch = Scratch::new("release-assets");
    let work = scratch.path.join("work");
    fs::create_dir_all(&work).unwrap();
    g(&work, &["init", "-q", "-b", "main"]);
    let name = if harness { "agents-harness" } else { "other" };
    fs::create_dir_all(work.join(common::HARNESS_MARKER).parent().unwrap()).unwrap();
    fs::write(
        work.join(common::HARNESS_MARKER),
        format!("[package]\nname = \"{name}\"\nversion = \"1.0.0\"\n"),
    )
    .unwrap();
    fs::write(work.join(".gitignore"), "/target/\n").unwrap();
    let added = write_notice_sources(&work);
    g(&work, &["add", "--", common::HARNESS_MARKER, ".gitignore"]);
    for path in added {
        g(&work, &["add", "--", path]);
    }
    g(&work, &["commit", "-q", "-m", "base"]);
    let tools = scratch.path.join("tools");
    fs::create_dir_all(&tools).unwrap();
    for name in TOOLS {
        std::os::unix::fs::symlink(real_tool(name), tools.join(name)).unwrap();
    }
    fake_bin(&tools, "mise", FAKE_MISE);
    let log = scratch.path.join("mise.log");
    Tree {
        scratch,
        work,
        tools,
        log,
    }
}

/// Launches release-assets inside the clone. `fake` is the variables passed to the fake mise (default: version 1.0.0,
/// zig present, no failing target).
fn release_assets(tree: &Tree, args: &[&str], fake: &[(&str, &str)]) -> Output {
    let mut argv = vec!["release-assets"];
    argv.extend_from_slice(args);
    let mut env = vec![
        ("PATH", tree.tools.display().to_string()),
        ("HOME", tree.scratch.path.display().to_string()),
        ("FAKE_LOG", tree.log.display().to_string()),
        ("FAKE_VERSION", "1.0.0".to_string()),
        ("FAKE_NO_ZIG", String::new()),
        ("FAKE_FAIL_TARGET", String::new()),
        ("FAKE_NEW_DEP", String::new()),
        ("FAKE_DEP", tree.scratch.path.join("dep").display().to_string()),
        ("FAKE_SYSROOT", tree.scratch.path.join("sysroot").display().to_string()),
        ("FAKE_ZIGLIB", tree.scratch.path.join("ziglib").display().to_string()),
    ];
    for (key, value) in fake {
        env.retain(|(other, _)| other != key);
        env.push((key, value.to_string()));
    }
    run_isolated(&tree.work, &argv, &env)
}

/// The lines of arguments that the fake mise received. The glibc probe names temporary directories, so only its target
/// is kept.
fn calls(tree: &Tree) -> Vec<String> {
    fs::read_to_string(&tree.log)
        .unwrap_or_default()
        .lines()
        .map(|line| match line.strip_prefix("exec -- env ZIG_GLOBAL_CACHE_DIR=") {
            Some(rest) => {
                let target = rest
                    .split(' ')
                    .skip_while(|word| *word != "-target")
                    .nth(1)
                    .unwrap_or("");
                format!("exec -- env … zig cc -target {target}")
            }
            None => line.to_string(),
        })
        .collect()
}

fn build_call(tree: &Tree, target: &str) -> String {
    format!(
        "exec -- cargo zigbuild --release --locked --target {} --target-dir {} -p agents-harness",
        zig(target),
        tree.work.join("target").display()
    )
}

/// The calls made before the build: the two tools, then for each target the dependency tree, the metadata and the
/// sysroot, and, when a linux-gnu target is among them, the measurement of glibc on both linux-gnu targets.
fn preflight_calls(targets: &[&str]) -> Vec<String> {
    let mut calls = vec![
        "exec -- zig version".to_string(),
        "exec -- cargo-zigbuild --version".to_string(),
    ];
    for target in targets {
        calls.push(format!(
            "exec -- cargo tree --locked -p agents-harness -e normal,no-proc-macro --target {target} --prefix none -f {{p}}|{{l}}"
        ));
        calls.push(format!(
            "exec -- cargo metadata --locked --format-version 1 --filter-platform {target}"
        ));
        calls.push("exec -- rustc --print sysroot".to_string());
    }
    if targets.iter().any(|target| target.ends_with("-linux-gnu")) {
        calls.push("exec -- env zig env".to_string());
        for arch in ["x86_64", "aarch64"] {
            calls.push(format!("exec -- env … zig cc -target {arch}-linux-gnu.2.17"));
        }
    }
    calls
}

fn assets_dir(tree: &Tree, name: &str) -> PathBuf {
    tree.work.join("target").join("release-assets").join(name)
}

/// The names of the files in the asset location (sorted). Empty if the location does not exist.
fn listed(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir).map_or_default(|entries| {
        entries
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect()
    });
    names.sort();
    names
}

fn expected_files() -> Vec<String> {
    let mut names: Vec<String> = TARGETS
        .iter()
        .flat_map(|target| {
            [
                format!("harness-{target}.tar.gz"),
                format!("harness-{target}.tar.gz.sha256"),
            ]
        })
        .collect();
    names.sort();
    names
}

fn output(done: &Output) -> String {
    format!("{}{}", text(&done.stdout), text(&done.stderr))
}

/// The answer (standard output) of a real tool.
fn tool(program: &str, args: &[&str], cwd: &Path) -> String {
    let done = Command::new(program)
        .args(args)
        .current_dir(cwd)
        .env("TZ", "UTC")
        .output()
        .expect(program);
    assert!(done.status.success(), "{program} {args:?}: {}", text(&done.stderr));
    text(&done.stdout)
}

// Passing example: if the tag's commit is HEAD, it builds all targets and writes the assets and checksums, and making
// them twice gives the same bytes.
#[test]
fn tagged_head_writes_reproducible_assets() {
    let tree = tree(true);
    g(&tree.work, &["tag", "-a", "v1.0.0", "-m", "v1.0.0"]);
    let done = release_assets(&tree, &["v1.0.0"], &[]);
    let out = output(&done);
    assert_eq!(done.status.code(), Some(0), "{out}");
    let mut want_calls = preflight_calls(&TARGETS);
    want_calls.extend(TARGETS.iter().map(|target| build_call(&tree, target)));
    assert_eq!(calls(&tree), want_calls);
    let dir = assets_dir(&tree, "v1.0.0");
    assert_eq!(listed(&dir), expected_files());
    assert_reports_the_head_check_and_versions(&out);
    let time: u64 = g(&tree.work, &["log", "-1", "--format=%ct"]).trim().parse().unwrap();
    for target in TARGETS {
        assert_tar_gz_metadata_and_checksum(&dir, target, time);
    }
    let first = read_assets(&dir);
    assert_gzip_headers_have_no_name_or_time(&first);
    // The previous content is deleted before writing.
    fs::write(dir.join("stale.txt"), "x").unwrap();
    let again = release_assets(&tree, &["v1.0.0"], &[]);
    assert_eq!(again.status.code(), Some(0), "{}", output(&again));
    assert_eq!(listed(&dir), expected_files());
    let second = read_assets(&dir);
    assert!(first == second, "the tar.gz bytes built from the same commit differ");
    assert!(
        first[0] != first[1],
        "the tar.gz files of the 2 targets are identical (not built per target)"
    );
    assert_eq!(
        g(&tree.work, &["status", "--porcelain"]),
        "",
        "the clone was left dirty"
    );
}

/// The output tells that the tag's commit is HEAD and what the built binaries answered for the version.
fn assert_reports_the_head_check_and_versions(out: &str) {
    assert!(out.contains("✓ tag の commit: HEAD と同じ（"), "{out}");
    assert!(out.contains("release-assets: v1.0.0 のアセットを書いた"), "{out}");
    if cfg!(any(target_arch = "x86_64", target_arch = "aarch64")) {
        assert!(out.contains("✓ バージョンの答え（"), "{out}");
        assert!(out.contains("）: agents-harness 1.0.0\n"), "{out}");
    }
    let expected_host = if cfg!(target_os = "macos") {
        "apple-darwin"
    } else {
        "unknown-linux-gnu"
    };
    assert!(
        out.contains(&format!(
            "バージョンの答え（{}-{expected_host}）",
            std::env::consts::ARCH
        )),
        "{out}"
    );
}

/// One target's tar.gz is readable by both BSD and GNU tar and has the fixed metadata, and its .sha256 is in the
/// sha256sum form.
fn assert_tar_gz_metadata_and_checksum(dir: &Path, target: &str, time: u64) {
    let asset = format!("harness-{target}.tar.gz");
    // It checks that both BSD and GNU tar can read it, and the fixed metadata.
    //
    // The aarch64 Linux archive also has the source of the glibc start code.
    let with_start = target == "aarch64-unknown-linux-gnu";
    let mut names = vec![
        "harness",
        "LICENSE",
        "THIRD-PARTY-LICENSES.txt",
        "RUST-STD-COPYRIGHT.html",
    ];
    names.extend(with_start.then_some("GLIBC-START-SOURCE.txt"));
    assert_eq!(tool("tar", &["-tzf", &asset], dir).lines().collect::<Vec<_>>(), names);
    let member = |name: &str| tool("tar", &["-xzOf", &asset, name], dir);
    assert_eq!(member("LICENSE"), "our licence\n");
    assert_eq!(member("RUST-STD-COPYRIGHT.html"), "<p>std notices</p>\n");
    let third = member("THIRD-PARTY-LICENSES.txt");
    assert!(
        third.contains("- fake-dep 1.0.0 (MIT)") && third.contains("licence of fake-dep"),
        "{third}"
    );
    let head = third.split("Components:").next().unwrap();
    assert_eq!(head.contains("fake start notice"), with_start, "{third}");
    if with_start {
        let source = member("GLIBC-START-SOURCE.txt");
        for (path, contents) in &ZIG_FILES[..2] {
            assert!(
                source.contains(&format!("\n{path}\n{}\n\n{contents}", "-".repeat(78))),
                "{source}"
            );
        }
        assert!(!source.contains("fake atexit"), "{source}");
    }
    let unpacked = Command::new("gzip")
        .args(["-dc", &asset])
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(unpacked.status.success());
    let header = &unpacked.stdout[..512];
    let number = |start: usize, end: usize| {
        u64::from_str_radix(std::str::from_utf8(&header[start..end]).unwrap().trim_matches('\0'), 8).unwrap()
    };
    assert_eq!(number(100, 108), 0o755);
    assert_eq!(number(108, 116), 0);
    assert_eq!(number(116, 124), 0);
    assert_eq!(number(136, 148), time);
    // .sha256 is in the sha256sum form and holds the sha256 of that tar.gz.
    let line = fs::read_to_string(dir.join(format!("{asset}.sha256"))).unwrap();
    assert_eq!(line, tool("sha256sum", &[&asset], dir));
    assert!(line.ends_with(&format!("  {asset}\n")), "{line}");
}

/// The bytes of every target's tar.gz, in the order of TARGETS.
fn read_assets(dir: &Path) -> Vec<Vec<u8>> {
    TARGETS
        .iter()
        .map(|target| fs::read(dir.join(format!("harness-{target}.tar.gz"))).unwrap())
        .collect()
}

/// The gzip header has neither the original name (FLG of FNAME) nor the time (MTIME) (gzip -n). If the two runs fall in
/// the same second, comparing the byte sequences alone would miss a time leaking in, so the header is looked at
/// directly.
fn assert_gzip_headers_have_no_name_or_time(assets: &[Vec<u8>]) {
    for bytes in assets {
        assert_eq!(&bytes[..3], &[0x1f, 0x8b, 8], "not in gzip format");
        assert_eq!(bytes[3] & 0x08, 0, "the gzip header has the original name");
        assert_eq!(&bytes[4..8], &[0, 0, 0, 0], "the gzip header has a timestamp");
    }
}

// Passing example: with `--target`, only the given targets are built and written (in the order of TARGETS, whatever the
// order given), and the clone's other files and the content checks stay the same.
#[test]
fn target_flag_builds_only_the_given_targets() {
    let tree = tree(true);
    g(&tree.work, &["tag", "-a", "v1.0.0", "-m", "v1.0.0"]);
    let done = release_assets(
        &tree,
        &[
            "v1.0.0",
            "--target",
            "aarch64-apple-darwin",
            "--target",
            "x86_64-unknown-linux-gnu",
        ],
        &[],
    );
    let out = output(&done);
    assert_eq!(done.status.code(), Some(0), "{out}");
    let picked = ["x86_64-unknown-linux-gnu", "aarch64-apple-darwin"];
    let mut want_calls = preflight_calls(&picked);
    want_calls.extend(picked.iter().map(|target| build_call(&tree, target)));
    assert_eq!(calls(&tree), want_calls);
    let mut want_files: Vec<String> = picked
        .iter()
        .flat_map(|target| {
            [
                format!("harness-{target}.tar.gz"),
                format!("harness-{target}.tar.gz.sha256"),
            ]
        })
        .collect();
    want_files.sort();
    assert_eq!(listed(&assets_dir(&tree, "v1.0.0")), want_files);
    assert!(out.contains("Release に付けるのは tar.gz の 2 つ"), "{out}");
}

// Passing example: when this machine's target is left out by `--target`, the version answer is not run, and it still
// gives 0 (the other targets are written).
#[test]
fn target_flag_leaving_out_this_machine_skips_the_version_answer() {
    let host = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => "x86_64-unknown-linux-gnu",
        ("linux", "aarch64") => "aarch64-unknown-linux-gnu",
        ("macos", "aarch64") => "aarch64-apple-darwin",
        _ => return,
    };
    let other = TARGETS.iter().find(|target| **target != host).unwrap();
    let tree = tree(true);
    g(&tree.work, &["tag", "-a", "v1.0.0", "-m", "v1.0.0"]);
    let done = release_assets(&tree, &["v1.0.0", "--target", other], &[]);
    let out = output(&done);
    assert_eq!(done.status.code(), Some(0), "{out}");
    assert!(
        out.contains(&format!(
            "✓ バージョンの答え: 起動していない（このマシンの target {host} は --target で除外した）"
        )),
        "{out}"
    );
    assert!(!out.contains("）: agents-harness"), "{out}");
}

// Passing example: --no-tag does not look up a tag and builds from HEAD. It does not check the version against the tag
// and only outputs the answer.
#[test]
fn no_tag_builds_from_head() {
    let tree = tree(true);
    let done = release_assets(&tree, &["v1.0.0-rc.1", "--no-tag"], &[("FAKE_VERSION", "0.3.4")]);
    let out = output(&done);
    assert_eq!(done.status.code(), Some(0), "{out}");
    assert!(
        out.contains("✓ tag の commit: チェックしていない（--no-tag。HEAD "),
        "{out}"
    );
    if cfg!(any(target_arch = "x86_64", target_arch = "aarch64")) {
        assert!(
            out.contains("）: agents-harness 0.3.4（--no-tag なので名前と比較していない）"),
            "{out}"
        );
    }
    assert_eq!(listed(&assets_dir(&tree, "v1.0.0-rc.1")), expected_files());
}

/// A modification to the clone (applied before release-assets).
type Mutate = fn(&Tree);

fn tag_head(tree: &Tree) {
    g(&tree.work, &["tag", "-a", "v1.0.0", "-m", "v1.0.0"]);
}

fn tag_then_commit(tree: &Tree) {
    tag_head(tree);
    fs::write(tree.work.join("next.txt"), "x\n").unwrap();
    g(&tree.work, &["add", "--", "next.txt"]);
    g(&tree.work, &["commit", "-q", "-m", "next"]);
}

fn tag_then_dirty(tree: &Tree) {
    tag_head(tree);
    fs::write(tree.work.join("scratch.txt"), "x\n").unwrap();
}

fn nothing(_tree: &Tree) {}

fn tag_then_change_zig(tree: &Tree) {
    tag_head(tree);
    let file = tree.scratch.path.join("ziglib").join(ZIG_FILES[2].0);
    fs::write(file, "changed\n").unwrap();
}

/// (description, modification, arguments, variables of the fake mise, expected exit code, strings that must be in the
/// output, whether it proceeds to build).
type Case = (
    &'static str,
    Mutate,
    &'static [&'static str],
    &'static [(&'static str, &'static str)],
    i32,
    &'static [&'static str],
    bool,
);

fn refusals() -> Vec<Case> {
    vec![
        (
            "a dependency that is not in the list gets in: exits 1 (no build)",
            tag_head,
            &["v1.0.0"],
            &[("FAKE_NEW_DEP", "1")],
            1,
            &[
                "✗ ライセンスの一覧: x86_64-unknown-linux-gnu（fake-new 2.0.0: 一覧に無い（MIT））",
                "何もビルドしていない",
            ],
            false,
        ),
        (
            "the glibc source of zig differs from the digest in the list: exits 1 (no build)",
            tag_then_change_zig,
            &["v1.0.0"],
            &[],
            1,
            &["の [glibc] の other_sources と違う", "何もビルドしていない"],
            false,
        ),
        (
            "no tag: exits 1 (does not silently switch to HEAD)",
            nothing,
            &["v1.0.0"],
            &[],
            1,
            &[
                "✗ tag の commit: ローカルに v1.0.0 が無い（tag を作らずに確認するときは --no-tag）",
                "何もビルドしていない",
            ],
            false,
        ),
        (
            "the commit of the tag is not HEAD: exits 1",
            tag_then_commit,
            &["v1.0.0"],
            &[],
            1,
            &["と違う。tag の commit を checkout してから実行する）"],
            false,
        ),
        (
            "a clone that is not clean exits 1",
            tag_then_dirty,
            &["v1.0.0"],
            &[],
            1,
            &["✗ ワーキングツリー: clean でない（1 件"],
            false,
        ),
        (
            "zig cannot be started: exits 1",
            tag_head,
            &["v1.0.0"],
            &[("FAKE_NO_ZIG", "1")],
            1,
            &[
                "✗ zig: 起動できない（.config/mise/conf.d/rust-dev.toml のツールを mise install でインストールする）",
                "✓ cargo-zigbuild: cargo-zigbuild 0.23.4",
            ],
            false,
        ),
        (
            "the aarch64 build fails: exits 1 (no assets are written)",
            tag_head,
            &["v1.0.0"],
            &[("FAKE_FAIL_TARGET", "aarch64-unknown-linux-gnu.2.17")],
            1,
            &[
                "✗ build: aarch64-unknown-linux-gnu（終了コード 101）",
                "アセットは書いていない",
            ],
            true,
        ),
        (
            "no assets are written when the macOS build fails",
            tag_head,
            &["v1.0.0"],
            &[("FAKE_FAIL_TARGET", "aarch64-apple-darwin")],
            1,
            &[
                "✗ build: aarch64-apple-darwin（終了コード 101）",
                "アセットは書いていない",
            ],
            true,
        ),
        (
            "a target that is not in TARGETS exits 2 (nothing is built)",
            tag_head,
            &["v1.0.0", "--target", "x86_64-pc-windows-msvc"],
            &[],
            2,
            &["使い方: release-assets <tag> [--no-tag] [--target <target>]..."],
            false,
        ),
        (
            "the removed x86_64 macOS target also exits 2 (nothing is built)",
            tag_head,
            &["v1.0.0", "--target", "x86_64-apple-darwin"],
            &[],
            2,
            &["使い方: release-assets <tag> [--no-tag] [--target <target>]..."],
            false,
        ),
        (
            "--target without a value exits 2",
            tag_head,
            &["v1.0.0", "--target"],
            &[],
            2,
            &["使い方: release-assets <tag> [--no-tag] [--target <target>]..."],
            false,
        ),
        (
            "no arguments: exits 2",
            tag_head,
            &[],
            &[],
            2,
            &["使い方: release-assets <tag> [--no-tag]"],
            false,
        ),
        (
            "two names: exits 2",
            tag_head,
            &["v1.0.0", "v1.0.1"],
            &[],
            2,
            &["使い方: release-assets <tag> [--no-tag]"],
            false,
        ),
        (
            "a name that leads outside the directory exits 2",
            tag_head,
            &["../v1.0.0", "--no-tag"],
            &[],
            2,
            &["使い方: release-assets <tag> [--no-tag]"],
            false,
        ),
    ]
}

#[test]
fn refusals_write_nothing() {
    let mut failures = Vec::new();
    for (label, mutate, args, fake, want_code, present, builds) in refusals() {
        let tree = tree(true);
        mutate(&tree);
        let done = release_assets(&tree, args, fake);
        let out = output(&done);
        if done.status.code() != Some(want_code) {
            failures.push(format!(
                "{label}: exit code {:?} (expected {want_code})\n{out}",
                done.status.code()
            ));
            continue;
        }
        for expected in present {
            if !out.contains(expected) {
                failures.push(format!("{label}: {expected:?} is not in the output\n{out}"));
            }
        }
        let built = calls(&tree).iter().any(|call| call.contains("cargo zigbuild"));
        if built != builds {
            failures.push(format!("{label}: reached the build: {built} (expected {builds})"));
        }
        if tree.work.join("target").join("release-assets").exists() {
            failures.push(format!("{label}: created the asset directory"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

// Failing example: if the version answered by the extracted harness differs from the name, it gives 1 and deletes the
// written assets (only when there is a target for this machine's arch).
#[test]
fn version_mismatch_removes_assets() {
    if !cfg!(any(target_arch = "x86_64", target_arch = "aarch64")) {
        common::not_run::case("no target for this architecture", "the run of a version mismatch");
        return;
    }
    let tree = tree(true);
    tag_head(&tree);
    let done = release_assets(&tree, &["v1.0.0"], &[("FAKE_VERSION", "0.9.0")]);
    let out = output(&done);
    assert_eq!(done.status.code(), Some(1), "{out}");
    assert!(
        out.contains("）: agents-harness 0.9.0（名前のバージョン 1.0.0 と違う）"),
        "{out}"
    );
    assert!(out.contains("書いたアセットは削除した"), "{out}");
    assert_eq!(listed(&assets_dir(&tree, "v1.0.0")), Vec::<String>::new());
    // The location used for extraction is not left behind either.
    assert_eq!(
        listed(&tree.work.join("target").join("release-assets")),
        Vec::<String>::new()
    );
}

// Failing example: a linux-gnu executable that needs a glibc newer than the pinned one gives 1 and deletes the written assets, with
// the name of the version in the output. Passing example: with the pinned version, the same run writes the assets and says
// which version the executables need.
#[test]
fn a_newer_glibc_than_the_pinned_one_removes_assets() {
    let tree = tree(true);
    tag_head(&tree);
    let done = release_assets(&tree, &["v1.0.0"], &[("FAKE_GLIBC", "2.34")]);
    let out = output(&done);
    assert_eq!(done.status.code(), Some(1), "{out}");
    for target in ["x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu"] {
        assert!(
            out.contains(&format!(
                "✗ glibc: {target}（GLIBC_2.34 が必要。固定した 2.17 より新しく"
            )),
            "{out}"
        );
    }
    assert!(!out.contains("glibc: aarch64-apple-darwin"), "{out}");
    assert!(out.contains("書いたアセットは削除した"), "{out}");
    assert_eq!(listed(&assets_dir(&tree, "v1.0.0")), Vec::<String>::new());
    let again = release_assets(&tree, &["v1.0.0"], &[]);
    let out = output(&again);
    assert_eq!(again.status.code(), Some(0), "{out}");
    for target in ["x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu"] {
        assert!(
            out.contains(&format!("✓ glibc: {target}（必要な GLIBC は 2.17 まで。固定は 2.17）")),
            "{out}"
        );
    }
    assert_eq!(listed(&assets_dir(&tree, "v1.0.0")), expected_files());
}

// Failing example: executables that import no malloc from the libc of the machine (the shape of the static musl assets of v2.50.2, that carry the malloc of their own libc)
// exit with 1 for all three targets, say which target and which name is missing, and remove the assets. Passing example: with the names of a glibc or macOS executable
// (the default of the fake), the same run writes the assets and says where the malloc comes from.
#[test]
fn an_executable_with_its_own_malloc_removes_assets() {
    let tree = tree(true);
    tag_head(&tree);
    let done = release_assets(&tree, &["v1.0.0"], &[("FAKE_OWN_MALLOC", "1")]);
    let out = output(&done);
    assert_eq!(done.status.code(), Some(1), "{out}");
    for (target, library) in [
        ("x86_64-unknown-linux-gnu", "libc.so.6"),
        ("aarch64-unknown-linux-gnu", "libc.so.6"),
        ("aarch64-apple-darwin", "/usr/lib/libSystem.B.dylib"),
    ] {
        assert!(out.contains(&format!("✗ malloc: {target}（`{library}`・")), "{out}");
    }
    assert!(out.contains("書いたアセットは削除した"), "{out}");
    assert_eq!(listed(&assets_dir(&tree, "v1.0.0")), Vec::<String>::new());
    let again = release_assets(&tree, &["v1.0.0"], &[]);
    let out = output(&again);
    assert_eq!(again.status.code(), Some(0), "{out}");
    for target in TARGETS {
        assert!(out.contains(&format!("✓ malloc: {target}（")), "{out}");
    }
    assert_eq!(listed(&assets_dir(&tree, "v1.0.0")), expected_files());
}

// Passing example: the documents that tell the pinned glibc version to the people who install and build say the version the build is given (the literal
// in `zig()` above, which the build call of every test above checks against the code). Failing example: a document that still says another version.
#[test]
fn the_documents_name_the_pinned_glibc_version() {
    let docs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs");
    let version = zig("x86_64-unknown-linux-gnu");
    let version = version.rsplit_once("gnu.").unwrap().1;
    for (file, phrase) in [
        ("install.md", format!("glibc {version} 以上")),
        ("release.md", format!("glibc {version} 以上")),
        ("release.md", format!("--target x86_64-unknown-linux-gnu.{version}")),
        ("release.md", format!("--target aarch64-unknown-linux-gnu.{version}")),
    ] {
        let text = fs::read_to_string(docs.join(file)).unwrap();
        assert!(text.contains(&phrase), "`{phrase}` is missing from docs/{file}");
    }
}

// Development subcommands stop before -h on a clone that is not the harness repository.
#[test]
fn only_in_harness_tree() {
    let tree = tree(false);
    let done = release_assets(&tree, &["-h"], &[]);
    assert_eq!(done.status.code(), Some(2));
    assert_eq!(
        text(&done.stderr).trim(),
        "release-assets はハーネスのリポジトリ（agents-harness）でだけ実行できる"
    );
    // Passing example: in the harness repository, it outputs the description and gives 0.
    let harness = self::tree(true);
    let done = release_assets(&harness, &["-h"], &[]);
    assert_eq!(done.status.code(), Some(0));
    assert!(text(&done.stdout).starts_with("release-assets — "));
}
