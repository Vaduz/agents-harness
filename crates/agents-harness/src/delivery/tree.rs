//! What this clone has and has not of what the harness delivered.
//!
//! Which locations the harness delivered to this clone, which locations of the earlier forms are gone from it, and which
//! seeds were deleted. The decisions are made here, and the tools in `doc/` (the check of references, the check of
//! notation, the periodic review) and the doctor read the answers.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::sync::OnceLock;

use crate::strings::toml_strings_only;
use crate::{config, delivery, languages, msg, pin, process};

/// Whether `path` in the working tree is a symlink (false if it cannot be examined).
pub fn is_symlink(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink())
}

/// Whether the boolean setting `<section>.<key>` written in the settings file of the clone `root` is on. A setting that is not
/// written, is not a boolean, or cannot be read is on. The file of `root` is read, not that of the cwd's repository (`init --target`
/// plans for a clone other than the cwd's).
pub fn setting_on(root: &Path, setting: &str) -> bool {
    let Some((section, key)) = setting.split_once('.') else {
        return true;
    };
    config::other::written_key_at(root, section, key)
        .and_then(|value| value.as_bool())
        .unwrap_or(true)
}

/// The delivered files that a setting of this clone switches off (`[[switch]]` of the delivery list) and that are absent
/// from it. Only in a clone of a derived repository. Exact file paths only: with a parent directory in the list, a mistyped
/// name of a file beside them would pass (→
/// docs/decisions/docs-checks.md#設定で配布しないファイルを指す参照は文書の検査で実在を要求しない).
pub fn switched_off_places() -> Vec<String> {
    let root = config::repo_root::root();
    if pin::files::read(root).is_none() || config::repo_root::declares_harness(root) {
        return Vec::new();
    }
    let Ok(ledger) = delivery::list::ledger() else {
        return Vec::new();
    };
    let mut places: Vec<String> = delivery::list::switched_off(&ledger, |setting| setting_on(root, setting))
        .into_iter()
        .filter(|path| !root.join(path).exists())
        .collect();
    places.sort();
    places
}

/// Delivered files (`delivered` of the version pin file). Read only once.
static DELIVERED: OnceLock<Vec<String>> = OnceLock::new();
/// Locations of the previous form that this clone does not have. Computed only once.
static RETIRED: OnceLock<Vec<String>> = OnceLock::new();

/// The locations of `seed` that this clone does not have (those listed in paths of the unit of the template ledger that
/// are actually absent from this clone), and the seeds whose location is in this clone but whose file is absent (the keys
/// of `[history.ja]`, the list of versions of the original text of the ledger. The harness repository has its own
/// docs/adr/ but not the ADR files of the template →
/// docs/adr/0003-bundle-template-seeds-in-harness.md#決定). The ledger exists only in the harness
/// repository, so it is empty in the clone of a derived repository.
pub fn deleted_seed() -> Vec<String> {
    let root = config::repo_root::root();
    let missing = |place: &String| !root.join(place.trim_end_matches('/')).exists();
    let mut gone: Vec<String> = delivery::seed::seed(root).into_iter().filter(missing).collect();
    // The seeds that left the units are not placed any more, and the documents keep naming them in the records of the past
    // (→ docs/decisions/template.md#台帳は外した-seed-を-retired-に移し過去のバージョンを残す).
    gone.extend(
        delivery::retired_seeds::bundled()
            .into_iter()
            .map(|item| item.path)
            .filter(missing),
    );
    for rel in delivery::seed::seed_files(root).into_iter().filter(missing) {
        let covered = {
            let places: Vec<&str> = gone.iter().map(String::as_str).collect();
            languages::node::is_under(&places, &rel)
        };
        if !covered {
            gone.push(rel);
        }
    }
    gone
}

/// The locations from the time of the copy form (v0.1.x) that this clone does not have (→
/// docs/decisions/docs-checks.md#移行で消えた置き場は文書の検査で実在を要求しない). Excluded
/// only when the version pin file exists, the repository is not the harness repository, and the location is actually
/// absent from this clone or holds only ignored files.
pub fn retired_places() -> &'static [String] {
    RETIRED.get_or_init(|| {
        let root = config::repo_root::root();
        if pin::files::read(root).is_none() || config::repo_root::declares_harness(root) {
            return Vec::new();
        }
        let places: Vec<&str> = delivery::retired::RETIRED_PLACES.to_vec();
        let left = left_in_tree(&places);
        places
            .iter()
            .filter(|place| {
                let path = root.join(place.trim_end_matches('/'));
                !(path.exists() || path.is_symlink())
                    || left.as_ref().is_some_and(|left| !left.contains(&place.to_string()))
            })
            .map(std::string::ToString::to_string)
            .collect()
    })
}

/// The locations that hold tracked files, or untracked files that are not ignored (→
/// docs/decisions/docs-checks.md#移行で消えた置き場は文書の検査で実在を要求しない). None if git
/// cannot be launched. A name that is not UTF-8 is counted by location prefix while still replaced (→
/// docs/decisions/checks.md#読めない名前は開く渡すものでは対象から外して件数を知らせ一覧では置き換えたまま並べる).
fn left_in_tree(places: &[&str]) -> Option<BTreeSet<String>> {
    let stripped: Vec<&str> = places.iter().map(|place| place.trim_end_matches('/')).collect();
    let flags = ["-z", "--cached", "--others", "--exclude-standard"];
    let done = process::git::ls_files(config::repo_root::root(), &flags, &stripped, 15)?;
    let found: Vec<&str> = done.stdout.split('\0').filter(|path| !path.is_empty()).collect();
    Some(
        places
            .iter()
            .filter(|place| {
                let base = place.trim_end_matches('/');
                found
                    .iter()
                    .any(|path| *path == base || path.starts_with(&format!("{base}/")))
            })
            .map(std::string::ToString::to_string)
            .collect(),
    )
}

/// Whether `key`, a bare file name (or a path from the middle), matches the end of a file that existed in a location of
/// the previous form
/// (→ docs/decisions/docs-checks.md#移行で消えた置き場は文書の検査で実在を要求しない).
pub fn retired_by_name(key: &str) -> bool {
    let places: Vec<&str> = retired_places()
        .iter()
        .filter(|place| place.ends_with('/'))
        .map(String::as_str)
        .collect();
    delivery::retired::RETIRED_FILES
        .iter()
        .any(|path| path.ends_with(&format!("/{key}")) && languages::node::is_under(&places, path))
}

/// The files delivered to this clone (`delivered` of the version pin file). Empty for a clone without the pin file. Empty
/// if it cannot be read.
pub fn delivered_files() -> &'static [String] {
    DELIVERED.get_or_init(|| {
        pin::files::read(config::repo_root::root()).map_or_default(|table| toml_strings_only(table.get(pin::DELIVERED)))
    })
}

/// Removes delivered files from `paths`. The order is kept.
pub fn not_delivered(paths: Vec<String>) -> Vec<String> {
    let delivered: BTreeSet<&str> = delivered_files().iter().map(String::as_str).collect();
    paths
        .into_iter()
        .filter(|path| !delivered.contains(path.as_str()))
        .collect()
}

/// The note "delivered files are not looked at", added to the summary line. Empty if none was excluded.
pub fn delivered_note() -> String {
    let count = delivered_files().len();
    if count > 0 {
        msg!(
            "docs.delivered_note",
            "・ハーネスが配ったファイル {count} 件はチェックしない",
            count = count
        )
    } else {
        String::new()
    }
}
