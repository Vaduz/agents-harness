//! The writes that follow the plan: the files, the copies kept beside them, the objects in the git of the derived
//! repository, and the record. A file is written through a temporary file beside it, so that a write that stops halfway
//! leaves no cut file.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use regex::Regex;

use crate::agents::template::git;
use crate::agents::template::place::{SEED_MERGE_NAME, SEED_MERGE_ROOT, overwritten_rel, seed_merge_rel};
use crate::agents::template::plan::{Action, Plan};
use crate::agents::template::source::Source;
use crate::blob::ObjectFormat;
use crate::delivery::template_ledger::blob_of;
use crate::delivery::template_ledger::record::{RECORD, render_record};
use crate::delivery::tree::is_symlink;
use crate::msg;
use crate::tempdir::TempDir;

/// The locations of conflict results printed up to the previous run (`tmp/<date>-harness-seed-merge`). The date does
/// not matter.
fn stale_seed_merge_dirs(dst: &Path) -> Vec<PathBuf> {
    let root = dst.join(SEED_MERGE_ROOT);
    if !root.is_dir() {
        return Vec::new();
    }
    let Ok(pattern) = Regex::new(&format!(r"^\d{{4}}-\d{{2}}-\d{{2}}-{SEED_MERGE_NAME}$")) else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(&root) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| pattern.is_match(name))
                && path.is_dir()
                && !is_symlink(path)
        })
        .collect();
    out.sort();
    out
}

/// The name of the temporary file `write_file` writes first: `.<name>.harness-tmp` next to `path`. The name is fixed, so a
/// file left by a run that was killed is replaced by the next run that writes the same file.
fn temp_beside(path: &Path) -> PathBuf {
    let name = path.file_name().map_or_default(|name| name.to_string_lossy());
    path.with_file_name(format!(".{name}.harness-tmp"))
}

/// Writes `data` to `path` (the parent directories are also created). It writes to a temporary file in the same
/// directory and then renames it over `path`, so that a write that stops halfway (a full disk, a killed process) does not
/// leave a cut file at `path` (→ docs/decisions/template.md#seed-を当てる途中で書けなくなったときは戻さず打ち直しで収束させる).
/// An existing file keeps its permissions (the execute bit too), and a file that cannot be written to still fails, as
/// before. A symlink is written through, as before, and is not replaced.
fn write_file(path: &Path, data: &[u8]) -> Result<(), String> {
    let failed = |path: &Path, err: std::io::Error| {
        msg!(
            "template.cannot_write",
            "{path} を書けない: {err}",
            path = path.display(),
            err = err
        )
    };
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| failed(parent, err))?;
    }
    let mut permissions = None;
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() => {
            // The file must be open for writing, as `fs::write` needs; a read-only file stays unwritten.
            fs::OpenOptions::new()
                .write(true)
                .open(path)
                .map_err(|err| failed(path, err))?;
            permissions = Some(meta.permissions());
        }
        Ok(_) => return fs::write(path, data).map_err(|err| failed(path, err)),
        Err(_) => {}
    }
    let temp = temp_beside(path);
    let written = (|| -> std::io::Result<()> {
        if temp.symlink_metadata().is_ok_and(|meta| !meta.is_dir()) {
            fs::remove_file(&temp)?;
        }
        let mut file = fs::OpenOptions::new().write(true).create_new(true).open(&temp)?;
        file.write_all(data)?;
        if let Some(permissions) = permissions {
            file.set_permissions(permissions)?;
        }
        drop(file);
        fs::rename(&temp, path)
    })();
    if let Err(err) = written {
        let _ = fs::remove_file(&temp);
        return Err(failed(path, err));
    }
    Ok(())
}

/// Writes according to the plan. Save -> place, overwrite, and merge -> output of conflicts and files with no base (the
/// location from the previous run is deleted and recreated) -> record. Returns Ok(()) or Err(the reason a write
/// failed).
pub fn apply(dst: &Path, source: &Source, plan: &Plan) -> Result<(), String> {
    let backups = dst.join(overwritten_rel());
    for (rel, action) in plan.files() {
        let target = dst.join(rel);
        match action {
            Action::Overwrite => {
                let ours = fs::read(&target).map_err(|err| {
                    msg!(
                        "template.cannot_read",
                        "{target} を読めない: {err}",
                        target = target.display(),
                        err = err
                    )
                })?;
                write_file(&backups.join(rel), &ours)?;
                write_file(&target, &source.files[rel])?;
            }
            Action::Place | Action::Stale | Action::Scaffold => write_file(&target, &source.files[rel])?,
            Action::Merge(merged) => write_file(&target, merged)?,
            Action::ReplaceKeep(kept) => {
                keep_copy(dst, rel, kept)?;
                write_file(&target, &source.files[rel])?;
            }
            Action::MergeKeep(merged, kept) => {
                keep_copy(dst, rel, kept)?;
                write_file(&target, merged)?;
            }
            _ => {}
        }
    }
    for stale in stale_seed_merge_dirs(dst) {
        fs::remove_dir_all(&stale).map_err(|err| {
            msg!(
                "template.cannot_remove",
                "{stale} を削除できない: {err}",
                stale = stale.display(),
                err = err
            )
        })?;
    }
    let folder = dst.join(seed_merge_rel());
    for (rel, action) in plan.files() {
        match action {
            Action::Conflict(merged, _) | Action::Broken(merged) => write_file(&folder.join(rel), merged)?,
            Action::NoBase | Action::LostBase | Action::OtherVersion { .. } | Action::OtherLanguage(_) => {
                write_file(&folder.join(rel), &source.files[rel])?;
            }
            _ => {}
        }
    }
    // The content of the recorded version is kept for the files that do not hold it: recorded as arranged by hand, or
    // merged. For a merged file a failure is only reported: the files are written by now, and all that is lost is the
    // base of the next version.
    let merged: Vec<&String> = plan
        .files()
        .filter(|(_, action)| matches!(action, Action::Merge(_) | Action::MergeKeep(..)))
        .map(|(rel, _)| rel)
        .collect();
    if !merged.is_empty()
        && let Err(why) = keep_objects(dst, source, &merged)
    {
        eprintln!("{why}");
    }
    let resolved: Vec<&String> = plan
        .files()
        .filter(|(_, action)| *action == Action::Resolved)
        .map(|(rel, _)| rel)
        .collect();
    if !resolved.is_empty() && !keep_objects(dst, source, &resolved)? {
        eprintln!(
            "{}",
            msg!(
                "template.sha256_tree",
                "SHA-256 の clone なので、反映したバージョンの内容を git の object に書いていない（記録にある SHA-1 の名前では参照できない）。次のバージョンでは「前に反映したバージョンの内容が無い」と表示する"
            )
        );
    }
    if plan.record_changed {
        write_file(&dst.join(RECORD), render_record(&plan.record, source.lang).as_bytes())?;
    }
    Ok(())
}

/// Copies the local file `rel` to `kept` (both relative to the repository) before it is written. The copy keeps the
/// permissions. An existing `kept` is never overwritten (the plan chose a name that did not exist, so this is only a
/// guard against a file made after the plan).
fn keep_copy(dst: &Path, rel: &str, kept: &str) -> Result<(), String> {
    let (from, to) = (dst.join(rel), dst.join(kept));
    if to.symlink_metadata().is_ok() {
        return Err(msg!(
            "template.keep_exists",
            "{kept} がすでにあるので、{rel} の元のファイルをコピーできない（前のコピーは上書きしない。何も書いていない）",
            kept = kept,
            rel = rel
        ));
    }
    fs::copy(&from, &to).map(|_| ()).map_err(|err| {
        msg!(
            "template.keep_failed",
            "{rel} の元のファイルを {kept} にコピーできない: {err}",
            rel = rel,
            kept = kept,
            err = err
        )
    })
}

/// Writes the bundled current version of a file recorded with `--resolved` or merged to the object store of the derived
/// repository (`git hash-object -w`; it changes neither refs nor the working tree). This is so that the next version of
/// the template can read the recorded version as the base of the three-way merge (→
/// docs/decisions/template.md#template-apply---resolved-は同梱の今のバージョンを記録する). The object is not reachable from any commit, so
/// `git gc` may delete it, and it does not reach other clones. Returns Ok(whether it wrote). In a SHA-256 clone, it
/// cannot be looked up by the SHA-1 name in the record, so it writes nothing and returns Ok(false).
fn keep_objects(dst: &Path, source: &Source, paths: &[&String]) -> Result<bool, String> {
    let answer = git::git_bytes(dst, &["rev-parse", "--show-object-format"]).unwrap_or_default();
    if ObjectFormat::from_answer(&String::from_utf8_lossy(&answer)) != ObjectFormat::Sha1 {
        return Ok(false);
    }
    let folder = TempDir::new("harness-seed-resolved-")
        .map_err(|err| msg!("template.no_temp", "一時ディレクトリを作れない: {err}", err = err))?;
    for rel in paths {
        let data = &source.files[rel.as_str()];
        let file = folder.path.join("theirs");
        fs::write(&file, data).map_err(|err| {
            msg!(
                "template.cannot_write_file",
                "{file} を書けない: {err}",
                file = file.display(),
                err = err
            )
        })?;
        let file_arg = file.to_string_lossy();
        let out = git::git_bytes(dst, &["hash-object", "-w", "--no-filters", &file_arg]).ok_or_else(|| {
            msg!(
                "template.object_write_failed",
                "{rel} の同梱のバージョンを git の object に書けない（git hash-object -w が失敗した）",
                rel = rel
            )
        })?;
        let written = String::from_utf8_lossy(&out).trim().to_string();
        if written != blob_of(data) {
            return Err(msg!(
                "template.object_name_mismatch",
                "{rel} の同梱のバージョンの object の名前が、同梱の一覧と合わない（git: {written}・一覧: {ledger}）",
                rel = rel,
                written = written,
                ledger = blob_of(data)
            ));
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::template::output::test_support::{plan_of, put, read, scratch, source_of};

    #[test]
    fn overwrite_saves_the_local_content_before_it_writes() {
        // Passing example: the local content goes to the save location, then the seed is written.
        let dir = scratch();
        let dst = &dir.path;
        put(dst, "README.md", "手元\n");
        let source = source_of(&[("README.md", "seed\n")]);
        let plan = plan_of(vec![("README.md", Action::Overwrite)], false);
        apply(dst, &source, &plan).expect("can write");
        assert_eq!(read(dst, "README.md").as_deref(), Some("seed\n"));
        assert_eq!(
            read(dst, &format!("{}/README.md", overwritten_rel())).as_deref(),
            Some("手元\n")
        );
        // Failing example: the save location cannot be made (`tmp` is a file). The local content is not overwritten, and
        // the record is not written either.
        let dir = scratch();
        let dst = &dir.path;
        put(dst, "README.md", "手元\n");
        put(dst, "tmp", "ファイル\n");
        let plan = plan_of(vec![("README.md", Action::Overwrite)], true);
        let why = apply(dst, &source, &plan).expect_err("wrote although the backup cannot be written");
        assert!(why.contains(&dst.join("tmp").display().to_string()), "{why}");
        assert_eq!(
            read(dst, "README.md").as_deref(),
            Some("手元\n"),
            "overwrote although no backup can be made"
        );
        assert_eq!(read(dst, "tmp").as_deref(), Some("ファイル\n"));
        assert!(!dst.join(RECORD).exists(), "wrote the record although writing failed");
        // Failing example: the local file cannot be read (it is a directory). Nothing is created.
        let dir = scratch();
        let dst = &dir.path;
        fs::create_dir_all(dst.join("README.md")).unwrap();
        let plan = plan_of(vec![("README.md", Action::Overwrite)], true);
        let why = apply(dst, &source, &plan).expect_err("wrote although the file cannot be read");
        assert!(why.contains(&dst.join("README.md").display().to_string()), "{why}");
        assert!(dst.join("README.md").is_dir());
        assert!(
            !dst.join("tmp").exists() && !dst.join(RECORD).exists(),
            "created something although reading failed"
        );
    }

    #[test]
    fn keeping_a_copy_comes_before_the_write_and_never_replaces_a_copy() {
        use std::os::unix::fs::PermissionsExt;
        // Passing example: the local file is copied (with its permissions) to the kept name, then replaced, for both a
        // replacement and a merge.
        let source = source_of(&[("a.md", "seed a\n"), ("b.md", "seed b\n")]);
        let dir = scratch();
        let dst = &dir.path;
        put(dst, "a.md", "手元 a\n");
        put(dst, "b.md", "手元 b\n");
        fs::set_permissions(dst.join("a.md"), fs::Permissions::from_mode(0o750)).unwrap();
        let plan = plan_of(
            vec![
                ("a.md", Action::ReplaceKeep("a.md.orig".to_string())),
                (
                    "b.md",
                    Action::MergeKeep(b"merged b\n".to_vec(), "b.md.orig".to_string()),
                ),
            ],
            false,
        );
        apply(dst, &source, &plan).expect("can write");
        assert_eq!(read(dst, "a.md").as_deref(), Some("seed a\n"));
        assert_eq!(read(dst, "b.md").as_deref(), Some("merged b\n"));
        assert_eq!(read(dst, "a.md.orig").as_deref(), Some("手元 a\n"));
        assert_eq!(read(dst, "b.md.orig").as_deref(), Some("手元 b\n"));
        assert_eq!(
            fs::metadata(dst.join("a.md.orig")).unwrap().permissions().mode() & 0o777,
            0o750,
            "the copy does not keep the permissions"
        );
        // Failing example: the kept name already exists (a file made after the plan, or a symlink, even a dangling one
        // that a copy would write through). The earlier copy is not crushed and the local file is not replaced.
        for make in [0, 1] {
            let dir = scratch();
            let dst = &dir.path;
            put(dst, "a.md", "手元 a\n");
            let outside = scratch();
            if make == 0 {
                put(dst, "a.md.orig", "前の写し\n");
            } else {
                std::os::unix::fs::symlink(outside.path.join("target"), dst.join("a.md.orig")).unwrap();
            }
            let plan = plan_of(vec![("a.md", Action::ReplaceKeep("a.md.orig".to_string()))], true);
            let why = apply(dst, &source, &plan).expect_err("wrote although the copy exists");
            assert!(why.contains("a.md.orig"), "{why}");
            assert_eq!(
                read(dst, "a.md").as_deref(),
                Some("手元 a\n"),
                "replaced although it cannot be copied"
            );
            assert!(!outside.path.join("target").exists(), "wrote to the symlink target");
            assert!(!dst.join(RECORD).exists());
            if make == 0 {
                assert_eq!(
                    read(dst, "a.md.orig").as_deref(),
                    Some("前の写し\n"),
                    "destroyed the previous copy"
                );
            }
        }
        // Failing example: the copy cannot be made (the directory of the kept name is missing). The local file is not
        // replaced.
        let dir = scratch();
        let dst = &dir.path;
        put(dst, "b.md", "手元 b\n");
        let plan = plan_of(
            vec![(
                "b.md",
                Action::MergeKeep(b"merged b\n".to_vec(), "no-such-dir/b.md.orig".to_string()),
            )],
            false,
        );
        let why = apply(dst, &source, &plan).expect_err("wrote although it cannot be copied");
        assert!(why.contains("no-such-dir/b.md.orig"), "{why}");
        assert_eq!(
            read(dst, "b.md").as_deref(),
            Some("手元 b\n"),
            "replaced although it cannot be copied"
        );
    }

    #[test]
    fn a_failed_write_stops_there_and_leaves_the_record_unwritten() {
        // Failing example: the second file cannot be written. The first, already written, stays; the record that tells
        // what was applied is not written (apply stops at the first error and does not roll back).
        let source = source_of(&[("a.md", "seed a\n"), ("blocked/b.md", "seed b\n")]);
        let dir = scratch();
        let dst = &dir.path;
        put(dst, "blocked", "ファイル\n");
        let plan = plan_of(vec![("a.md", Action::Place), ("blocked/b.md", Action::Place)], true);
        let why = apply(dst, &source, &plan).expect_err("succeeded although it cannot write");
        assert!(why.contains(&dst.join("blocked").display().to_string()), "{why}");
        assert_eq!(read(dst, "a.md").as_deref(), Some("seed a\n"));
        assert_eq!(read(dst, "blocked").as_deref(), Some("ファイル\n"));
        assert!(!dst.join(RECORD).exists(), "wrote the record although writing failed");
        // Passing example: when every file is written, the record is written too (only when it changes).
        let dir = scratch();
        let dst = &dir.path;
        let written = plan_of(vec![("a.md", Action::Place), ("sub/b.md", Action::Place)], true);
        let source = source_of(&[("a.md", "seed a\n"), ("sub/b.md", "seed b\n")]);
        apply(dst, &source, &written).expect("can write");
        assert_eq!(read(dst, "sub/b.md").as_deref(), Some("seed b\n"));
        assert!(dst.join(RECORD).is_file());
        let dir = scratch();
        apply(&dir.path, &source, &plan_of(vec![("a.md", Action::Place)], false)).expect("can write");
        assert!(
            !dir.path.join(RECORD).exists(),
            "wrote the record although it does not change"
        );
    }

    #[test]
    fn a_file_is_written_through_a_temporary_file_that_never_stays() {
        use std::os::unix::fs::PermissionsExt;
        // Passing example: an existing executable file gets the new content and keeps its permissions, and no
        // temporary file stays beside it. A new file is created with its parent directories.
        let dir = scratch();
        let dst = &dir.path;
        put(dst, "run.sh", "old\n");
        fs::set_permissions(dst.join("run.sh"), fs::Permissions::from_mode(0o755)).unwrap();
        write_file(&dst.join("run.sh"), b"new\n").expect("can write");
        assert_eq!(read(dst, "run.sh").as_deref(), Some("new\n"));
        let mode = fs::metadata(dst.join("run.sh")).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o755, "did not keep the permissions");
        write_file(&dst.join("sub/new.md"), b"fresh\n").expect("can write");
        assert_eq!(read(dst, "sub/new.md").as_deref(), Some("fresh\n"));
        assert!(!dst.join(".run.sh.harness-tmp").exists() && !dst.join("sub/.new.md.harness-tmp").exists());
        // Failing example: if the old write was cut (a full disk), the cut file must not be left at the destination. Here
        // the temporary name is taken by a directory, so the write fails; the destination keeps its old content and the
        // directory is not touched.
        put(dst, "keep.md", "old\n");
        fs::create_dir_all(dst.join(".keep.md.harness-tmp")).unwrap();
        let why = write_file(&dst.join("keep.md"), b"new\n").expect_err("succeeded although it cannot write");
        assert!(why.contains("keep.md"), "{why}");
        assert_eq!(read(dst, "keep.md").as_deref(), Some("old\n"));
        assert!(dst.join(".keep.md.harness-tmp").is_dir());
    }

    #[test]
    fn a_temporary_file_left_by_a_killed_run_is_replaced_by_the_next_write() {
        // Passing example: a file cut by a killed run is left under the temporary name, never at the destination; the
        // next write of the same file replaces it and leaves nothing behind.
        let dir = scratch();
        let dst = &dir.path;
        put(dst, ".a.md.harness-tmp", "切れ");
        assert!(!dst.join("a.md").exists());
        write_file(&dst.join("a.md"), b"seed a\n").expect("can write");
        assert_eq!(read(dst, "a.md").as_deref(), Some("seed a\n"));
        assert!(!dst.join(".a.md.harness-tmp").exists());
    }

    #[test]
    fn a_symlink_is_written_through_and_a_read_only_file_stays_unwritten() {
        use std::os::unix::fs::PermissionsExt;
        // Passing example: a symlink is written through to what it points to, as `fs::write` did, and stays a symlink.
        let dir = scratch();
        let dst = &dir.path;
        put(dst, "real.md", "old\n");
        std::os::unix::fs::symlink("real.md", dst.join("link.md")).unwrap();
        write_file(&dst.join("link.md"), b"new\n").expect("can write");
        assert_eq!(read(dst, "real.md").as_deref(), Some("new\n"));
        assert!(is_symlink(&dst.join("link.md")));
        assert!(!dst.join(".link.md.harness-tmp").exists());
        // Failing example: a file that does not allow writing is not replaced by renaming over it (the directory allows
        // it, the file does not). Skipped when the process can write to it anyway (root).
        put(dst, "locked.md", "mine\n");
        fs::set_permissions(dst.join("locked.md"), fs::Permissions::from_mode(0o444)).unwrap();
        if fs::OpenOptions::new().write(true).open(dst.join("locked.md")).is_err() {
            write_file(&dst.join("locked.md"), b"seed\n").expect_err("replaced a file that does not allow writing");
            assert_eq!(read(dst, "locked.md").as_deref(), Some("mine\n"));
            assert!(!dst.join(".locked.md.harness-tmp").exists());
        }
    }

    #[test]
    fn only_the_dated_seed_merge_folders_are_removed() {
        // The conflict output of earlier runs (`tmp/<date>-harness-seed-merge`) is removed and made again, and nothing
        // else under `tmp/` is: not the save location, not a folder of another name, not a file or a symlink of the
        // same name (a symlink is not followed, and what it points at stays).
        let source = source_of(&[("a.md", "seed a\n")]);
        let dir = scratch();
        let dst = &dir.path;
        let outside = scratch();
        put(&outside.path, "precious.txt", "外のファイル\n");
        put(dst, "tmp/2020-01-01-harness-seed-merge/old.md", "古い出力\n");
        put(dst, "tmp/2021-05-05-harness-seed-merge/old.md", "古い出力\n");
        put(dst, "tmp/2020-01-01-harness-seed-overwritten/saved.md", "退避\n");
        put(dst, "tmp/x-harness-seed-merge/other.md", "別の名前\n");
        put(dst, "tmp/2022-02-02-harness-seed-merge", "ファイル\n");
        std::os::unix::fs::symlink(&outside.path, dst.join("tmp/2023-03-03-harness-seed-merge")).unwrap();
        let before = stale_seed_merge_dirs(dst);
        assert_eq!(
            before,
            vec![
                dst.join("tmp/2020-01-01-harness-seed-merge"),
                dst.join("tmp/2021-05-05-harness-seed-merge")
            ]
        );
        let plan = plan_of(vec![("a.md", Action::Conflict(b"<<<<<<<\n".to_vec(), 1))], false);
        apply(dst, &source, &plan).expect("can write");
        assert!(!dst.join("tmp/2020-01-01-harness-seed-merge").exists());
        assert!(!dst.join("tmp/2021-05-05-harness-seed-merge").exists());
        assert_eq!(
            read(dst, "tmp/2020-01-01-harness-seed-overwritten/saved.md").as_deref(),
            Some("退避\n")
        );
        assert_eq!(
            read(dst, "tmp/x-harness-seed-merge/other.md").as_deref(),
            Some("別の名前\n")
        );
        assert_eq!(
            read(dst, "tmp/2022-02-02-harness-seed-merge").as_deref(),
            Some("ファイル\n")
        );
        assert!(is_symlink(&dst.join("tmp/2023-03-03-harness-seed-merge")));
        assert_eq!(read(&outside.path, "precious.txt").as_deref(), Some("外のファイル\n"));
        // The new output is written, and the file of the derived repository is not changed.
        assert_eq!(
            read(dst, &format!("{}/a.md", seed_merge_rel())).as_deref(),
            Some("<<<<<<<\n")
        );
        assert!(!dst.join("a.md").exists());
    }

    #[test]
    fn resolved_writes_the_object_only_where_the_name_can_be_found() {
        // Passing example: in a SHA-1 clone, the bundled content goes to the object store under the name the ledger uses.
        // Failing example: in a SHA-256 clone, nothing is written (the record's SHA-1 name cannot find it).
        let body = "同梱の今のバージョン\n";
        let source = source_of(&[("a.md", body)]);
        let rel = "a.md".to_string();
        let objects = |dst: &Path| -> usize {
            let listing = git::git_bytes(dst, &["count-objects", "-v"]).unwrap_or_default();
            String::from_utf8_lossy(&listing)
                .lines()
                .find_map(|line| line.strip_prefix("count: "))
                .and_then(|count| count.trim().parse().ok())
                .unwrap_or(usize::MAX)
        };
        let dir = scratch();
        let dst = &dir.path;
        assert!(crate::process::git::git_in(dst, &["init", "-q", "."], 60).is_some_and(|done| done.success()));
        assert_eq!(keep_objects(dst, &source, &[&rel]), Ok(true));
        assert_eq!(objects(dst), 1);
        assert!(git::git_bytes(dst, &["cat-file", "-e", &blob_of(body.as_bytes())]).is_some());
        let dir = scratch();
        let dst = &dir.path;
        let made = crate::process::git::git_in(dst, &["init", "-q", "--object-format=sha256", "."], 60);
        if !made.is_some_and(|done| done.success()) {
            crate::not_run::case("this git cannot create a SHA-256 clone", "the set with a SHA-256 clone");
            return;
        }
        assert_eq!(keep_objects(dst, &source, &[&rel]), Ok(false));
        assert_eq!(objects(dst), 0, "wrote an object to a SHA-256 clone");
    }

    #[test]
    fn resolved_fails_without_a_clone_and_writes_no_record() {
        // Failing example: the directory is not a git clone, so the object cannot be written. apply reports it and does
        // not write the record.
        let source = source_of(&[("a.md", "seed\n")]);
        let dir = scratch();
        let dst = &dir.path;
        let plan = plan_of(vec![("a.md", Action::Resolved)], true);
        let why = apply(dst, &source, &plan).expect_err("succeeded although the object cannot be written");
        assert!(why.contains("a.md"), "{why}");
        assert!(!dst.join(RECORD).exists(), "wrote the record although writing failed");
        assert!(!dst.join("a.md").exists(), "--resolved wrote the file");
    }
}
