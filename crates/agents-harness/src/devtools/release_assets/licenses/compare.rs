//! What a target links (from cargo), and where it disagrees with the list and with the licence files the crates hold.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::Tool;
use super::list::{Entry, List, TEXTS_REL};
use crate::devtools::release_assets::PACKAGE;

/// One crate linked into the binary of a target.
pub(super) struct Linked {
    pub(super) name: String,
    pub(super) version: String,
    pub(super) license: String,
    pub(super) dir: PathBuf,
}

/// The crates linked into the binary of `target`: the normal dependencies without the procedural macros (those run
/// only while building).
pub(super) fn linked(cargo: &Tool, target: &str) -> Result<Vec<Linked>, String> {
    let tree = cargo(&[
        "tree",
        "--locked",
        "-p",
        PACKAGE,
        "-e",
        "normal,no-proc-macro",
        "--target",
        target,
        "--prefix",
        "none",
        "-f",
        "{p}|{l}",
    ])?;
    let metadata = cargo(&[
        "metadata",
        "--locked",
        "--format-version",
        "1",
        "--filter-platform",
        target,
    ])?;
    let metadata: Value = serde_json::from_str(&metadata).map_err(|err| format!("cargo metadata を読めない: {err}"))?;
    let dirs: BTreeMap<(&str, &str), &Path> = metadata["packages"]
        .as_array()
        .ok_or("cargo metadata に packages が無い")?
        .iter()
        .filter_map(|package| {
            let manifest = Path::new(package["manifest_path"].as_str()?);
            Some((
                (package["name"].as_str()?, package["version"].as_str()?),
                manifest.parent()?,
            ))
        })
        .collect();
    let mut found = BTreeMap::new();
    for line in tree.lines().filter(|line| !line.is_empty()) {
        let line = line.strip_suffix(" (*)").unwrap_or(line);
        let (package, license) = line
            .split_once('|')
            .ok_or_else(|| format!("cargo tree の行を読めない: {line}"))?;
        let mut words = package.split_whitespace();
        let (Some(name), Some(version)) = (words.next(), words.next()) else {
            return Err(format!("cargo tree の行を読めない: {line}"));
        };
        let version = version.strip_prefix('v').unwrap_or(version);
        if name == PACKAGE {
            continue;
        }
        let dir = dirs
            .get(&(name, version))
            .ok_or_else(|| format!("cargo metadata に {name} {version} が無い"))?;
        found.insert(
            (name.to_string(), version.to_string()),
            Linked {
                name: name.to_string(),
                version: version.to_string(),
                license: license.to_string(),
                dir: dir.to_path_buf(),
            },
        );
    }
    Ok(found.into_values().collect())
}

/// Whether a file name is one that holds a licence or a notice.
fn is_notice(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    !lower.ends_with(".rs")
        && ["license", "licence", "copying", "copyright", "notice", "unlicense"]
            .iter()
            .any(|start| lower.starts_with(start))
}

/// The licence files under `dir`, as paths relative to it.
fn notice_files(dir: &Path) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(at) = stack.pop() {
        let Ok(list) = fs::read_dir(&at) else {
            continue;
        };
        for entry in list.flatten() {
            let path = entry.path();
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                stack.push(path);
            } else if is_notice(&entry.file_name().to_string_lossy())
                && let Ok(relative) = path.strip_prefix(dir)
            {
                found.insert(relative.display().to_string());
            }
        }
    }
    found
}

fn crate_differences(root: &Path, entry: &Entry, linked: &Linked) -> Vec<String> {
    let label = entry.label();
    let mut out = Vec::new();
    if entry.license != linked.license {
        out.push(format!(
            "{label}: ライセンスは {}、一覧は {}",
            linked.license, entry.license
        ));
    }
    if entry.files.is_empty() && entry.texts.is_empty() {
        out.push(format!(
            "{label}: ライセンスの文が無い（上流の文を {TEXTS_REL}/ に置いて texts に書く）"
        ));
    }
    for file in &entry.files {
        if !linked.dir.join(file).is_file() {
            out.push(format!("{label}: 一覧の {file} が crate に無い"));
        }
    }
    for file in notice_files(&linked.dir) {
        if !entry.files.contains(&file) {
            out.push(format!("{label}: crate の {file} が一覧に無い"));
        }
    }
    out.extend(missing_texts(root, entry));
    out
}

fn missing_texts(root: &Path, entry: &Entry) -> Vec<String> {
    entry
        .texts
        .iter()
        .filter(|text| !root.join(TEXTS_REL).join(text).is_file())
        .map(|text| format!("{}: {TEXTS_REL}/{text} が無い", entry.label()))
        .collect()
}

/// Where the list and what `target` links disagree. Empty if they agree.
pub(super) fn differences(root: &Path, list: &List, target: &str, linked: &[Linked]) -> Vec<String> {
    let listed: BTreeMap<(&str, &str), &Entry> = list
        .crates
        .iter()
        .filter(|entry| entry.applies(target))
        .map(|entry| ((entry.name.as_str(), entry.version.as_str()), entry))
        .collect();
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for one in linked {
        let key = (one.name.as_str(), one.version.as_str());
        match listed.get(&key) {
            Some(entry) => {
                seen.insert(key);
                out.extend(crate_differences(root, entry, one));
            }
            None => out.push(format!("{} {}: 一覧に無い（{}）", one.name, one.version, one.license)),
        }
    }
    out.extend(
        listed
            .iter()
            .filter(|(key, _)| !seen.contains(*key))
            .map(|(_, entry)| format!("{}: 一覧にあるが、実行ファイルに入らない", entry.label())),
    );
    out.extend(
        list.others
            .iter()
            .filter(|entry| entry.applies(target))
            .flat_map(|entry| missing_texts(root, entry)),
    );
    out
}
