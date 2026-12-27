//! Directories and files that only this user may put things in: the check that a place under the temporary directory, which every user of the machine shares, is
//! this user's own before anything is written into it, read from it or started in it
//! (→ docs/decisions/architecture.md#temp-の下の置き場は持ち主とディレクトリの形を確認してから使う).
//!
//! Two rules. A place only the harness makes is private: mode 0700 (`check_private`). A place other programs of the user may have made, or an earlier version
//! left, only has to be a directory itself, this user's, and closed for writing to the group and others (`check_owned`, 0755 passes).

use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::msg;

/// The user this process runs as.
pub fn own_uid() -> u32 {
    // SAFETY: getuid has no preconditions and cannot fail.
    unsafe { libc::getuid() }
}

/// `<tmp>/agents-harness-<uid>`, the root of what the harness keeps in the temporary directory for one user. An empty or relative `tmpdir` is `/tmp`.
pub fn user_temp_root(tmpdir: &str, uid: u32) -> PathBuf {
    let tmp = Some(Path::new(tmpdir))
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| Path::new("/tmp"));
    tmp.join(format!("agents-harness-{uid}"))
}

/// `user_temp_root` for this process.
pub fn user_temp() -> PathBuf {
    user_temp_root(&std::env::var("TMPDIR").unwrap_or_default(), own_uid())
}

/// Makes `dir` (and its missing parents) readable by the owner only. An existing path is left as it is.
pub fn make_dir(dir: &Path) -> Result<(), String> {
    if fs::symlink_metadata(dir).is_err()
        && let Err(err) = fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)
    {
        return Err(msg!(
            "message.dir_create",
            "{dir} を作れない: {err}",
            dir = dir.display(),
            err = err
        ));
    }
    Ok(())
}

/// Makes `dir` (and its parents) when missing, readable by the owner only, then checks it with `check_private`.
pub fn ensure_private(dir: &Path) -> Result<(), String> {
    make_dir(dir)?;
    check_private(dir)
}

fn metadata_of(dir: &Path) -> Result<fs::Metadata, String> {
    fs::symlink_metadata(dir).map_err(|err| {
        msg!(
            "message.dir_read",
            "{dir} を調べられない: {err}",
            dir = dir.display(),
            err = err
        )
    })
}

/// Err is the reason `dir` cannot be used: not a directory itself (a symbolic link is refused), not owned by this user, or open to the group or others. Those are the ways another user could read a message or
/// plant a file in the place, which matters most in the shared temporary directory.
pub fn check_private(dir: &Path) -> Result<(), String> {
    let meta = metadata_of(dir)?;
    if !meta.is_dir() || meta.uid() != own_uid() || meta.mode() & 0o077 != 0 {
        return Err(msg!(
            "message.dir_unsafe",
            "{dir} は使わない（ディレクトリ自身で、このユーザのもので、権限が 0700 でなければならない。symbolic link は断る）",
            dir = dir.display()
        ));
    }
    Ok(())
}

/// `ensure_private` for the parent of `dir`, then for `dir`: whoever owns the parent can put another directory in the place of `dir`, so the parent is checked first.
pub fn ensure_nested(dir: &Path) -> Result<(), String> {
    if let Some(parent) = dir.parent() {
        ensure_private(parent)?;
    }
    ensure_private(dir)
}

/// `check_private` for the parent of `dir`, then for `dir`. Makes nothing.
pub fn check_nested(dir: &Path) -> Result<(), String> {
    if let Some(parent) = dir.parent() {
        check_private(parent)?;
    }
    check_private(dir)
}

/// Err is the reason `dir` cannot be used by `uid`: not a directory itself, owned by another user, or writable by the group or others. Readable by others passes
/// (what an earlier version or another program made under the usual umask).
pub fn check_owned(dir: &Path, uid: u32) -> Result<(), String> {
    let meta = metadata_of(dir)?;
    if !meta.is_dir() {
        return Err(msg!(
            "private_dir.not_dir",
            "{dir} は使わない（ディレクトリ自身でない。symbolic link は断る）",
            dir = dir.display()
        ));
    }
    if meta.uid() != uid {
        return Err(msg!(
            "private_dir.not_owned",
            "{dir} は使わない（このユーザのものでない）",
            dir = dir.display()
        ));
    }
    if meta.mode() & 0o022 != 0 {
        return Err(msg!(
            "private_dir.writable",
            "{dir} は使わない（group か他人が書ける。`chmod go-w` で直す）",
            dir = dir.display()
        ));
    }
    Ok(())
}

/// `check_owned`, after taking the write bits of the group and others away from a directory of this user's own. For a place where an earlier version or another
/// program of the user may have left 0775 (umask 002). What is already inside may have been put there by someone else: read it with `read_own_file`.
pub fn tighten_owned(dir: &Path, uid: u32) -> Result<(), String> {
    let meta = metadata_of(dir)?;
    if meta.is_dir() && meta.uid() == uid && meta.mode() & 0o022 != 0 {
        // A failure is reported by the check below.
        let _ = fs::set_permissions(dir, fs::Permissions::from_mode(meta.mode() & 0o7755));
    }
    check_owned(dir, uid)
}

/// The text of `file`, only when it is a regular file of `uid`'s own. A symbolic link, a pipe, another user's file and a missing one all read as nothing.
pub fn read_own_file(file: &Path, uid: u32) -> Option<String> {
    let mut opened = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(file)
        .ok()?;
    let meta = opened.metadata().ok()?;
    if !meta.is_file() || meta.uid() != uid {
        return None;
    }
    let mut text = String::new();
    opened.read_to_string(&mut text).ok()?;
    Some(text)
}

/// Writes `bytes` to `file` whole: into a new file beside it (made for this write, readable by the owner only), then renamed over it, so a reader never sees half
/// and a symbolic link in either place is replaced instead of followed.
pub fn replace_file(file: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut name = file.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}", writer_mark()));
    replace_through(&file.with_file_name(name), file, bytes)
}

/// What a writer puts in the name of the new file it renames over another: `<pid>.<n>`, a new one at each call, so that two
/// writes never share that file, neither in two processes nor in two threads of one.
pub fn writer_mark() -> String {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    format!("{}.{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed))
}

/// `replace_file` with the name of the new file given.
fn replace_through(staging: &Path, file: &Path, bytes: &[u8]) -> io::Result<()> {
    // Left by a process that died with the same id.
    let _ = fs::remove_file(staging);
    let written = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(staging)
        .and_then(|mut made| made.write_all(bytes))
        .and_then(|()| fs::rename(staging, file));
    if written.is_err() {
        let _ = fs::remove_file(staging);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;
    use std::os::unix::fs::symlink;

    fn mode_of(path: &Path) -> u32 {
        fs::metadata(path).unwrap().permissions().mode() & 0o7777
    }

    fn made(base: &Path, name: &str, mode: u32) -> PathBuf {
        let dir = base.join(name);
        fs::create_dir(&dir).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(mode)).unwrap();
        dir
    }

    #[test]
    fn a_private_directory_passes_and_each_way_of_being_open_fails() {
        let scratch = TempDir::new("private-dir-").unwrap();
        let base = scratch.path.as_path();
        let fresh = base.join("a/b/c");
        ensure_private(&fresh).unwrap();
        assert_eq!(mode_of(&fresh), 0o700);
        assert_eq!(mode_of(&base.join("a")), 0o700);
        ensure_private(&fresh).unwrap();
        // Failing: open to the group, open to others, a file, a symbolic link to a good directory, a directory that is not there.
        for mode in [0o770, 0o707, 0o755] {
            assert!(
                check_private(&made(base, &format!("open{mode:o}"), mode)).is_err(),
                "{mode:o}"
            );
        }
        let file = base.join("file");
        fs::write(&file, "x").unwrap();
        assert!(check_private(&file).is_err());
        let link = base.join("link");
        symlink(&fresh, &link).unwrap();
        assert!(check_private(&link).is_err());
        assert!(ensure_private(&link).is_err());
        assert!(check_private(&base.join("missing")).is_err());
    }

    #[test]
    fn a_nested_directory_needs_its_parent_to_be_private_too() {
        let scratch = TempDir::new("private-dir-nested-").unwrap();
        let base = scratch.path.as_path();
        // Passing: both are made private. Failing: a parent another user could write into, and a parent that is a link, even with a private child inside.
        let good = base.join("root/leaf");
        ensure_nested(&good).unwrap();
        check_nested(&good).unwrap();
        let open = made(base, "open", 0o777);
        made(&open, "leaf", 0o700);
        assert!(ensure_nested(&open.join("leaf")).is_err());
        assert!(check_nested(&open.join("leaf")).is_err());
        let link = base.join("link");
        symlink(base.join("root"), &link).unwrap();
        assert!(ensure_nested(&link.join("leaf")).is_err());
        assert!(check_nested(&link.join("leaf")).is_err());
    }

    #[test]
    fn a_directory_others_can_only_read_is_owned_and_one_they_can_write_is_not() {
        let scratch = TempDir::new("private-dir-owned-").unwrap();
        let base = scratch.path.as_path();
        let uid = own_uid();
        for mode in [0o700, 0o755] {
            let dir = made(base, &format!("ok{mode:o}"), mode);
            check_owned(&dir, uid).unwrap();
            // Another user is not the owner of it.
            assert!(check_owned(&dir, uid + 1).is_err());
            assert!(tighten_owned(&dir, uid + 1).is_err());
            assert_eq!(mode_of(&dir), mode);
        }
        for mode in [0o775, 0o777, 0o1777] {
            let dir = made(base, &format!("open{mode:o}"), mode);
            assert!(check_owned(&dir, uid).is_err(), "{mode:o}");
            // Not this user's: nothing is changed.
            assert!(tighten_owned(&dir, uid + 1).is_err());
            assert_eq!(mode_of(&dir), mode);
            tighten_owned(&dir, uid).unwrap();
            assert_eq!(mode_of(&dir), mode & !0o022);
        }
        // A link is neither followed nor tightened.
        let target = made(base, "target", 0o777);
        let link = base.join("link");
        symlink(&target, &link).unwrap();
        assert!(tighten_owned(&link, uid).is_err());
        assert_eq!(mode_of(&target), 0o777);
    }

    #[test]
    fn only_a_regular_file_of_ones_own_is_read_and_a_link_is_replaced_not_followed() {
        let scratch = TempDir::new("private-dir-files-").unwrap();
        let base = scratch.path.as_path();
        let uid = own_uid();
        let mine = base.join("mine");
        fs::write(&mine, "kept").unwrap();
        assert_eq!(read_own_file(&mine, uid).as_deref(), Some("kept"));
        assert_eq!(read_own_file(&mine, uid + 1), None);
        let link = base.join("link");
        symlink(&mine, &link).unwrap();
        assert_eq!(read_own_file(&link, uid), None);
        assert_eq!(read_own_file(&base.join("missing"), uid), None);
        assert_eq!(read_own_file(base, uid), None);
        // Writing over a link, with another link waiting where the staging file goes, leaves both targets as they were.
        let staged = base.join("link.staged");
        symlink(&mine, &staged).unwrap();
        replace_through(&staged, &link, b"new").unwrap();
        assert_eq!(fs::read_to_string(&mine).unwrap(), "kept");
        assert_eq!(read_own_file(&link, uid).as_deref(), Some("new"));
        assert_eq!(mode_of(&link), 0o600);
        assert!(fs::symlink_metadata(&staged).is_err());
    }

    #[test]
    fn threads_that_replace_one_file_do_not_get_in_each_others_way() {
        let scratch = TempDir::new("private-dir-threads-").unwrap();
        let file = scratch.path.join("shared");
        let contents = ["a".repeat(8192), "b".repeat(8192)];
        replace_file(&file, contents[0].as_bytes()).unwrap();
        std::thread::scope(|scope| {
            for writer in 0..16 {
                let (file, contents) = (&file, &contents);
                scope.spawn(move || {
                    for _ in 0..100 {
                        replace_file(file, contents[writer % 2].as_bytes()).unwrap();
                        assert!(contents.contains(&fs::read_to_string(file).unwrap()));
                    }
                });
            }
        });
        let left: Vec<_> = fs::read_dir(&scratch.path)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(left, ["shared"]);
    }

    #[test]
    fn the_root_is_named_by_the_user_under_the_temporary_directory() {
        assert_eq!(user_temp_root("/t", 7), Path::new("/t/agents-harness-7"));
        for tmpdir in ["", "rel"] {
            assert_eq!(user_temp_root(tmpdir, 7), Path::new("/tmp/agents-harness-7"));
        }
    }
}
