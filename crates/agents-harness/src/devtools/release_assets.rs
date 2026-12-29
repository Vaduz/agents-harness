//! release-assets (the Release assets →
//! docs/release.md#release-のアセットをビルドする). Builds the linux-gnu (glibc, from the version `GLIBC_VERSION` pins) and apple-darwin targets from the tag's commit with cargo
//! zigbuild, and writes the tar.gz to attach to the Release and the .sha256 in sha256sum format. A developer subcommand.
//! The decision table is crates/agents-harness/tests/release_assets.rs.
//!
//! The ustar is written in the child `archive` and compressed with the system's gzip. It does not depend on GNU tar, so it can be built
//! on macOS too.
//!
//! This module holds the entry (arguments and `-h`), the order of the stages, and what the children share (the names of
//! the targets and the files, and launching a tool). The children, by what changes together:
//! - `build`: the checks before the build, and the build of a target that gives the same bytes anywhere.
//! - `archive`: the asset of a target (writing the ustar and its .sha256, and reading it back to check its contents).
//! - `verify`: checking the built executable (the embedded paths, the glibc versions it needs, where its `malloc` comes from, and the answer of `--version`).
//!
//! The rows are in the sibling `release_rows`, which release-check also reads.

mod archive;
mod build;
mod licenses;
mod verify;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::data::EXECUTABLE as BINARY;
use crate::devtools::release_rows::{Row, git, print_rows};
use crate::{config, msg, pin};

/// The description for `release-assets -h`.
pub fn description() -> String {
    msg!(
        "release_assets.help",
        "Release のアセット（Linux と macOS の tar.gz と sha256）をビルドして、target/release-assets/<tag>/ に作る。

    src/agents_harness/bin/bootstrap release-assets <tag>             tag の commit から作る
    src/agents_harness/bin/bootstrap release-assets <名前> --no-tag   tag を作らずに HEAD から作る（確認用）
    src/agents_harness/bin/bootstrap release-assets <tag> --target <target>   指定した target だけ作る（複数回指定できる）

tag も Release も作らない。<名前> は - や . で始められず、/ を含められない。

ビルドする内容:
- target は x86_64-unknown-linux-gnu・aarch64-unknown-linux-gnu・aarch64-apple-darwin。
- `mise exec -- cargo zigbuild --release --locked` でビルドする。
- Linux の target は、コードの GLIBC_VERSION の glibc に対してリンクする。
- RUSTFLAGS は使わない。実行ファイルにビルドしたマシンのパスが入らないように、CARGO_ENCODED_RUSTFLAGS を指定する。

ビルドの前のチェック:
- ワーキングツリーに変更が無い。
- ローカルの tag の commit が HEAD と同じ。--no-tag ではチェックしない。
- zig と cargo-zigbuild を `mise exec` で実行できる。
- 第三者のライセンスの一覧（licenses.toml）が、依存する crate と合う。一覧の [toolchain] が rust-dev.toml の宣言と同じ。
- Linux の target では、実行ファイルに入る glibc の起動用のコンポーネントが、一覧の [glibc] と合う。

作るファイル（前の内容は消してから書く）:
- harness-<target>.tar.gz。中身は harness と LICENSE・THIRD-PARTY-LICENSES.txt・RUST-STD-COPYRIGHT.html。
  aarch64 の Linux には GLIBC-START-SOURCE.txt も入る。同じ入力からは同じバイト列になる。
- harness-<target>.tar.gz.sha256。Release には付けず、upload の後に GitHub の API の digest と比較する。

作った後のチェック:
- tar.gz の中身が上のファイルだけで、順番・権限（harness は 0755、ほかは 0644）・所有者 0/0・commit の時刻が合う。
- 実行ファイルに、clone と cargo のディレクトリのパスが入っていない。
- Linux の実行ファイルが、GLIBC_VERSION より新しい GLIBC のバージョンを必要としない。
- 実行ファイルが、実行するマシンの libc の malloc を使う。
- このマシンの target の harness が --version に答え、名前のバージョンと同じ。--no-tag では比較せず、答えを出すだけ。--target でこのマシンの target を外したときは起動しない。

出力は、項目ごとの ✓ か ✗ の行と、アセットの sha256。

終了コード:
    0  アセットを作った
    1  失敗した項目がある（ビルドの失敗を含む）。ビルドの前のチェックで失敗すると、何もビルドしない。作った後のチェックで失敗すると、作ったアセットを消す
    2  引数の誤り（--target の知らない名前を含む）、ハーネスのリポジトリでない

詳細は {ref:docs/release.md#release-のアセットをビルドする}。"
    )
}

/// The targets for which Release assets are built (Linux is dynamically linked glibc, macOS is aarch64 only). The glibc
/// version is not in the names (→ `GLIBC_VERSION`, `zig_target`).
pub(super) const TARGETS: [&str; 3] = [
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
    "aarch64-apple-darwin",
];
/// The oldest glibc the Linux assets run on, as (major, minor). The one place it is written: the build links against it
/// (`zig_target`) and the check of the built executable compares against it (`verify::glibc_row`).
pub(super) const GLIBC_VERSION: (u32, u32) = (2, 17);

/// Whether `target` links glibc.
pub(super) fn is_gnu(target: &str) -> bool {
    target.ends_with("-linux-gnu")
}

/// The target as cargo-zigbuild is given it: a linux-gnu target gets `.<glibc version>` (zig links against that glibc), the others are as they are.
pub(super) fn zig_target(target: &str) -> String {
    if is_gnu(target) {
        format!("{target}.{}.{}", GLIBC_VERSION.0, GLIBC_VERSION.1)
    } else {
        target.to_string()
    }
}
pub(super) const PACKAGE: &str = "agents-harness";
/// The cargo build location (relative to the clone root; /target/ is already ignored) and the asset location under it.
pub(super) const TARGET_DIR: &str = "target";
pub(super) const ASSETS_DIR: &str = "release-assets";
pub(super) const NO_TAG: &str = "--no-tag";
/// The flag that limits the targets to build (it can be given more than once).
pub(super) const TARGET_FLAG: &str = "--target";
const USAGE: &str = "使い方: release-assets <tag> [--no-tag] [--target <target>]...（例: release-assets v1.0.0 --target aarch64-apple-darwin）";
/// Launches a tool and returns the reason if it does not succeed.
pub(super) fn run(program: &str, args: &[&str], cwd: &Path) -> Result<Vec<u8>, String> {
    let out = Command::new(program)
        .args(args)
        .current_dir(cwd)
        .output()
        .map_err(|err| format!("{program} を起動できない: {err}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!("{program} {} が失敗した（{}）", args.join(" "), stderr.trim()));
    }
    Ok(out.stdout)
}

/// The asset name (mise's github backend picks the arch by the target in the name. Measured in 6-5; for the gnu name, see docs/decisions/release.md#linux-の-release-の資産は-glibc-217-以上向けの動的リンクにする).
pub(super) fn asset_name(target: &str) -> String {
    format!("{BINARY}-{target}.tar.gz")
}

/// Prints the failure rows and returns 1.
fn refuse(name: &str, failed: usize, note: &str) -> i32 {
    println!("release-assets: {name} のアセットは作れない（失敗した項目 {failed} 件{note}）");
    1
}

/// The arguments split into the names, whether `--no-tag` is given, and the targets given by `--target`.
struct Args<'a> {
    names: Vec<&'a str>,
    no_tag: bool,
    picked: Vec<&'a str>,
}

/// Splits the arguments. None if `--target` has no value or names something outside `TARGETS`.
fn parse_args(args: &[String]) -> Option<Args<'_>> {
    let mut names = Vec::new();
    let mut no_tag = false;
    let mut picked = Vec::new();
    let mut rest = args.iter().map(String::as_str);
    while let Some(arg) = rest.next() {
        match arg {
            NO_TAG => no_tag = true,
            TARGET_FLAG => picked.push(rest.next().filter(|target| TARGETS.contains(target))?),
            other => names.push(other),
        }
    }
    Some(Args { names, no_tag, picked })
}

/// The targets to build, in the order of `TARGETS` (all of them when none is picked).
fn selected_targets(picked: &[&str]) -> Vec<&'static str> {
    TARGETS
        .iter()
        .copied()
        .filter(|target| picked.is_empty() || picked.contains(target))
        .collect()
}

/// Whether `name` is accepted as the name of the release.
fn valid_name(name: &str) -> bool {
    // The name becomes the directory name of the asset location, so forms that escape outside and hidden forms are not
    // accepted.
    !(name.is_empty() || name.starts_with(['-', '.']) || name.contains('/'))
}

/// What the arguments ask for: the name, whether `--no-tag` is given, and the targets given by `--target`.
#[derive(Debug, PartialEq)]
struct Invocation<'a> {
    name: &'a str,
    no_tag: bool,
    picked: Vec<&'a str>,
}

/// Reads the arguments into the invocation. None for a usage error (not exactly one name, a form `valid_name` does not
/// accept, or a bad `--target`).
fn read_invocation(args: &[String]) -> Option<Invocation<'_>> {
    let Args { names, no_tag, picked } = parse_args(args)?;
    let [name] = names[..] else {
        return None;
    };
    valid_name(name).then_some(Invocation { name, no_tag, picked })
}

/// What the checks before the build give the later stages: mise, and the notice files of each selected target.
struct Checked {
    mise: PathBuf,
    notices: BTreeMap<String, licenses::Notices>,
}

/// Finds mise and runs the checks before the build, printing the rows. The Err is the exit code, after the refusal is
/// printed.
fn check_before_build(root: &Path, name: &str, no_tag: bool, selected: &[&str]) -> Result<Checked, i32> {
    let Some(mise) = pin::mise::find_mise() else {
        println!(
            "✗ mise: 無い（ビルドのツールは mise がインストールする。インストール方法: {}）",
            pin::mise::MISE_URL
        );
        return Err(refuse(name, 1, ""));
    };
    let mut rows = build::preflight(root, &mise, name, no_tag);
    let tool = |program: &'static str| {
        let mise = mise.clone();
        move |args: &[&str]| {
            let mut argv = vec!["exec", "--", program];
            argv.extend_from_slice(args);
            run(&mise.display().to_string(), &argv, root).map(|out| String::from_utf8_lossy(&out).into_owned())
        }
    };
    // `env` is how zig is launched with a cache directory of its own.
    let (compared, notices) = licenses::prepare(root, &tool("cargo"), &tool("rustc"), &tool("env"), selected);
    rows.extend(compared);
    let failed = print_rows(&rows);
    if failed > 0 {
        return Err(refuse(name, failed, "。何もビルドしていない"));
    }
    Ok(Checked { mise, notices })
}

/// The commit time of the text `git log -1 --format=%ct` prints.
fn parse_time(text: &str) -> Option<u64> {
    text.trim().parse().ok()
}

/// Reads the time of the HEAD commit (the time put in the archives). The Err is the exit code, after the refusal is
/// printed.
fn commit_time(root: &Path, name: &str) -> Result<u64, i32> {
    parse_time(&git(root, &["log", "-1", "--no-show-signature", "--format=%ct", "HEAD"]).1).ok_or_else(|| {
        println!("✗ commit の時刻: 読めない");
        refuse(name, 1, "。何もビルドしていない")
    })
}

/// Builds the targets in order and returns each with its executable. Stops at the first failure (the Err is the exit
/// code, after the refusal is printed).
fn build_all<'a>(mise: &Path, root: &Path, name: &str, selected: &[&'a str]) -> Result<Vec<(&'a str, PathBuf)>, i32> {
    let mut built = Vec::new();
    for target in selected {
        match build::build(mise, root, target) {
            Ok(binary) => built.push((*target, binary)),
            Err(why) => {
                println!("✗ {why}");
                return Err(refuse(name, 1, "。アセットは書いていない"));
            }
        }
    }
    Ok(built)
}

/// Empties and creates the asset location. The Err is the exit code, after the refusal is printed.
fn prepare_out(out: &Path, name: &str) -> Result<(), i32> {
    let _ = fs::remove_dir_all(out);
    fs::create_dir_all(out).map_err(|err| {
        println!("✗ アセットのディレクトリ: {} を作れない（{err}）", out.display());
        refuse(name, 1, "")
    })
}

/// The version `--version` is compared against: the name without a leading `v`, or None with `--no-tag`.
fn wanted_version(name: &str, no_tag: bool) -> Option<&str> {
    (!no_tag).then(|| name.strip_prefix('v').unwrap_or(name))
}

/// What `write_assets` returns: the (asset name, sha256) of the assets written, and the rows for the result.
struct Written {
    sums: Vec<(String, String)>,
    rows: Vec<Row>,
}

/// Writes the asset of each built target and returns the (asset name, sha256) of those written and the rows for the
/// result. The row of the answer of `--version` is added only when every row before it passes. The arguments come
/// from separate stages of `release` (the asset locations, the commit time, the build, the checks) and are not passed
/// on together anywhere else, so they are not grouped.
fn write_assets(
    base: &Path,
    out: &Path,
    built: &[(&str, PathBuf)],
    notices: &BTreeMap<String, licenses::Notices>,
    time: u64,
    want: Option<&str>,
    places: &[PathBuf],
) -> Written {
    let mut sums = Vec::new();
    let mut rows = Vec::new();
    for (target, binary) in built {
        let files = &notices[*target];
        match archive::write_asset(out, target, binary, files, time) {
            Ok(sum) => {
                sums.push((asset_name(target), sum));
                rows.push(archive::content_row(out, target, binary, files, time));
                rows.push(verify::path_row(target, binary, places));
                rows.extend(verify::glibc_row(target, binary));
                rows.extend(verify::allocator_row(target, binary));
            }
            Err(why) => rows.push(Row::fail(format!("書く: {}（{why}）", asset_name(target)))),
        }
    }
    if rows.iter().all(|row| row.ok) {
        let selected: Vec<&str> = built.iter().map(|(target, _)| *target).collect();
        rows.push(verify::version_row(base, out, want, &selected));
    }
    Written { sums, rows }
}

/// The lines for the success: the asset location and sha256 of each asset, then the closing line.
fn summary_lines(shown: &str, name: &str, sums: &[(String, String)]) -> Vec<String> {
    let mut lines = vec![format!("アセット（{shown}）:")];
    lines.extend(sums.iter().map(|(asset, sum)| format!("  {asset}  sha256 {sum}")));
    lines.push(format!(
        "release-assets: {name} のアセットを書いた（Release に付けるのは tar.gz の {} つ。.sha256 は upload の後に API の digest と比較する）",
        sums.len()
    ));
    lines
}

/// The stages after the arguments are read, in order: the checks before the build, the commit time, the build of each
/// target, the writing of the assets and their checks, and the report. A stage that fails prints its refusal and its exit
/// code comes back as the Err. The assets written are removed when a check fails.
fn release(root: &Path, name: &str, no_tag: bool, selected: &[&str]) -> Result<(), i32> {
    let Checked { mise, notices } = check_before_build(root, name, no_tag, selected)?;
    let time = commit_time(root, name)?;
    let built = build_all(&mise, root, name, selected)?;
    let base = root.join(TARGET_DIR).join(ASSETS_DIR);
    let out = base.join(name);
    prepare_out(&out, name)?;
    let places: Vec<PathBuf> = [Some(root.to_path_buf()), build::cargo_home()]
        .into_iter()
        .flatten()
        .collect();
    let want = wanted_version(name, no_tag);
    let written = write_assets(&base, &out, &built, &notices, time, want, &places);
    let failed = print_rows(&written.rows);
    if failed > 0 {
        let _ = fs::remove_dir_all(&out);
        return Err(refuse(name, failed, "。書いたアセットは削除した"));
    }
    let shown = out.strip_prefix(root).unwrap_or(&out).display().to_string();
    for line in summary_lines(&shown, name, &written.sums) {
        println!("{line}");
    }
    Ok(())
}

pub fn main(args: &[String]) -> i32 {
    let Some(invocation) = read_invocation(args) else {
        eprintln!("{USAGE}");
        return 2;
    };
    match release(
        config::repo_root::root(),
        invocation.name,
        invocation.no_tag,
        &selected_targets(&invocation.picked),
    ) {
        Ok(()) => 0,
        Err(code) => code,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn names_that_escape_or_hide_are_not_valid() {
        assert!(valid_name("v1.0.0"));
        assert!(valid_name("dry-run"));
        for name in ["", "-v1", ".hidden", "..", "a/b", "/abs"] {
            assert!(!valid_name(name), "{name:?}");
        }
    }

    #[test]
    fn invocation_needs_exactly_one_valid_name() {
        assert_eq!(
            read_invocation(&args(&["v1.0.0", NO_TAG, TARGET_FLAG, "aarch64-apple-darwin"])),
            Some(Invocation {
                name: "v1.0.0",
                no_tag: true,
                picked: vec!["aarch64-apple-darwin"]
            })
        );
        assert_eq!(
            read_invocation(&args(&["v1.0.0"])),
            Some(Invocation {
                name: "v1.0.0",
                no_tag: false,
                picked: vec![]
            })
        );
        assert_eq!(read_invocation(&args(&[])), None);
        assert_eq!(read_invocation(&args(&[NO_TAG])), None);
        assert_eq!(read_invocation(&args(&["a", "b"])), None);
        assert_eq!(read_invocation(&args(&["../x"])), None);
        assert_eq!(read_invocation(&args(&[".x", NO_TAG])), None);
        assert_eq!(read_invocation(&args(&["v1.0.0", TARGET_FLAG])), None);
        assert_eq!(read_invocation(&args(&["v1.0.0", TARGET_FLAG, "other-target"])), None);
    }

    #[test]
    fn only_linux_gnu_targets_get_the_glibc_version_for_zig() {
        assert_eq!(zig_target("x86_64-unknown-linux-gnu"), "x86_64-unknown-linux-gnu.2.17");
        assert_eq!(
            zig_target("aarch64-unknown-linux-gnu"),
            "aarch64-unknown-linux-gnu.2.17"
        );
        assert_eq!(zig_target("aarch64-apple-darwin"), "aarch64-apple-darwin");
        // The glibc version is not in the names that the asset and `--target` use.
        for target in TARGETS {
            assert!(!target.contains('.'), "{target}");
            assert_eq!(asset_name(target), format!("harness-{target}.tar.gz"));
        }
    }

    #[test]
    fn commit_time_is_read_only_from_a_number() {
        assert_eq!(parse_time("1790000000\n"), Some(1_790_000_000));
        assert_eq!(parse_time(""), None);
        assert_eq!(parse_time("fatal: bad revision"), None);
        assert_eq!(parse_time("-1"), None);
    }

    #[test]
    fn wanted_version_drops_one_leading_v_and_is_none_without_a_tag() {
        assert_eq!(wanted_version("v1.2.3", false), Some("1.2.3"));
        assert_eq!(wanted_version("1.2.3", false), Some("1.2.3"));
        assert_eq!(wanted_version("v1.2.3", true), None);
    }

    #[test]
    fn summary_lists_each_asset_and_counts_them() {
        let sums = vec![
            ("harness-a.tar.gz".to_string(), "aa".to_string()),
            ("harness-b.tar.gz".to_string(), "bb".to_string()),
        ];
        let lines = summary_lines("target/release-assets/v1", "v1", &sums);
        assert_eq!(lines[0], "アセット（target/release-assets/v1）:");
        assert_eq!(lines[1], "  harness-a.tar.gz  sha256 aa");
        assert_eq!(lines[2], "  harness-b.tar.gz  sha256 bb");
        assert!(
            lines[3].contains("v1 のアセットを書いた") && lines[3].contains("tar.gz の 2 つ"),
            "{lines:?}"
        );
        assert_eq!(lines.len(), 4);
        assert_eq!(summary_lines("x", "v1", &[]).len(), 2);
    }
}
