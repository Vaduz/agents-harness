//! The list `LIST_REL`: its entries, reading it, and the toolchain versions it was made for.

use std::fs;
use std::path::Path;

/// The list and the texts kept beside it (relative to the clone root).
pub(super) const LIST_REL: &str = "crates/agents-harness/src/devtools/release_assets/licenses.toml";
pub(super) const TEXTS_REL: &str = "crates/agents-harness/src/devtools/release_assets/license_texts";
/// Where the toolchain versions are declared.
pub(super) const TOOLS_REL: &str = ".config/mise/conf.d/rust-dev.toml";

/// One entry of the list: a crate, or something linked that is not in Cargo.lock (`[[other]]`).
pub(super) struct Entry {
    pub(super) name: String,
    pub(super) version: String,
    pub(super) license: String,
    pub(super) files: Vec<String>,
    pub(super) texts: Vec<String>,
    pub(super) source: Option<String>,
    pub(super) note: Option<String>,
    /// Written at the head of the notices, before the list of components.
    pub(super) notice: Option<String>,
    pub(super) targets: Option<Vec<String>>,
}

impl Entry {
    pub(super) fn applies(&self, target: &str) -> bool {
        self.targets
            .as_ref()
            .is_none_or(|targets| targets.iter().any(|t| t == target))
    }

    pub(super) fn label(&self) -> String {
        if self.version.is_empty() {
            self.name.clone()
        } else {
            format!("{} {}", self.name, self.version)
        }
    }
}

pub(super) struct List {
    pub(super) rust: String,
    pub(super) zig: String,
    pub(super) crates: Vec<Entry>,
    pub(super) others: Vec<Entry>,
    pub(super) glibc: Option<Recorded>,
}

/// The `[glibc]` section: the glibc floor and the two digests of the files of zig it was written for (→ `glibc`).
pub(super) struct Recorded {
    pub(super) floor: String,
    pub(super) start_source: String,
    pub(super) other_sources: String,
}

fn strings(table: &toml::Table, key: &str) -> Result<Vec<String>, String> {
    let Some(value) = table.get(key) else {
        return Ok(Vec::new());
    };
    value
        .as_array()
        .and_then(|list| list.iter().map(|v| v.as_str().map(str::to_string)).collect())
        .ok_or_else(|| format!("`{key}` が文字列の並びでない"))
}

fn entry(value: &toml::Value) -> Result<Entry, String> {
    let table = value.as_table().ok_or("項目が表でない")?;
    let text = |key: &str| table.get(key).and_then(toml::Value::as_str).map(str::to_string);
    Ok(Entry {
        name: text("name").ok_or("`name` が無い")?,
        version: text("version").unwrap_or_default(),
        license: text("license").ok_or("`license` が無い")?,
        files: strings(table, "files")?,
        texts: strings(table, "texts")?,
        source: text("source"),
        note: text("note"),
        notice: text("notice"),
        targets: table
            .contains_key("targets")
            .then(|| strings(table, "targets"))
            .transpose()?,
    })
}

fn entries(table: &toml::Table, key: &str) -> Result<Vec<Entry>, String> {
    table
        .get(key)
        .and_then(toml::Value::as_array)
        .map_or(Ok(Vec::new()), |list| list.iter().map(entry).collect())
}

fn read_table(path: &Path) -> Result<toml::Table, String> {
    let text = fs::read_to_string(path).map_err(|err| format!("{} を読めない: {err}", path.display()))?;
    text.parse()
        .map_err(|err| format!("{} を読めない: {err}", path.display()))
}

fn recorded(table: &toml::Table) -> Option<Recorded> {
    let section = table.get("glibc")?;
    let text = |key: &str| section.get(key).and_then(toml::Value::as_str).unwrap_or_default();
    Some(Recorded {
        floor: text("floor").to_string(),
        start_source: text("start_source").to_string(),
        other_sources: text("other_sources").to_string(),
    })
}

/// Reads the list of the clone at `root`.
pub(super) fn load(root: &Path) -> Result<List, String> {
    let table = read_table(&root.join(LIST_REL))?;
    let toolchain = |key: &str| {
        table
            .get("toolchain")
            .and_then(|t| t.get(key))
            .and_then(toml::Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| format!("{LIST_REL} の [toolchain] に `{key}` が無い"))
    };
    Ok(List {
        rust: toolchain("rust")?,
        zig: toolchain("zig")?,
        crates: entries(&table, "crate")?,
        others: entries(&table, "other")?,
        glibc: recorded(&table),
    })
}

/// The differences between the versions the list was made for and the ones declared in `TOOLS_REL`.
pub(super) fn toolchain_differences(root: &Path, list: &List) -> Vec<String> {
    let table = match read_table(&root.join(TOOLS_REL)) {
        Ok(table) => table,
        Err(why) => return vec![why],
    };
    let declared = |tool: &str| {
        let value = table.get("tools")?.get(tool)?;
        value
            .as_str()
            .or_else(|| value.get("version").and_then(toml::Value::as_str))
            .map(str::to_string)
    };
    [("rust", &list.rust), ("zig", &list.zig)]
        .into_iter()
        .filter_map(|(tool, listed)| {
            let declared = declared(tool).unwrap_or_default();
            (declared != *listed).then(|| {
                format!(
                    "{tool} の宣言は {declared}、一覧は {listed}（{LIST_REL} の [toolchain] と [[other]] の表示を見直して揃える）"
                )
            })
        })
        .collect()
}
