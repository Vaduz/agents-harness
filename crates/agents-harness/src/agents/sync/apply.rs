//! Write as planned (`apply()`, `report_applied()`). The child `record` holds the rewriting of the text of the record.
//!
//! The order is delete → files → symlinks → merge → core.hooksPath → record. The record is written last (so that a sync
//! that stopped halfway is not recorded as "delivered").

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::Path;

use super::plan::{Plan, diff};
use crate::delivery::{self, list::Ledger};
use crate::pyjson;
use crate::{githooks, msg, pin};

mod record;

pub(super) use record::rewrite_record;

/// Of the parents of the deleted files, delete the directories that became empty, deepest first. Non-empty ones are
/// left alone.
fn prune_empty_dirs(root: &Path, removed: &[String]) {
    let mut parents: BTreeSet<Vec<&str>> = BTreeSet::new();
    for rel in removed {
        let parts: Vec<&str> = rel.split('/').filter(|part| !part.is_empty() && *part != ".").collect();
        for depth in 1..parts.len() {
            parents.insert(parts[..depth].to_vec());
        }
    }
    let mut ordered: Vec<Vec<&str>> = parents.into_iter().collect();
    ordered.sort_by_key(|parts| std::cmp::Reverse(parts.len()));
    for parts in ordered {
        let _ = fs::remove_dir(root.join(parts.join("/")));
    }
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
}

#[cfg(not(unix))]
fn set_mode(_path: &Path, _mode: u32) -> std::io::Result<()> {
    Ok(())
}

#[cfg(unix)]
fn make_symlink(target: &str, path: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(target, path)
}

#[cfg(not(unix))]
fn make_symlink(_target: &str, _path: &Path) -> std::io::Result<()> {
    Err(std::io::Error::other(msg!("sync.no_symlink", "symlink を作れない")))
}

/// Create the parent directories (it is not an error if they exist).
fn make_parent(path: &Path) -> Result<(), String> {
    match path.parent() {
        Some(parent) => fs::create_dir_all(parent).map_err(|err| crate::reasons::os_error(&err, parent)),
        None => Ok(()),
    }
}

/// Write as planned. Returns whether core.hooksPath was pointed (false when it is not to be pointed). If it cannot
/// write, the reason for stopping.
pub fn apply(root: &Path, ledger: &Ledger, plan: &Plan) -> Result<bool, String> {
    for rel in &plan.delete {
        let target = root.join(rel);
        fs::remove_file(&target).map_err(|err| crate::reasons::os_error(&err, &target))?;
    }
    prune_empty_dirs(root, &plan.delete);
    let files: HashMap<String, String> = delivery::list::delivered_files(ledger).into_iter().collect();
    let placed = plan
        .create
        .iter()
        .map(|rel| (rel, true))
        .chain(plan.overwrite.iter().map(|item| (&item.rel, !item.mode_only)));
    for (rel, write_content) in placed {
        let target = root.join(rel);
        make_parent(&target)?;
        if write_content {
            let body = files
                .get(rel)
                .and_then(|source| delivery::list::content(ledger, source, plan.language))
                .unwrap_or_default();
            fs::write(&target, body).map_err(|err| crate::reasons::os_error(&err, &target))?;
        }
        let mode = if ledger.executable.contains(rel) { 0o755 } else { 0o644 };
        set_mode(&target, mode).map_err(|err| crate::reasons::os_error(&err, &target))?;
    }
    let links = diff::symlinks(ledger);
    for rel in &plan.symlink {
        let target = root.join(rel);
        if fs::symlink_metadata(&target).is_ok_and(|meta| meta.file_type().is_symlink()) {
            fs::remove_file(&target).map_err(|err| crate::reasons::os_error(&err, &target))?;
        }
        make_parent(&target)?;
        let want = links.get(rel).map_or_default(String::as_str);
        make_symlink(want, &target).map_err(|err| crate::reasons::os_error(&err, &target))?;
    }
    for item in &plan.merge {
        let target = root.join(&item.rel);
        make_parent(&target)?;
        // Python's `json.dumps(data, ensure_ascii=False, indent=2) + "\n"`.
        let body = format!("{}\n", pyjson::dump::dumps_with(&item.data, Some(2), false));
        fs::write(&target, body).map_err(|err| crate::reasons::os_error(&err, &target))?;
    }
    let hooks_wrote = plan.hooks_path == githooks::State::Write && githooks::write(root);
    if plan.record_changed || plan.language_changed {
        let path = root.join(pin::PATH);
        let text = if path.is_file() {
            let bytes = fs::read(&path).map_err(|err| crate::reasons::os_error(&err, &path))?;
            String::from_utf8(bytes).map_err(|err| crate::reasons::utf8_error(err.as_bytes(), err.utf8_error()))?
        } else {
            pin::files::header(plan.language)
        };
        let body = record::rewrite_language(&record::rewrite_record(&text, &plan.record)?, plan.language.code());
        make_parent(&path)?;
        fs::write(&path, body).map_err(|err| crate::reasons::os_error(&err, &path))?;
    }
    Ok(hooks_wrote)
}

/// The second-stage "what was done". init prints the same.
pub fn report_applied(plan: &Plan, hooks_wrote: bool) {
    println!("{}", msg!("sync.applied_head", "やったこと"));
    println!(
        "{}",
        msg!(
            "sync.applied_deleted",
            "  削除した: {count} 件",
            count = plan.delete.len()
        )
    );
    println!(
        "{}",
        msg!(
            "sync.applied_written",
            "  置いた・上書きした: {count} 件",
            count = plan.create.len() + plan.overwrite.len()
        )
    );
    println!(
        "{}",
        msg!(
            "sync.applied_symlinked",
            "  作った symlink: {count} 件",
            count = plan.symlink.len()
        )
    );
    println!(
        "{}",
        msg!(
            "sync.applied_merged",
            "  キーをマージした: {count} 件",
            count = plan.merge.len()
        )
    );
    if plan.hooks_path == githooks::State::Write {
        if hooks_wrote {
            println!(
                "{}",
                msg!(
                    "sync.applied_hooks_path",
                    "  core.hooksPath を {hooks_dir} にした（この clone だけ）",
                    hooks_dir = githooks::HOOKS_DIR
                )
            );
        } else {
            println!(
                "{}",
                msg!(
                    "sync.applied_hooks_path_failed",
                    "  core.hooksPath を向けられなかった（git config が失敗した）。点検の C12 が手順を表示する"
                )
            );
        }
    }
    if plan.record_changed {
        println!(
            "{}",
            msg!(
                "sync.applied_record",
                "  {pin_file} の {delivered} を書いた（{count} 件）",
                pin_file = pin::PATH,
                delivered = pin::DELIVERED,
                count = plan.record.len()
            )
        );
    }
    if plan.language_changed {
        println!(
            "{}",
            msg!(
                "sync.applied_language",
                "  {pin_file} の {language} を {code} にした（配布した文書の言語）",
                pin_file = pin::PATH,
                language = pin::LANGUAGE,
                code = plan.language.code()
            )
        );
    }
}
