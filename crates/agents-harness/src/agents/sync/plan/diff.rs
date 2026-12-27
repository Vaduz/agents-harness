//! Building the plan (`plan_sync()`): comparing the delivered files and symlinks with the clone, and deciding what to delete,
//! overwrite, create, and leave alone.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::path::Path;

use super::paths::{executable_bit, git_files, safe_rel, through_symlink, under_leaving};
use super::record::{language_differs, read_record, record_differs, record_of};
use super::seeds;
use super::{Overwrite, Plan};
use crate::agents::sync::merge;
use crate::delivery::tree::is_symlink;
use crate::delivery::{self, list::Ledger};
use crate::githooks;
use crate::i18n::Lang;

/// The symlinks to create (path in the derived repository's clone → link content; in path order; for the same path, the
/// later one in the list wins).
pub fn symlinks(ledger: &Ledger) -> BTreeMap<String, String> {
    ledger.symlink.iter().cloned().collect()
}

/// Lists the differences between what is delivered and the clone. `language` is the language of the delivered documents
/// (the language of the target clone's settings). If the record or the wiring cannot be read,
/// the reason for stopping.
///
/// The plan is made of these stages, in order: what was delivered before and is not delivered now (`retired_paths`,
/// `split_retired`, `leaving_symlinks`; the symlinks among them are decided first because the stages below treat them as
/// deleted before writing); the delivered files (`file_changes`); the symlinks (`link_changes`; its `blocked` follows
/// that of the files); the extra files in the delivery locations (`stray_files`); the merged keys; the record to write
/// (`record_of`, `record_differs`, `language_differs`); the place of git hooks.
pub fn plan_sync(root: &Path, ledger: &Ledger, language: Lang) -> Result<Plan, String> {
    let mut files = delivery::list::delivered_files(ledger);
    let off = delivery::list::switched_off(ledger, |setting| setting_on(root, setting));
    files.retain(|(dest, _)| !off.contains(dest));
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let links = symlinks(ledger);
    // Files delivered before and not delivered by this version. Decide them first, and treat the symlinks among them as
    // ones to be deleted before writing even when they sit in a parent of something delivered below (→
    // docs/decisions/hooks.md#codex-の-hook-の配線は-codex-を実ディレクトリにし-hooksjson-だけ-symlink-にする).
    let previous = read_record(root)?;
    let (mut delete, unsafe_paths) = split_retired(root, &retired_paths(previous.as_deref(), &files, &links));
    let delivered: HashSet<&str> = files.iter().map(|(dest, _)| dest.as_str()).collect();
    let seeds = seeds::leftover(
        root,
        &delivery::retired_seeds::bundled(),
        &delivered,
        &declined_units(root),
    );
    for rel in seeds.delete {
        if !delete.contains(&rel) {
            delete.push(rel);
        }
    }
    let gone = leaving_symlinks(root, &delete);
    let placed = file_changes(root, ledger, &files, &gone, language);
    let (symlink, link_blocked) = link_changes(root, &links, &gone);
    let mut blocked = placed.blocked;
    blocked.extend(link_blocked);
    let stray = stray_files(root, ledger, &files, &delete);
    let merge = merge::merged_settings(ledger, root)?;
    let record = record_of(&files, &links);
    let record_changed = record_differs(previous.as_deref(), &record);
    let language_changed = language_differs(root, language);
    let (hooks_path, hooks_path_reason) = githooks::decide(root, true);
    Ok(Plan {
        delete,
        unsafe_paths,
        overwrite: placed.overwrite,
        create: placed.create,
        symlink,
        blocked,
        merge,
        stray,
        kept_seeds: seeds.kept,
        record,
        record_changed,
        language,
        language_changed,
        hooks_path,
        hooks_path_reason,
    })
}

/// What `file_changes` decided for the delivered files.
///
/// The units that the template record of the clone lists as declined (empty when there is no readable record).
fn declined_units(root: &Path) -> Vec<String> {
    fs::read_to_string(root.join(delivery::template_ledger::record::RECORD))
        .ok()
        .and_then(|text| delivery::template_ledger::record::parse_record(&text).ok())
        .map_or_default(|record| record.declined)
}

/// Whether the boolean setting `<section>.<key>` written in the settings file of the clone `root` is on. A setting that is not
/// written, is not a boolean, or cannot be read is on. The file of `root` is read, not that of the cwd's repository (`init --target`
/// plans for a clone other than the cwd's).
fn setting_on(root: &Path, setting: &str) -> bool {
    let Some((section, key)) = setting.split_once('.') else {
        return true;
    };
    crate::config::other::written_key_at(root, section, key)
        .and_then(|value| value.as_bool())
        .unwrap_or(true)
}

struct FileChanges {
    create: Vec<String>,
    overwrite: Vec<Overwrite>,
    blocked: Vec<String>,
}

/// The paths in the record that this version does not deliver (neither a file nor a symlink), in path order.
fn retired_paths<'a>(
    previous: Option<&'a [String]>,
    files: &[(String, String)],
    links: &BTreeMap<String, String>,
) -> BTreeSet<&'a str> {
    let delivered: HashSet<&str> = files
        .iter()
        .map(|(dest, _)| dest.as_str())
        .chain(links.keys().map(String::as_str))
        .collect();
    previous
        .iter()
        .copied()
        .flatten()
        .map(String::as_str)
        .filter(|rel| !delivered.contains(rel))
        .collect()
}

/// Splits the retired paths into those to delete (a file or a symlink that exists) and those not in a form that may be
/// deleted (in the order of `retired`). A retired path that does not exist is in neither.
fn split_retired(root: &Path, retired: &BTreeSet<&str>) -> (Vec<String>, Vec<String>) {
    let nothing = HashSet::new();
    let mut delete = Vec::new();
    let mut unsafe_paths = Vec::new();
    for rel in retired {
        if !safe_rel(rel) || through_symlink(root, rel, &nothing) {
            unsafe_paths.push(rel.to_string());
            continue;
        }
        let target = root.join(rel);
        if is_symlink(&target) || target.is_file() {
            delete.push(rel.to_string());
        }
    }
    (delete, unsafe_paths)
}

/// The symlinks among the paths to delete. They are deleted before writing in the same run.
fn leaving_symlinks(root: &Path, delete: &[String]) -> HashSet<String> {
    delete
        .iter()
        .filter(|rel| is_symlink(&root.join(rel)))
        .cloned()
        .collect()
}

/// Compares each delivered file with the clone: missing, blocked (a real file or directory is in the way, or a symlink
/// sits in a parent), different in content, or different only in the executable bit. `gone` is the symlinks deleted
/// before writing.
fn file_changes(
    root: &Path,
    ledger: &Ledger,
    files: &[(String, String)],
    gone: &HashSet<String>,
    language: Lang,
) -> FileChanges {
    let runnable: HashSet<&str> = ledger.executable.iter().map(String::as_str).collect();
    let mut changes = FileChanges {
        create: Vec::new(),
        overwrite: Vec::new(),
        blocked: Vec::new(),
    };
    for (rel, source) in files {
        let target = root.join(rel);
        if under_leaving(rel, gone) {
            changes.create.push(rel.clone());
        } else if through_symlink(root, rel, gone) || is_symlink(&target) || (target.exists() && !target.is_file()) {
            changes.blocked.push(rel.clone());
        } else if !target.exists() {
            changes.create.push(rel.clone());
        } else if fs::read(&target).ok() != Some(delivery::list::content(ledger, source, language).unwrap_or_default())
        {
            changes.overwrite.push(Overwrite::content(rel));
        } else if executable_bit(&target) != runnable.contains(rel.as_str()) {
            changes.overwrite.push(Overwrite::mode_only(rel));
        }
    }
    changes
}

/// Compares each symlink to create with the clone. Returns the ones to create or create again, and the blocked ones (a
/// real file is there, or a symlink sits in a parent). `gone` is the symlinks deleted before writing.
fn link_changes(root: &Path, links: &BTreeMap<String, String>, gone: &HashSet<String>) -> (Vec<String>, Vec<String>) {
    let mut symlink = Vec::new();
    let mut blocked = Vec::new();
    for (rel, want) in links {
        let target = root.join(rel);
        if under_leaving(rel, gone) {
            symlink.push(rel.clone());
        } else if through_symlink(root, rel, gone) || (target.exists() && !is_symlink(&target)) {
            blocked.push(rel.clone());
        } else if !is_symlink(&target)
            || fs::read_link(&target)
                .ok()
                .is_none_or(|found| found.as_os_str() != want.as_str())
        {
            symlink.push(rel.clone());
        }
    }
    (symlink, blocked)
}

/// The files in the delivery locations that are neither delivered nor in the list to delete (not deleted).
fn stray_files(root: &Path, ledger: &Ledger, files: &[(String, String)], delete: &[String]) -> Vec<String> {
    let known: HashSet<&str> = files
        .iter()
        .map(|(dest, _)| dest.as_str())
        .chain(delete.iter().map(String::as_str))
        .collect();
    let mut stray = Vec::new();
    for tree in delivery::list::delivered_trees(ledger) {
        stray.extend(
            git_files(root, &tree)
                .into_iter()
                .filter(|path| !known.contains(path.as_str())),
        );
    }
    stray
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(dests: &[&str]) -> Vec<(String, String)> {
        dests
            .iter()
            .map(|dest| (dest.to_string(), format!("src/{dest}")))
            .collect()
    }

    fn ledger_of(executable: &[&str]) -> Ledger {
        Ledger {
            deliver: Vec::new(),
            symlink: Vec::new(),
            executable: crate::test_support::strings(executable),
            merge: Vec::new(),
            switch: Vec::new(),
        }
    }

    fn scratch(prefix: &str) -> crate::tempdir::TempDir {
        crate::tempdir::TempDir::new(prefix).expect("temp dir")
    }

    #[test]
    fn retired_paths_are_the_record_minus_files_and_links() {
        let links: BTreeMap<String, String> = [("link".to_string(), "x".to_string())].into();
        let previous = crate::test_support::strings(&["z.md", "a.md", "kept.md", "link"]);
        let retired = retired_paths(Some(&previous), &pairs(&["kept.md"]), &links);
        assert_eq!(retired.into_iter().collect::<Vec<_>>(), vec!["a.md", "z.md"]);
        assert!(retired_paths(None, &pairs(&["kept.md"]), &links).is_empty());
        assert!(retired_paths(Some(&previous), &pairs(&["a.md", "z.md", "kept.md"]), &links).is_empty());
    }

    #[test]
    fn split_retired_separates_deletable_unsafe_and_absent() {
        let dir = scratch("plan-split-");
        fs::write(dir.path.join("old.md"), "x").unwrap();
        let retired: BTreeSet<&str> = ["../out.md", "gone.md", "old.md"].into();
        let (delete, unsafe_paths) = split_retired(&dir.path, &retired);
        assert_eq!(delete, vec!["old.md".to_string()]);
        assert_eq!(unsafe_paths, vec!["../out.md".to_string()]);
    }

    #[cfg(unix)]
    #[test]
    fn leaving_symlinks_are_only_the_deleted_symlinks() {
        let dir = scratch("plan-leaving-");
        fs::write(dir.path.join("file.md"), "x").unwrap();
        std::os::unix::fs::symlink("file.md", dir.path.join("link")).unwrap();
        let delete = crate::test_support::strings(&["file.md", "link"]);
        let gone = leaving_symlinks(&dir.path, &delete);
        assert_eq!(gone, HashSet::from(["link".to_string()]));
        assert!(leaving_symlinks(&dir.path, &delete[..1]).is_empty());
    }

    #[test]
    fn file_changes_tell_create_overwrite_and_unchanged_apart() {
        let dir = scratch("plan-files-");
        // A source that is not in the bundle has the empty content, so an empty file is the same and a non-empty one differs.
        fs::write(dir.path.join("same.md"), "").unwrap();
        fs::write(dir.path.join("differs.md"), "old").unwrap();
        fs::create_dir(dir.path.join("dir.md")).unwrap();
        let files = pairs(&["differs.md", "dir.md", "new.md", "same.md"]);
        let changes = file_changes(&dir.path, &ledger_of(&[]), &files, &HashSet::new(), Lang::Ja);
        assert_eq!(changes.create, vec!["new.md".to_string()]);
        assert_eq!(changes.overwrite, vec![Overwrite::content("differs.md")]);
        assert_eq!(changes.blocked, vec!["dir.md".to_string()]);
    }

    #[cfg(unix)]
    #[test]
    fn file_changes_mark_a_different_executable_bit_as_mode_only() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("plan-mode-");
        for name in ["run.sh", "plain.md"] {
            fs::write(dir.path.join(name), "").unwrap();
            fs::set_permissions(dir.path.join(name), fs::Permissions::from_mode(0o644)).unwrap();
        }
        let files = pairs(&["plain.md", "run.sh"]);
        let changes = file_changes(&dir.path, &ledger_of(&["run.sh"]), &files, &HashSet::new(), Lang::Ja);
        assert_eq!(changes.overwrite, vec![Overwrite::mode_only("run.sh")]);
        assert!(changes.create.is_empty() && changes.blocked.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn a_file_under_a_leaving_symlink_is_created_not_blocked() {
        let dir = scratch("plan-under-");
        fs::create_dir(dir.path.join("real")).unwrap();
        std::os::unix::fs::symlink("real", dir.path.join(".codex")).unwrap();
        let files = pairs(&[".codex/hooks.json"]);
        let blocked = file_changes(&dir.path, &ledger_of(&[]), &files, &HashSet::new(), Lang::Ja);
        assert_eq!(blocked.blocked, vec![".codex/hooks.json".to_string()]);
        let gone = HashSet::from([".codex".to_string()]);
        let created = file_changes(&dir.path, &ledger_of(&[]), &files, &gone, Lang::Ja);
        assert_eq!(created.create, vec![".codex/hooks.json".to_string()]);
        assert!(created.blocked.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn link_changes_skip_a_correct_link_and_block_a_real_file() {
        let dir = scratch("plan-links-");
        std::os::unix::fs::symlink("right", dir.path.join("ok")).unwrap();
        std::os::unix::fs::symlink("old", dir.path.join("moved")).unwrap();
        fs::write(dir.path.join("real"), "x").unwrap();
        let links: BTreeMap<String, String> = ["moved", "ok", "real", "fresh"]
            .iter()
            .map(|rel| (rel.to_string(), if *rel == "ok" { "right" } else { "new" }.to_string()))
            .collect();
        let (symlink, blocked) = link_changes(&dir.path, &links, &HashSet::new());
        assert_eq!(symlink, vec!["fresh".to_string(), "moved".to_string()]);
        assert_eq!(blocked, vec!["real".to_string()]);
    }
}
