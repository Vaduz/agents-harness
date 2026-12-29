//! The glibc files zig compiles into a Linux executable: which they are (read from the cache zig writes when it links a
//! small program), whether they are still the ones the list's `[glibc]` section was written for, and the file that gives
//! the source of the start code in the aarch64 archive.
//! → docs/decisions/release.md#aarch64-の-linux-の資産には-glibc-の起動用の部品の表示とソースを入れる

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use super::Tool;
use super::list::{LIST_REL, List, Recorded};
use crate::devtools::release_assets::{GLIBC_VERSION, TARGETS, is_gnu, zig_target};
use crate::sha256;
use crate::tempdir::TempDir;

/// The name of the source file in the archive of `SOURCE_TARGET`.
pub(super) const SOURCE_FILE: &str = "GLIBC-START-SOURCE.txt";
/// The target whose start code has no linking exception.
pub(super) const SOURCE_TARGET: &str = "aarch64-unknown-linux-gnu";
/// That start code, relative to zig's lib directory.
const START: &str = "libc/glibc/sysdeps/aarch64/start-2.33.S";
/// Where the steps to measure again are written.
const STEPS: &str = "docs/release.md の「glibc のコンポーネントを測り直す」";

/// What zig compiled, as paths relative to its lib directory.
struct Measured {
    lib: PathBuf,
    /// `START` first, then every file it includes.
    closure: Vec<String>,
    /// The other C and assembly files of glibc.
    others: Vec<String>,
}

/// The paths in one manifest of zig's cache. A path is stored after a byte that says which directory it is relative to,
/// and ends with NUL.
fn manifest_paths(bytes: &[u8]) -> BTreeSet<String> {
    bytes
        .windows(5)
        .enumerate()
        // "glibc/" also ends in "libc/".
        .filter(|(at, window)| *window == b"libc/" && (*at == 0 || !bytes[at - 1].is_ascii_alphanumeric()))
        .filter_map(|(at, _)| {
            let rest = &bytes[at..];
            let end = rest.iter().position(|byte| *byte == 0)?;
            std::str::from_utf8(&rest[..end]).ok().map(str::to_string)
        })
        .collect()
}

/// Whether zig compiles the file (the others are headers it includes).
fn is_source(path: &str) -> bool {
    let extension = Path::new(path).extension().and_then(|ext| ext.to_str());
    path.starts_with("libc/glibc/") && matches!(extension, Some("S" | "c"))
}

/// The closure of `START` (the manifest in which it is the only source) and the other sources, over the manifests of both
/// Linux targets.
fn sort_out(manifests: &[BTreeSet<String>]) -> Result<(Vec<String>, Vec<String>), String> {
    let closure = manifests
        .iter()
        .find(|paths| paths.iter().filter(|path| is_source(path)).eq([START]))
        .ok_or_else(|| format!("glibc: zig が {START} を compile した記録が無い（{STEPS}の手順で測り直す）"))?;
    let mut ordered = vec![START.to_string()];
    ordered.extend(closure.iter().filter(|path| *path != START).cloned());
    let others: BTreeSet<&String> = manifests
        .iter()
        .flatten()
        .filter(|path| is_source(path) && *path != START)
        .collect();
    Ok((ordered, others.into_iter().cloned().collect()))
}

/// The manifests zig writes when it links a small program for `target` with an empty cache.
fn link_probe(env: &Tool, target: &str) -> Result<Vec<BTreeSet<String>>, String> {
    let work = TempDir::new("agents-harness-glibc-").map_err(|err| format!("一時ディレクトリを作れない: {err}"))?;
    let at = |name: &str| work.path.join(name).display().to_string();
    fs::write(work.path.join("probe.c"), "int main(void) { return 0; }\n")
        .map_err(|err| format!("probe.c を書けない: {err}"))?;
    env(&[
        &format!("ZIG_GLOBAL_CACHE_DIR={}", at("global")),
        &format!("ZIG_LOCAL_CACHE_DIR={}", at("local")),
        "zig",
        "cc",
        "-target",
        // zig names the target without the vendor.
        &zig_target(target).replace("-unknown-", "-"),
        "-o",
        &at("probe"),
        &at("probe.c"),
    ])?;
    let dir = work.path.join("global").join("h");
    let entries = fs::read_dir(&dir).map_err(|err| format!("{} を読めない: {err}", dir.display()))?;
    entries
        .flatten()
        .map(|entry| {
            let path = entry.path();
            fs::read(&path)
                .map(|bytes| manifest_paths(&bytes))
                .map_err(|err| format!("{} を読めない: {err}", path.display()))
        })
        .collect()
}

/// The lib directory of the zig that builds, from `zig env`.
fn lib_dir(env: &Tool) -> Result<PathBuf, String> {
    env(&["zig", "env"])?
        .lines()
        .find_map(|line| {
            line.trim()
                .strip_prefix(".lib_dir = \"")?
                .strip_suffix("\",")
                .map(PathBuf::from)
        })
        .ok_or_else(|| "glibc: `zig env` の lib_dir を読めない".to_string())
}

fn measure(env: &Tool) -> Result<Measured, String> {
    let lib = lib_dir(env)?;
    let mut manifests = Vec::new();
    for target in TARGETS.iter().filter(|target| is_gnu(target)) {
        manifests.extend(link_probe(env, target)?);
    }
    let (closure, others) = sort_out(&manifests)?;
    Ok(Measured { lib, closure, others })
}

/// One digest over the paths and contents of the files.
fn digest(lib: &Path, paths: &[String]) -> Result<String, String> {
    let mut all = Vec::new();
    for path in paths.iter().collect::<BTreeSet<_>>() {
        let file = lib.join(path);
        let data = fs::read(&file).map_err(|err| format!("{} を読めない: {err}", file.display()))?;
        all.extend_from_slice(format!("{path}\0{}\0", data.len()).as_bytes());
        all.extend_from_slice(&data);
    }
    Ok(sha256::hex(&all))
}

/// Where what was measured differs from the `[glibc]` section. Empty if they agree.
fn differences(recorded: &Recorded, start_source: &str, other_sources: &str) -> Vec<String> {
    let floor = format!("{}.{}", GLIBC_VERSION.0, GLIBC_VERSION.1);
    let mut out = Vec::new();
    if recorded.floor != floor {
        out.push(format!(
            "glibc: build の glibc の下限は {floor}、{LIST_REL} の [glibc] の floor は {}（{STEPS}の手順で測り直す）",
            recorded.floor
        ));
    }
    for (what, key, listed, measured) in [
        (
            "アーカイブに入れる起動用のコンポーネントのソース（start-2.33.S と include するファイル）",
            "start_source",
            &recorded.start_source,
            start_source,
        ),
        (
            "Linux の実行ファイルにリンクされる可能性がある、それ以外の glibc のソース",
            "other_sources",
            &recorded.other_sources,
            other_sources,
        ),
    ] {
        if listed != measured {
            out.push(format!(
                "glibc: {what}が、{LIST_REL} の [glibc] の {key} と違う（測った値 {measured}。{STEPS}の手順で、入るコンポーネントとライセンスの文を確認する）"
            ));
        }
    }
    out
}

/// The text of `SOURCE_FILE`: how to rebuild with a modified copy, then every file of the closure after its path.
fn source_text(measured: &Measured, rust: &str, zig: &str) -> Result<Vec<u8>, String> {
    let mut text = format!(
        "Source of the GNU C Library start-up code in the {SOURCE_TARGET} binary of harness.

The files below are copied verbatim from the lib directory of zig {zig}, the distribution the binary was linked with:
{START} and every file it includes when zig compiles it for {zig_name}. Each file follows a line with its path relative to
that directory. Their licence notices are in the files; the text of the GNU Lesser General Public License 2.1 is in
THIRD-PARTY-LICENSES.txt.

zig compiles the file itself while it links. The command it runs is in src/libs/glibc.zig of the source of zig {zig}
(https://ziglang.org/download/{zig}/zig-{zig}.tar.xz).

To build harness with a modified copy of the file, in the source tree of harness at this release (the source archive on
the same Release page), with the tools pinned in .config/mise/conf.d/rust-dev.toml (rust {rust}, zig {zig},
cargo-zigbuild):

  1. Copy the lib directory of zig (`zig env` prints it as lib_dir) and edit {START} in the copy.
  2. ZIG_LIB_DIR=<the copy> mise exec -- cargo zigbuild --release --locked --target {target} \\
       --target-dir <an empty directory> -p agents-harness

The binary is <that directory>/{SOURCE_TARGET}/release/harness.
",
        target = zig_target(SOURCE_TARGET),
        zig_name = zig_target(SOURCE_TARGET).replace("-unknown-", "-"),
    )
    .into_bytes();
    for path in &measured.closure {
        let file = measured.lib.join(path);
        let data = fs::read(&file).map_err(|err| format!("{} を読めない: {err}", file.display()))?;
        text.extend_from_slice(format!("\n{}\n{path}\n{}\n\n", "=".repeat(78), "-".repeat(78)).as_bytes());
        text.extend_from_slice(&data);
        if !text.ends_with(b"\n") {
            text.push(b'\n');
        }
    }
    Ok(text)
}

/// Measures with the zig that builds and compares with the list. Returns what the passing row says and the contents of
/// `SOURCE_FILE`.
pub(super) fn prepare(list: &List, env: &Tool) -> Result<(String, Vec<u8>), Vec<String>> {
    let one = |why: String| vec![why];
    let recorded = list
        .glibc
        .as_ref()
        .ok_or_else(|| one(format!("glibc: {LIST_REL} に [glibc] が無い")))?;
    let measured = measure(env).map_err(one)?;
    let start_source = digest(&measured.lib, &measured.closure).map_err(one)?;
    let other_sources = digest(&measured.lib, &measured.others).map_err(one)?;
    let found = differences(recorded, &start_source, &other_sources);
    if !found.is_empty() {
        return Err(found);
    }
    let summary = format!(
        "glibc の起動用のコンポーネント: 一覧の [glibc] と合う（ソースを入れる {} ファイル・ほかにリンクされる可能性がある {} ファイル）",
        measured.closure.len(),
        measured.others.len()
    );
    let text = source_text(&measured, &list.rust, &list.zig).map_err(one)?;
    Ok((summary, text))
}

#[cfg(test)]
mod tests;
