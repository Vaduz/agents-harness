//! The notices that go into each archive beside harness: the list (`LIST_REL`), its comparison with what Cargo.lock
//! resolves to for a target (and with the licence files the crates really hold), and the files built from it.
//! → docs/decisions/release.md#release-の資産に第三者のライセンスの表示を入れる

mod compare;
mod glibc;
mod list;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use compare::{Linked, differences, linked};
#[cfg(test)]
use list::{LIST_REL, TOOLS_REL};
use list::{List, TEXTS_REL, load, toolchain_differences};

use crate::devtools::release_assets::is_gnu;
use crate::devtools::release_rows::Row;

/// The names of the notice files in an archive.
pub(super) const OWN_LICENSE: &str = "LICENSE";
pub(super) const THIRD_PARTY: &str = "THIRD-PARTY-LICENSES.txt";
pub(super) const RUST_STD: &str = "RUST-STD-COPYRIGHT.html";

/// Runs `cargo` or `rustc` with the given arguments at the clone root and returns the standard output.
pub(super) type Tool<'a> = dyn Fn(&[&str]) -> Result<String, String> + 'a;

/// The text of THIRD-PARTY-LICENSES.txt for `target`: the components, then each distinct licence text once, with the
/// components it belongs to.
fn render(root: &Path, list: &List, target: &str, linked: &[Linked]) -> Result<String, String> {
    let dirs: BTreeMap<(&str, &str), &Path> = linked
        .iter()
        .map(|one| ((one.name.as_str(), one.version.as_str()), one.dir.as_path()))
        .collect();
    let mut head = format!(
        "Third-party software in the {target} binary of harness.\nThe notices of the Rust standard library are in {RUST_STD}.\nharness itself is under the licence in {OWN_LICENSE}.\n"
    );
    let applying = || list.crates.iter().chain(&list.others).filter(|e| e.applies(target));
    for notice in applying().filter_map(|entry| entry.notice.as_ref()) {
        let _ = writeln!(head, "\n{notice}");
    }
    head.push_str("\nComponents:\n");
    // The texts in the order they first appear, with the components that use each.
    let mut texts: Vec<(String, Vec<String>)> = Vec::new();
    for entry in applying() {
        let label = entry.label();
        let _ = writeln!(head, "- {label} ({})", entry.license);
        for line in [&entry.source, &entry.note].into_iter().flatten() {
            let _ = writeln!(head, "  {line}");
        }
        let dir = dirs.get(&(entry.name.as_str(), entry.version.as_str()));
        let files = entry
            .files
            .iter()
            .filter_map(|file| dir.map(|dir| (file.clone(), dir.join(file))));
        let kept = entry
            .texts
            .iter()
            .map(|text| (text.clone(), root.join(TEXTS_REL).join(text)));
        for (name, path) in files.chain(kept) {
            let text = fs::read_to_string(&path).map_err(|err| format!("{} を読めない: {err}", path.display()))?;
            let owner = format!("{label}: {name}");
            match texts.iter_mut().find(|(known, _)| *known == text) {
                Some((_, owners)) => owners.push(owner),
                None => texts.push((text, vec![owner])),
            }
        }
    }
    for (text, owners) in texts {
        let _ = write!(
            head,
            "\n{}\n{}\n{}\n\n{text}",
            "=".repeat(78),
            owners.join("\n"),
            "-".repeat(78)
        );
        if !head.ends_with('\n') {
            head.push('\n');
        }
    }
    Ok(head)
}

/// The notice files of one target, as (name in the archive, contents).
pub(super) type Notices = Vec<(&'static str, Vec<u8>)>;

/// The rows of the comparison for `targets`, and the notice files of each when all of them agree.
pub(super) fn prepare(
    root: &Path,
    cargo: &Tool,
    rustc: &Tool,
    env: &Tool,
    targets: &[&str],
) -> (Vec<Row>, BTreeMap<String, Notices>) {
    let mut notices = BTreeMap::new();
    let list = match load(root) {
        Ok(list) => list,
        Err(why) => return (vec![Row::fail(format!("ライセンスの一覧: {why}"))], notices),
    };
    let mut rows: Vec<Row> = toolchain_differences(root, &list)
        .into_iter()
        .map(|why| Row::fail(format!("ライセンスの一覧: {why}")))
        .collect();
    for target in targets {
        match bundle(root, &list, cargo, rustc, target) {
            Ok((count, files)) => {
                rows.push(Row::pass(format!(
                    "ライセンスの一覧: {target}（{count} crate が一覧と合う）"
                )));
                notices.insert((*target).to_string(), files);
            }
            Err(whys) => rows.extend(
                whys.into_iter()
                    .map(|why| Row::fail(format!("ライセンスの一覧: {target}（{why}）"))),
            ),
        }
    }
    // The start code of glibc is linked into the linux-gnu executables.
    if targets.iter().any(|target| is_gnu(target)) {
        match glibc::prepare(&list, env) {
            Ok((summary, source)) => {
                rows.push(Row::pass(summary));
                if let Some(files) = notices.get_mut(glibc::SOURCE_TARGET) {
                    files.push((glibc::SOURCE_FILE, source));
                }
            }
            Err(whys) => rows.extend(
                whys.into_iter()
                    .map(|why| Row::fail(format!("ライセンスの一覧: {why}"))),
            ),
        }
    }
    (rows, notices)
}

fn bundle(root: &Path, list: &List, cargo: &Tool, rustc: &Tool, target: &str) -> Result<(usize, Notices), Vec<String>> {
    let one = |why: String| vec![why];
    let linked = linked(cargo, target).map_err(one)?;
    let found = differences(root, list, target, &linked);
    if !found.is_empty() {
        return Err(found);
    }
    let read = |path: PathBuf| fs::read(&path).map_err(|err| vec![format!("{} を読めない: {err}", path.display())]);
    let sysroot = rustc(&["--print", "sysroot"]).map_err(one)?;
    let third_party = render(root, list, target, &linked).map_err(one)?;
    let files = vec![
        (OWN_LICENSE, read(root.join(OWN_LICENSE))?),
        (THIRD_PARTY, third_party.into_bytes()),
        (
            RUST_STD,
            read(Path::new(sysroot.trim()).join("share/doc/rust/COPYRIGHT-library.html"))?,
        ),
    ];
    Ok((linked.len(), files))
}

#[cfg(test)]
mod tests;
