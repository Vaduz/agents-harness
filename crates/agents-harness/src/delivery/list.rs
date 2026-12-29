//! The list of delivered files (`src/agents_harness/harness-delivery.toml`), how it is read, and how it is expanded into
//! the files to deliver (→ docs/distribution.md#派生リポジトリが持つもの).
//!
//! The list is read from the bundle. The rewrite destination of a mention (`rewrite` →
//! docs/decisions/delivery.md#届ける-md-の-package-内のパスは届け先のパスに書き換える) is the list's from → to itself (`moves`), and `content`
//! gives the contents of a delivered file with the mentions in a `.md` rewritten.

use std::fs;
use std::path::Path;

use super::rewrite::references;
use super::{path_key, skipped, skipped_name, walk_bundled};
use crate::i18n::{Lang, sections};
use crate::{data, msg};

/// The list of delivered files (data inside the package).
pub const LEDGER: &str = "harness-delivery.toml";

/// Files merged key by key.
pub struct Merge {
    pub from: String,
    pub to: String,
    pub keys: Vec<String>,
}

/// The list of delivered files (what was read from `src/agents_harness/harness-delivery.toml`).
pub struct Ledger {
    /// (path in the package, path in the derived repository's tree). A tree ends in `/`. The order is the list's order.
    pub deliver: Vec<(String, String)>,
    /// (path in the derived repository's clone, what the link points to).
    pub symlink: Vec<(String, String)>,
    pub executable: Vec<String>,
    pub merge: Vec<Merge>,
    /// (path in the derived repository's clone, the setting that switches it, as `<section>.<key>`). A delivered file whose
    /// setting is false in the clone is not delivered there (→ docs/decisions/sync.md#管理下の-workflow-は-github-workflows-で断る).
    pub switch: Vec<(String, String)>,
}

fn field(item: &toml::Value, key: &str) -> Result<String, String> {
    match item.get(key) {
        Some(toml::Value::String(text)) => Ok(text.clone()),
        Some(other) => Ok(other.to_string()),
        None => Err(format!("'{key}'")),
    }
}

fn items<'a>(table: &'a toml::Table, key: &str) -> &'a [toml::Value] {
    table
        .get(key)
        .and_then(toml::Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// Reads the bundled list. The reason if it cannot be read.
pub fn ledger() -> Result<Ledger, String> {
    let broken = |reason: String| {
        msg!(
            "delivery.ledger_unreadable",
            "配布するファイルの一覧（{ledger}）を読めない: {why}（ハーネスの package が壊れている）",
            ledger = LEDGER,
            why = reason
        )
    };
    let text = data::text(LEDGER).ok_or_else(|| broken(msg!("delivery.not_bundled", "同梱に無い")))?;
    parse_ledger(text).map_err(broken)
}

/// Reads the list in the package of a working tree (`package_dir`), not the bundled one. The reason if it cannot be read.
/// A row that lacks a key says which key (`parse_ledger` gives only the key, so the sentence is made here).
pub fn ledger_in_tree(package_dir: &Path) -> Result<Ledger, String> {
    let path = package_dir.join(LEDGER);
    let text = fs::read_to_string(&path).map_err(|err| crate::reasons::os_error(&err, &path))?;
    parse_ledger(&text).map_err(|why| {
        if text.parse::<toml::Table>().is_ok() {
            msg!(
                "delivery.ledger_key_missing",
                "[[deliver]] などの項目にキー {key} が無い",
                key = why
            )
        } else {
            why
        }
    })
}

/// Reads the text of the list. The reason (where the form is wrong) if it cannot be read. Also used by the development
/// subcommand (template-ledger) that reads the list in the working tree instead of the bundled
/// one.
pub fn parse_ledger(text: &str) -> Result<Ledger, String> {
    let table: toml::Table = text
        .parse()
        .map_err(|err: toml::de::Error| crate::reasons::toml_error(&err, text))?;
    let pairs = |key: &str, left: &str, right: &str| -> Result<Vec<(String, String)>, String> {
        items(&table, key)
            .iter()
            .map(|item| Ok((field(item, left)?, field(item, right)?)))
            .collect()
    };
    let deliver = pairs("deliver", "from", "to")?;
    let symlink = pairs("symlink", "to", "target")?;
    let switch = pairs("switch", "to", "setting")?;
    let executable = items(&table, "executable")
        .iter()
        .map(|rel| rel.as_str().map_or(rel.to_string(), str::to_string))
        .collect();
    let mut merge = Vec::new();
    for item in items(&table, "merge") {
        let keys = item
            .get("keys")
            .and_then(toml::Value::as_array)
            .map_or(&[][..], Vec::as_slice);
        merge.push(Merge {
            from: field(item, "from")?,
            to: field(item, "to")?,
            keys: keys
                .iter()
                .map(|key| key.as_str().map_or(key.to_string(), str::to_string))
                .collect(),
        });
    }
    Ok(Ledger {
        deliver,
        symlink,
        executable,
        merge,
        switch,
    })
}

/// The delivered files that `on` (the value of a setting `<section>.<key>` in the clone) switches off.
pub fn switched_off(ledger: &Ledger, on: impl Fn(&str) -> bool) -> std::collections::HashSet<String> {
    ledger
        .switch
        .iter()
        .filter(|(_, setting)| !on(setting))
        .map(|(dest, _)| dest.clone())
        .collect()
}

/// The (path in the package, path in the derived repository's clone) of what is delivered. Longer ones are matched first
/// (the same length keeps the list's order).
pub fn moves(ledger: &Ledger) -> Vec<(String, String)> {
    let mut pairs = ledger.deliver.clone();
    pairs.sort_by_key(|(source, _)| std::cmp::Reverse(source.len()));
    pairs
}

/// Whether the path `stored` in the package is reached by the delivery list's `from` (a file, or a location ending in
/// `/`). Files excluded inside a location (`skipped`) are not reached (the same rule as `delivered_files`).
pub fn is_delivered_from(from: &str, stored: &str) -> bool {
    if from.ends_with('/') {
        stored
            .strip_prefix(from)
            .is_some_and(|rel| !rel.is_empty() && !skipped(rel))
    } else {
        stored == from
    }
}

/// The files to deliver (path in the derived repository's clone, path in the package). The order is the list's order,
/// and for the same destination a later row overwrites.
pub fn delivered_files(ledger: &Ledger) -> Vec<(String, String)> {
    expand(ledger, walk_bundled)
}

/// `delivered_files` for the package in a working tree (`package_dir`), not the bundled one: the files inside a location
/// are the ones found on disk under `package_dir`. What is expanded and which files are excluded is the same as
/// `delivered_files`, and a symlink is left out (`walk_dir`).
pub fn delivered_files_in_tree(ledger: &Ledger, package_dir: &Path) -> Vec<(String, String)> {
    expand(ledger, |base| walk_dir(&package_dir.join(base)))
}

/// Expands the list into (destination, path in the package), with `walk` giving the files inside a location.
fn expand(ledger: &Ledger, walk: impl Fn(&str) -> Vec<String>) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut put = |dest: String, source: String| match out.iter_mut().find(|(key, _)| *key == dest) {
        Some(slot) => slot.1 = source,
        None => out.push((dest, source)),
    };
    for (source, dest) in &ledger.deliver {
        if source.ends_with('/') {
            let base = source.trim_end_matches('/');
            for rel in walk(base) {
                put(format!("{}/{rel}", dest.trim_end_matches('/')), format!("{base}/{rel}"));
            }
        } else {
            put(dest.clone(), source.clone());
        }
    }
    out
}

/// The files under `base` on disk (relative to `base`; in the order of `path_key`). A directory or file excluded inside
/// a location (`skipped`) and a symlink are left out, and so is a directory that cannot be read.
fn walk_dir(base: &Path) -> Vec<String> {
    fn visit(dir: &Path, prefix: &str, out: &mut Vec<String>) {
        let Ok(entries) = fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let rel = if prefix.is_empty() {
                name.clone()
            } else {
                format!("{prefix}/{name}")
            };
            let Ok(meta) = fs::symlink_metadata(entry.path()) else {
                continue;
            };
            if meta.is_dir() {
                if !skipped_name(&name) {
                    visit(&entry.path(), &rel, out);
                }
            } else if meta.is_file() && !skipped(&rel) {
                out.push(rel);
            }
        }
    }
    let mut out = Vec::new();
    visit(base, "", &mut out);
    out.sort_by(|a, b| path_key(a).cmp(&path_key(b)));
    out
}

/// The contents of a delivered file. If a translation for `lang` (the configured language →
/// docs/decisions/i18n.md#文書の訳は対応表で原文の節と対にし古さを検査で止める) exists
/// at the same path under `locales/<language>/`, it is delivered; otherwise the original is. For `.md`, the references
/// inside are rewritten (→ docs/decisions/delivery.md#届ける-md-の-package-内のパスは届け先のパスに書き換える). None if it is not in the bundle.
pub fn content(ledger: &Ledger, source: &str, lang: Lang) -> Option<Vec<u8>> {
    let translated = sections::translated_path(lang, source);
    let from = if sections::has_translation(lang, source) {
        translated.as_str()
    } else {
        source
    };
    let bytes = data::get(from)?;
    let name = source.rsplit('/').next().unwrap_or(source);
    let rewrites = references::REWRITE_SUFFIXES
        .iter()
        .any(|suffix| name.len() > suffix.len() && name.ends_with(suffix));
    if !rewrites {
        return Some(bytes.to_vec());
    }
    let text = std::str::from_utf8(bytes).ok()?;
    Some(references::rewrite_in(from, text, &moves(ledger), lang).0.into_bytes())
}

/// Locations delivered as whole trees (path in the derived repository's tree; the trailing `/` is removed).
pub fn delivered_trees(ledger: &Ledger) -> Vec<String> {
    ledger
        .deliver
        .iter()
        .filter(|(source, _)| source.ends_with('/'))
        .map(|(_, dest)| dest.trim_end_matches('/').to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::githooks;

    #[test]
    fn ledger_reads_bundled_list() {
        let ledger = ledger().expect("bundled list");
        assert!(
            ledger
                .deliver
                .iter()
                .any(|(source, dest)| source == "docs/" && dest == ".agents/harness/docs/")
        );
        assert!(ledger.executable.iter().any(|rel| rel == githooks::ENTRY));
        assert_eq!(ledger.merge.len(), 1);
        let pairs = moves(&ledger);
        assert!(pairs.windows(2).all(|pair| pair[0].0.len() >= pair[1].0.len()));
    }

    #[test]
    fn delivered_files_expand_trees() {
        let ledger = ledger().expect("bundled list");
        let files = delivered_files(&ledger);
        assert!(
            files
                .iter()
                .any(|(dest, source)| dest == ".agents/harness/docs/layout.md" && source == "docs/layout.md")
        );
        assert!(files.iter().all(|(dest, _)| !dest.contains("__pycache__")));
    }

    /// A package in a temporary directory with `files` (relative paths and their text), and the list `harness-delivery.toml`.
    fn package_with(list: &str, files: &[&str]) -> crate::tempdir::TempDir {
        let dir = crate::tempdir::TempDir::new("delivery-tree-").expect("temp directory");
        fs::write(dir.path.join(LEDGER), list).expect("list");
        for rel in files {
            let path = dir.path.join(rel);
            fs::create_dir_all(path.parent().expect("parent")).expect("create the parent");
            fs::write(path, "x").expect("file");
        }
        dir
    }

    // The expansion in a working tree: a location gives the files on disk under it, without `__pycache__`, names that start
    // with a dot, `.pyc` and symlinks; a single file is not looked for on disk; for the same destination a later row
    // overwrites; the list is read from the package, and a row that lacks a key makes the whole list unreadable (the
    // passing example is the list without the broken row).
    #[test]
    fn a_working_tree_expands_a_location_without_excluded_files_and_symlinks() {
        let list = "[[deliver]]\nfrom = \"docs/\"\nto = \"d/\"\n[[deliver]]\nfrom = \"one.md\"\nto = \"d/b.md\"\n\
                    [[deliver]]\nfrom = \"other.md\"\nto = \"d/b.md\"\n";
        let package = package_with(
            list,
            &[
                "docs/a.md",
                "docs/sub/c.md",
                "docs/__pycache__/x.pyc",
                "docs/.hidden/y.md",
                "docs/.dot.md",
                "docs/z.pyc",
            ],
        );
        #[cfg(unix)]
        std::os::unix::fs::symlink("a.md", package.path.join("docs/link.md")).expect("symlink");
        let ledger = ledger_in_tree(&package.path).expect("a readable list");
        let mut files = delivered_files_in_tree(&ledger, &package.path);
        files.sort();
        let pair = |dest: &str, source: &str| (dest.to_string(), source.to_string());
        assert_eq!(
            files,
            vec![
                pair("d/a.md", "docs/a.md"),
                pair("d/b.md", "other.md"),
                pair("d/sub/c.md", "docs/sub/c.md")
            ]
        );

        let broken = package_with("[[deliver]]\nfrom = \"docs/\"\n", &[]);
        // A row that lacks a key names the key; a wrong form keeps the message of the TOML reader.
        let why = ledger_in_tree(&broken.path).err().expect("a row without a key");
        assert!(why.contains("'to'"), "{why}");
        assert!(why.contains("[[deliver]]"), "{why}");
        let wrong_form = package_with("deliver = [\n", &[]);
        let why = ledger_in_tree(&wrong_form.path).err().expect("a wrong form");
        assert!(!why.contains("[[deliver]]"), "{why}");
        let missing = crate::tempdir::TempDir::new("delivery-tree-").expect("temp directory");
        assert!(ledger_in_tree(&missing.path).is_err());
    }
}
