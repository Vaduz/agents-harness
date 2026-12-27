//! Three-way merge and how the base is chosen.

use std::collections::BTreeSet;
use std::fs;
use std::process::Stdio;

use super::git;
use crate::tempdir::TempDir;

/// Time to wait for `git merge-file` (seconds).
const MERGE_TIMEOUT: u64 = 60;
/// Prefix of the name of the temporary directory that holds the three versions.
const MERGE_PREFIX: &str = "harness-seed-merge-";
/// Exit code when the merge cannot be applied (255, including when git cannot be started).
const UNMERGEABLE: i32 = 255;

/// Result of a three-way merge. Returns (exit code of `git merge-file`, result). 0 means it applied cleanly.
///
/// `-p` only prints to standard output and rewrites no file (it can also be used with `--check`). The style of the markers
/// is specified every time instead of following the user's setting (`merge.conflictStyle`). 1 to 127 is the number of
/// conflicts, and anything larger means it cannot be applied. When git cannot be started, it times out, or it ends by a
/// signal, the result is 255.
pub fn merge_bytes(ours: &[u8], base: &[u8], theirs: &[u8], labels: [&str; 3]) -> (i32, Vec<u8>) {
    let Ok(folder) = TempDir::new(MERGE_PREFIX) else {
        return (UNMERGEABLE, Vec::new());
    };
    let mut paths = Vec::new();
    for (name, data) in [("ours", ours), ("base", base), ("theirs", theirs)] {
        let path = folder.path.join(name);
        if fs::write(&path, data).is_err() {
            return (UNMERGEABLE, Vec::new());
        }
        paths.push(path);
    }
    let mut command = crate::process::git::command();
    command
        .args(["-c", "merge.conflictStyle=merge", "merge-file", "-p"])
        .args(["-L", labels[0], "-L", labels[1], "-L", labels[2]])
        .args(&paths)
        .current_dir(&folder.path)
        .stdin(Stdio::null());
    match git::run(command, MERGE_TIMEOUT) {
        Some(done) => (done.code.unwrap_or(UNMERGEABLE), done.stdout),
        None => (UNMERGEABLE, Vec::new()),
    }
}

/// The base blob. None if it matches no version of the template.
///
/// `versions` are the template's versions of the path (newest first), `known` are the blobs the derived repository took
/// at the path, and `content` returns the content from a blob name. Starting from the newest matching version (B0), it
/// tries the versions newer than B0 from newest to oldest, and takes the first one for which merging with that version as
/// the base leaves `ours` unchanged. Keeping B0 would produce conflicts on lines nobody edited when the template fixes the
/// same line twice or more, in a derived repository that has already taken in the first fix.
pub fn seed_base(
    versions: &[String],
    known: &BTreeSet<String>,
    ours: &[u8],
    content: &mut dyn FnMut(&str) -> Vec<u8>,
) -> Option<String> {
    let index = versions.iter().position(|oid| known.contains(oid))?;
    let origin = &versions[index];
    for oid in &versions[..index] {
        let base = content(origin);
        let theirs = content(oid);
        let (code, merged) = merge_bytes(ours, &base, &theirs, ["派生リポジトリ", "基点", "テンプレート"]);
        if code == 0 && merged == ours {
            return Some(oid.clone());
        }
    }
    Some(origin.clone())
}

/// The largest product of the two line counts for which `common_lines_base` builds the table (4 million cells, about
/// 16 MB). A larger pair gets an empty base.
const COMMON_LINES_LIMIT: usize = 4_000_000;

/// The base for a file that has no base: the lines both `ours` and `theirs` have, in order (the longest common
/// subsequence of the lines). With this base, a line only `ours` has and a line only `theirs` has are both kept when
/// they sit at different places, and a conflict is left only where both added different lines in the same place. An
/// empty base would make the whole file one conflict whenever the two differ (→
/// docs/decisions/template.md#基点の無い-seed-は-init-が上書きマージスキップを聞き元を-orig-に退避する). When the table would be too large
/// (`COMMON_LINES_LIMIT`), the base is empty.
pub fn common_lines_base(ours: &[u8], theirs: &[u8]) -> Vec<u8> {
    let ours: Vec<&[u8]> = ours.split_inclusive(|byte| *byte == b'\n').collect();
    let theirs: Vec<&[u8]> = theirs.split_inclusive(|byte| *byte == b'\n').collect();
    if ours.len().saturating_mul(theirs.len()) > COMMON_LINES_LIMIT {
        return Vec::new();
    }
    let width = theirs.len() + 1;
    // table[i * width + j] is the length of the longest common subsequence of ours[i..] and theirs[j..].
    let mut table = vec![0u32; (ours.len() + 1) * width];
    for i in (0..ours.len()).rev() {
        for j in (0..theirs.len()).rev() {
            table[i * width + j] = if ours[i] == theirs[j] {
                table[(i + 1) * width + j + 1] + 1
            } else {
                table[(i + 1) * width + j].max(table[i * width + j + 1])
            };
        }
    }
    let mut base = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < ours.len() && j < theirs.len() {
        if ours[i] == theirs[j] {
            base.extend_from_slice(ours[i]);
            i += 1;
            j += 1;
        } else if table[(i + 1) * width + j] >= table[i * width + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    base
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn common_lines_base_keeps_the_shared_lines_in_order() {
        // Passing examples: the shared lines come out in order, whatever else each side has.
        assert_eq!(common_lines_base(b"a\nX\nb\n", b"a\nY\nb\n"), b"a\nb\n");
        assert_eq!(common_lines_base(b"a\nb\nc\n", b"a\nb\nc\n"), b"a\nb\nc\n");
        // Failing examples: no shared line gives an empty base, and an order that differs keeps only the longest run.
        assert!(common_lines_base(b"x\n", b"y\n").is_empty());
        assert!(common_lines_base(b"", b"y\n").is_empty());
        assert_eq!(common_lines_base(b"a\nb\nc\n", b"c\nb\na\n").len(), 2);
    }

    #[test]
    fn common_lines_base_lets_distant_additions_merge_and_leaves_a_conflict_for_the_same_place() {
        // Passing example: ours adds a line near the top and theirs adds one near the bottom, so the merge is clean and
        // keeps both (an empty base would conflict).
        let ours = b"a\nmine\nb\nc\n";
        let theirs = b"a\nb\nc\ntheirs\n";
        let base = common_lines_base(ours, theirs);
        let (code, merged) = merge_bytes(ours, &base, theirs, ["o", "b", "t"]);
        assert_eq!((code, merged.as_slice()), (0, &b"a\nmine\nb\nc\ntheirs\n"[..]));
        let (code, _) = merge_bytes(ours, b"", theirs, ["o", "b", "t"]);
        assert_ne!(code, 0, "an empty base conflicts");
        // Failing example: both add a different line in the same place, so one conflict is left.
        let ours = b"a\nmine\nb\n";
        let theirs = b"a\ntheirs\nb\n";
        let (code, _) = merge_bytes(ours, &common_lines_base(ours, theirs), theirs, ["o", "b", "t"]);
        assert_eq!(code, 1);
    }

    #[test]
    fn common_lines_base_is_empty_for_a_table_that_is_too_large() {
        // Failing example: a pair over the limit gets an empty base, without building the table.
        let big = "same\n".repeat(2_100);
        assert!(common_lines_base(big.as_bytes(), big.as_bytes()).is_empty());
        // Passing example: a pair under the limit keeps the lines.
        let small = "same\n".repeat(100);
        assert_eq!(common_lines_base(small.as_bytes(), small.as_bytes()), small.as_bytes());
    }
}
