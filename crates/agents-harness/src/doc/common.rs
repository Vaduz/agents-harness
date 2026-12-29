//! Helpers shared by the tools in `doc/` (→ src/agents_harness/docs/documentation.md#文書の検査は-4-本).
//!
//! The four checks (existence of references, notation, terms, periodic review) share the same way of reading the config, the
//! same set of target documents, the same regex for fences, and the same way of reading files. The decisions themselves
//! are not placed here (only "where to look" and "how to read").

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use crate::config::value::Value;
use crate::config::{self, defaults};
use crate::msg;
use crate::{delivery, languages, process};

thread_local! {
    /// Names that `tracked()` and `skip_unreadable()` excluded (in the form converted to replacement characters).
    /// Counted in the note of the summary line. Held per thread (doctor runs its items side by side on threads, so the
    /// counts of T06 and T07 must not mix. The processing of one tool proceeds in one thread, so on the CLI the count
    /// is that of the one tool run).
    static UNREADABLE: RefCell<BTreeSet<String>> = const { RefCell::new(BTreeSet::new()) };
}

/// The seconds the listing of the tracked files is given (`tracked()` and `tracked_or_timed_out()`).
pub const TRACKED_TIMEOUT: u64 = 15;

/// The root of the target repository.
pub fn root() -> &'static Path {
    config::repo_root::root()
}

/// Values of `[docs]` (a key that is not written uses its default). The only source is `[docs]` of
/// `.config/agent-harness.toml` in the repository.
pub fn settings() -> Vec<(String, Value)> {
    config::section::values("docs", &defaults::defaults("docs"))
}

/// A table of the config (`[docs.exempt]` etc. key → value). Empty if absent. The order is the order of the TOML
/// reader.
pub fn table(values: &[(String, Value)], name: &str) -> Vec<(String, Value)> {
    match config::typed::get(values, name) {
        Some(Value::Table(entries)) => entries.clone(),
        _ => Vec::new(),
    }
}

/// The keys of a table only.
pub fn table_keys(values: &[(String, Value)], name: &str) -> Vec<String> {
    table(values, name).into_iter().map(|(key, _)| key).collect()
}

/// Turns a value into the string of Python's `str(value)` (a string stays as it is).
pub fn value_text(value: &Value) -> String {
    value.python_str()
}

/// Tracked files (repository-relative). All of them if `patterns` is empty. A name that is not UTF-8 contains a
/// replacement character and the original file cannot be opened, so it is excluded from the check and counted
/// (→ docs/decisions/checks.md#読めない名前は開く渡すものでは対象から外して件数を知らせ一覧では置き換えたまま並べる).
pub fn tracked(patterns: &[&str]) -> Vec<String> {
    tracked_or_timed_out(patterns).unwrap_or_default()
}

/// `tracked()` that tells a time-out: None if the listing did not end in time (a listing that fails otherwise is empty, as in
/// `tracked()`). For T06 of doctor, which cannot say "there is no .md" when the listing did not end.
pub fn tracked_or_timed_out(patterns: &[&str]) -> Option<Vec<String>> {
    match languages::split_tracked_outcome(root(), patterns, TRACKED_TIMEOUT) {
        languages::Listing::Names(readable, unreadable) => {
            UNREADABLE.with_borrow_mut(|set| set.extend(unreadable));
            Some(readable)
        }
        languages::Listing::TimedOut => None,
        languages::Listing::Failed => Some(Vec::new()),
    }
}

/// If a name picked up from the file system cannot be represented in UTF-8, counts it in the form converted to
/// replacement characters and returns true.
pub fn skip_unreadable(name: &std::ffi::OsStr) -> bool {
    if name.to_str().is_some() {
        return false;
    }
    UNREADABLE.with_borrow_mut(|unreadable| unreadable.insert(name.to_string_lossy().into_owned()));
    true
}

/// Restarts the count of excluded names. It is called at
/// the entry of each tool so that a caller that runs several tools in one thread does not carry over the count of the
/// previous tool.
pub fn reset() {
    UNREADABLE.with_borrow_mut(BTreeSet::clear);
}

/// The one line of `claims` and `drift` when `[docs] enabled = false`.
pub fn nothing_checked_text() -> String {
    msg!(
        "doc.nothing_checked",
        "[docs] enabled = false なので、何もチェックしない"
    )
}

/// The note "files with names that are not UTF-8 are not looked at", added to the summary line. Empty if none was
/// excluded.
pub fn unreadable_note() -> String {
    let count = UNREADABLE.with_borrow(BTreeSet::len);
    if count > 0 {
        msg!(
            "docs.unreadable_note",
            "・名前が UTF-8 でないファイル {count} 件はチェックしない",
            count = count
        )
    } else {
        String::new()
    }
}

/// All tracked .md files (repository-relative).
pub fn tracked_markdown() -> Vec<String> {
    tracked(&["*.md"])
}

/// `tracked_markdown()` that tells a time-out (None; see `tracked_or_timed_out`).
pub fn tracked_markdown_or_timed_out() -> Option<Vec<String>> {
    tracked_or_timed_out(&["*.md"])
}

/// The predicate "this .md is not listed in the exemption table". A file is an exact match of the path; a directory is
/// a prefix with a trailing `/`.
pub fn not_exempt(exempt: &[String], exempt_dirs: &[String]) -> impl Fn(&str) -> bool + use<> {
    let exempt: BTreeSet<String> = exempt.iter().cloned().collect();
    let dirs: Vec<String> = exempt_dirs.to_vec();
    move |path: &str| !exempt.contains(path) && !dirs.iter().any(|dir| path.starts_with(dir.as_str()))
}

/// The predicate "this file is not left out by `[docs.exempt]` and `[docs.exempt_dirs]`". Not only the .md files: the
/// sources whose comments name documents and the ADRs are left out of their checks by the same two tables.
pub fn not_exempted(values: &[(String, Value)]) -> impl Fn(&str) -> bool + use<> {
    not_exempt(&table_keys(values, "EXEMPT"), &table_keys(values, "EXEMPT_DIRS"))
}

/// The .md files that become check targets (all tracked .md files minus `[docs.exempt]`, `[docs.exempt_dirs]` and the
/// delivered files).
pub fn target_docs(values: &[(String, Value)]) -> Vec<String> {
    let keep = not_exempted(values);
    delivery::tree::not_delivered(tracked_markdown())
        .into_iter()
        .filter(|path| keep(path))
        .collect()
}

/// Python's `path.read_text(encoding="utf-8")`. None if it cannot be read as UTF-8. As in Python's universal newlines,
/// reads `\r\n` and `\r` as `\n`.
pub fn read_text(path: &Path) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    let text = String::from_utf8(bytes).ok()?;
    Some(universal_newlines(&text))
}

/// Reads `\r\n` and `\r` as `\n` (the default of Python's text reading).
pub fn universal_newlines(text: &str) -> String {
    if text.contains('\r') {
        text.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        text.to_string()
    }
}

/// The number of characters (Python's `len(str)`. The number of code points).
pub fn char_len(text: &str) -> usize {
    text.chars().count()
}

// --- Handling of paths that gives the answers of CPython's pathlib and posixpath (origin and PSF notice: crate::pypath) ---

/// Lexical normalization of pathlib (drops `.` and repeated `/`. Keeps `..`).
pub fn pure(path: &Path) -> PathBuf {
    path.components().collect()
}

/// Python's `Path.resolve()` (follows symlinks for the parts that exist, and folds the parts that do not exist
/// lexically). Lexical normalization if it cannot be resolved.
pub fn resolve(path: &Path) -> PathBuf {
    config::repo_root::resolve(path).unwrap_or_else(|| pure(path))
}

/// The string of `path.resolve().relative_to(ROOT.resolve())`. None if outside the clone. The root of the clone itself is
/// `.`.
pub fn shown(path: &Path) -> Option<String> {
    static ROOT_REAL: OnceLock<PathBuf> = OnceLock::new();
    let base = ROOT_REAL.get_or_init(|| resolve(root()));
    let relative = resolve(path).strip_prefix(base).ok()?.to_path_buf();
    let text = relative.to_string_lossy().into_owned();
    Some(if text.is_empty() { ".".to_string() } else { text })
}

/// Whether the name is a `.md` file (`suffix == ".md"` of pathlib. A name that is only `.md` has no extension).
pub fn is_markdown_name(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension == "md")
}

/// Runs git with `args` and passes `input` to standard input (cut off after `timeout` seconds). None if it cannot be
/// launched or times out. The output is read as UTF-8, and unreadable bytes are replaced. Standard input is passed from
/// a temporary file (so that, even if git exits before finishing reading, it does not exit silently on SIGPIPE →
/// docs/decisions/architecture.md#子の標準入力にはパイプでなく一時ファイルを開いて渡す).
pub fn git_input(args: &[&str], input: &str, timeout: u64) -> Option<process::Done> {
    let stdin = crate::stdin_file::stdin_with(input.as_bytes()).ok()?;
    let mut command = process::git::command();
    command.args(args).current_dir(root()).stdin(stdin);
    let raw = process::timed::run_prepared(&mut command, Duration::from_secs(timeout)).ok()?;
    Some(process::Done {
        code: raw.code,
        stdout: String::from_utf8_lossy(&raw.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&raw.stderr).into_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The count of names that are not UTF-8 is kept per thread (it does not mix even if doctor runs T06 and T07 side
    /// by side).
    #[test]
    fn unreadable_names_are_counted_per_thread() {
        use std::os::unix::ffi::OsStrExt;
        reset();
        assert!(skip_unreadable(std::ffi::OsStr::from_bytes(b"bad\xff.md")));
        assert!(!skip_unreadable(std::ffi::OsStr::new("good.md")));
        assert_eq!(unreadable_note(), "・名前が UTF-8 でないファイル 1 件はチェックしない");
        let other = std::thread::spawn(unreadable_note).join().expect("thread");
        assert_eq!(other, "", "the count of another thread is visible");
        reset();
        assert_eq!(unreadable_note(), "");
    }
}
