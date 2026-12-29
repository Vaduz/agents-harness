//! Copies the data to deliver into OUT_DIR/data, which `include_dir!` reads (→
//! docs/architecture.md#ソースと同梱データのディレクトリ).
//!
//! The source of truth lives under src/agents_harness/ (there are no two copies). include_dir reads a directory as a
//! whole and has no exclusions, so only the files that git tracks are copied (untracked files are not bundled). When git
//! cannot be launched (the build ran outside a git clone), it walks the directory and skips `__pycache__` and `.pyc`
//! (Python bytecode caches may remain in a clone).
//! What is copied is decided by the git index, so besides the directories, the index is also passed to cargo as a
//! condition for rerunning (→ docs/decisions/devtools.md#同梱ファイルの変更は-git-の-index-も見て-build-を回し直す).

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The locations to bundle (relative to src/agents_harness/). A trailing `/` means a directory. It includes the
/// locations of the delivery list (harness-delivery.toml) and the ledgers that the audit reads.
const ROOTS: &[&str] = &[
    "docs/",
    "prompts/",
    "skills/",
    "wiring/",
    "githooks/",
    "code/",
    "deps/",
    // The .ts files imported by the checkers in code/ and deps/.
    "_lib/git.ts",
    "_lib/options.ts",
    // The display language of the checkers.
    "_lib/lang.ts",
    // Translations of the output text. Not delivered; only the executable reads them.
    "locales/",
    // Template seeds. Each file is named after its path in the derived repository with .seed
    // appended, and is copied under that name (the only place that strips .seed is the reader,
    // crates/agents-harness/src/delivery/template_ledger.rs).
    "template/",
    // The CI workflow that the harness manages and delivers (.github/workflows/harness-checks.yml in a derived repository).
    "ci/",
    "bin/bootstrap",
    "harness-delivery.toml",
    "harness-features.toml",
    "harness-template.toml",
    "harness-tools.toml",
    "package.fragment.json",
    "tmuxp.yaml",
];

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let repo = manifest.join("../..");
    let package = repo.join("src/agents_harness");
    let out = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR")).join("data");
    let _ = fs::remove_dir_all(&out);
    fs::create_dir_all(&out).expect("cannot create OUT_DIR/data");
    let tracked_files = tracked(&repo);
    let from_git = tracked_files.is_some();
    let files = tracked_files.unwrap_or_else(|| walked(&package));
    for rel in &files {
        let to = out.join(rel);
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent).expect("cannot create a directory under OUT_DIR/data");
        }
        fs::copy(package.join(rel), &to).unwrap_or_else(|err| panic!("cannot copy {rel}: {err}"));
    }
    // All paths in the package (without contents). The rewriting of named references in delivered `.md` files uses
    // them to check whether the named target exists in the package (this includes README.md and others that are not
    // bundled).
    let all = tracked_all(&repo).unwrap_or_else(|| {
        let mut found = Vec::new();
        walk(&package, &package, &mut found);
        found.sort();
        found
    });
    fs::write(out.with_file_name("package-files.txt"), all.join("\n") + "\n").expect("cannot write package-files.txt");
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed={}", package.display());
    for root in ROOTS {
        println!(
            "cargo::rerun-if-changed={}",
            package.join(root.trim_end_matches('/')).display()
        );
    }
    // The files to copy are decided by the git index (the list of tracked files), so rerun when the index changes. Cargo
    // looks only at file timestamps, so merely running git add on a file that existed before the previous build did not
    // trigger a rerun, and that file was left out of the bundle.
    if from_git && let Some(index) = git_index(&repo) {
        println!("cargo::rerun-if-changed={}", index.display());
    }
}

/// The path of the git index (`git rev-parse --git-path index`; it follows worktrees and GIT_INDEX_FILE). None if git
/// cannot be launched.
fn git_index(repo: &Path) -> Option<PathBuf> {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["rev-parse", "--git-path", "index"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8(out.stdout).ok()?;
    let path = PathBuf::from(text.trim());
    Some(if path.is_absolute() { path } else { repo.join(path) })
}

/// The files that git tracks (relative to src/agents_harness/). None if git cannot be launched.
fn tracked(repo: &Path) -> Option<Vec<String>> {
    let pathspecs: Vec<String> = ROOTS.iter().map(|root| format!("src/agents_harness/{root}")).collect();
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["ls-files", "-z", "--"])
        .args(&pathspecs)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8(out.stdout).ok()?;
    let files: Vec<String> = text
        .split('\0')
        .filter(|path| !path.is_empty())
        .filter_map(|path| path.strip_prefix("src/agents_harness/").map(str::to_string))
        .collect();
    (!files.is_empty()).then_some(files)
}

/// All tracked files of the package (relative to src/agents_harness/). None if git cannot be launched.
fn tracked_all(repo: &Path) -> Option<Vec<String>> {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["ls-files", "-z", "--", "src/agents_harness"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8(out.stdout).ok()?;
    let files: Vec<String> = text
        .split('\0')
        .filter_map(|path| path.strip_prefix("src/agents_harness/").map(str::to_string))
        .collect();
    (!files.is_empty()).then_some(files)
}

/// The files collected by walking the directories (only when git cannot be launched). `__pycache__` and `.pyc` are
/// excluded.
fn walked(package: &Path) -> Vec<String> {
    let mut files = Vec::new();
    for root in ROOTS {
        let path = package.join(root.trim_end_matches('/'));
        if root.ends_with('/') {
            walk(package, &path, &mut files);
        } else if path.is_file() {
            files.push(root.to_string());
        }
    }
    files.sort();
    files
}

fn walk(package: &Path, dir: &Path, files: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name == "__pycache__" || name.ends_with(".pyc") {
            continue;
        }
        if path.is_dir() {
            walk(package, &path, files);
        } else if let Ok(rel) = path.strip_prefix(package) {
            files.push(rel.to_string_lossy().to_string());
        }
    }
}
