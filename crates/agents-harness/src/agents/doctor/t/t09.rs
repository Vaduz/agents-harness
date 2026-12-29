//! T09: the default values shown by the comments of the distributed settings.
//!
//! `check_t09` calls the stage functions in this order: `base_evidence` (1) → `read_template` (2) → `load_commented`
//! (3) → `collect_missing` (4) and `collect_mismatched` (5) for each section → `mismatched_row` (6) when a value
//! differs, or else `missing_tables_hint` (7) and `missing_lines_hint` (8) → `guidance_row` (9).
//!
//! A clone that has declined the settings unit (`config`) in its seed record does not use the distributed form, so it
//! is judged by `check_declined` alone (→ docs/decisions/doctor.md#設定の単位を断った-clone-の-t09-はコメントを外して書いた既定値だけを-fail-にする).

use crate::agents::doctor::common::draft::Draft;
use crate::agents::doctor::common::root;
use crate::agents::doctor::conditions::conds::{Conds, Outcome};
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Exc, Per, Reach, fixed_pass};
use crate::agents::doctor::conditions::words::{Arg, Phrase};
use crate::agents::doctor::row::{Origin, Row};
use crate::agents::doctor::words::{list, notes};
use crate::config::defaults::Defaults;
use crate::here;
use crate::i18n::Lang;
use crate::pyjson::value::Json as J;
use crate::{config, msg, msg_in};

use super::py_repr::py_repr;

fn absent_reason(lang: Lang, path: &str) -> String {
    msg_in!(
        lang,
        "doctor.t09.cond.absent",
        "{path} が無い（配布する形は、全行をコメントにした設定ファイル）",
        path = path
    )
}

fn absent_not_checked(lang: Lang, path: &str) -> String {
    msg_in!(
        lang,
        "doctor.t09.not_checked_absent",
        "{path} が無いので、コメントの既定値を比較する対象が無い",
        path = path
    )
}

const ABSENT_UNCHECKED: Exc = Exc {
    name: "absent",
    outcome: Outcome::NotChecked,
    arg: Arg::Path,
    reason: absent_not_checked,
};

static CONFIG_READABLE: Decl = Decl {
    id: "config.readable",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t09.cond.config_readable",
            "配布する設定ファイル（{path}）があり、読める",
            path = config::load::CONFIG_REL
        )
    },
    exceptions: &[Exc {
        name: "absent",
        outcome: Outcome::Missing,
        arg: Arg::Path,
        reason: absent_reason,
    }],
    reach: Reach::Always,
};

/// The prerequisite of the installed cell: the file was read. When it was not, the cell fails like the configured cell (a file that
/// exists but cannot be read) or is not checked (a file that is absent).
static INSTALLED_READY: Decl = Decl {
    id: "installed.file_ready",
    cell: CellOf::One("installed"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t09.cond.file_ready",
            "配布する設定ファイルを読める（読めなければ、コメントの行は確認しない）"
        )
    },
    exceptions: &[ABSENT_UNCHECKED],
    reach: Reach::Always,
};

static COMMENTED_PARSES: Decl = Decl {
    id: "commented.parses",
    cell: CellOf::One("installed"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t09.cond.commented_parses",
            "コメントを外した行が、テーブルごとに TOML として読める"
        )
    },
    exceptions: &[],
    reach: Reach::Always,
};

/// The prerequisite of the invocation cell: the commented lines were read as TOML. When they were not, the cell fails like the
/// installed cell, or is not checked when the file is absent.
static INVOCATION_READY: Decl = Decl {
    id: "invocation.commented_ready",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t09.cond.commented_ready",
            "配布する設定ファイルのコメントの行を TOML として読める（読めなければ、既定値と比較しない）"
        )
    },
    exceptions: &[ABSENT_UNCHECKED],
    reach: Reach::Always,
};

static DEFAULTS_AGREE: Decl = Decl {
    id: "defaults.agree",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t09.cond.defaults_agree",
            "コメントの値が、コードの既定値と一致する"
        )
    },
    exceptions: &[],
    reach: Reach::Always,
};

// A clone that has declined the settings unit does not use the distributed form: the settings and the installed cell have nothing to
// check.
static DECLINED_CONFIGURED: Decl = Decl {
    reach: Reach::When(Phrase::DeclinedConfig),
    ..fixed_pass("declined.configured.fixed", "configured", &[])
};

static DECLINED_INSTALLED: Decl = Decl {
    reach: Reach::When(Phrase::DeclinedConfig),
    ..fixed_pass("declined.installed.fixed", "installed", &[])
};

static DECLINED_NO_DEFAULT_COPY: Decl = Decl {
    id: "declined.no_default_copy",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t09.cond.no_default_copy",
            "コメントを外して書いたキーに、コードの既定値と同じ値のものが無い"
        )
    },
    exceptions: &[],
    reach: Reach::When(Phrase::DeclinedConfig),
};

/// The declarations of T09, in the order they are shown.
pub static DECLS: &[&Decl] = &[
    &CONFIG_READABLE,
    &DECLINED_CONFIGURED,
    &INSTALLED_READY,
    &COMMENTED_PARSES,
    &DECLINED_INSTALLED,
    &INVOCATION_READY,
    &DEFAULTS_AGREE,
    &DECLINED_NO_DEFAULT_COPY,
];

/// The conditions that hold once the file was read.
fn read_conds() -> Conds {
    let mut conds = Conds::new(DECLS);
    conds.check(&CONFIG_READABLE, "", true);
    conds.check(&INSTALLED_READY, "", true);
    conds
}

/// The conditions that hold once the commented lines were read as TOML.
fn parsed_conds() -> Conds {
    let mut conds = read_conds();
    conds.check(&COMMENTED_PARSES, "", true);
    conds.check(&INVOCATION_READY, "", true);
    conds
}

/// Keys that the user uncommented and wrote (section → key name).
fn written_keys(text: &str) -> Vec<(String, std::collections::BTreeSet<String>)> {
    let head = regex::Regex::new(r"^\[([A-Za-z_][\w.]*)\]\s*$").expect("regex");
    let key = regex::Regex::new(r"^([A-Za-z_][\w-]*)\s*=").expect("regex");
    let mut out: Vec<(String, std::collections::BTreeSet<String>)> = Vec::new();
    let mut table = String::new();
    for line in text.split('\n') {
        let stripped = line.trim();
        if let Some(found) = head.captures(stripped) {
            table = found[1].to_string();
            if !out.iter().any(|(name, _)| *name == table) {
                out.push((table.clone(), std::collections::BTreeSet::default()));
            }
            continue;
        }
        if stripped.starts_with('#') || table.is_empty() {
            continue;
        }
        if let Some(found) = key.captures(stripped)
            && let Some(slot) = out.iter_mut().find(|(name, _)| *name == table)
        {
            slot.1.insert(found[1].to_string());
        }
    }
    out
}

/// Picks up `key = value` for each section from commented-out lines (only those that can be read as TOML on one line).
fn commented_tables(text: &str) -> Vec<(String, Vec<String>)> {
    let commented_head = regex::Regex::new(r"^#\s*\[([A-Za-z_][\w.]*)\]\s*$").expect("regex");
    let commented_key = regex::Regex::new(r"^#\s*([A-Za-z_][\w-]*\s*=\s*.+?)\s*$").expect("regex");
    let written_head = regex::Regex::new(r"^\[([A-Za-z_][\w.]*)\]\s*$").expect("regex");
    let mut tables: Vec<(String, Vec<String>)> = Vec::new();
    let mut table = String::new();
    let open = |name: &str, tables: &mut Vec<(String, Vec<String>)>| {
        if !tables.iter().any(|(known, _)| known == name) {
            tables.push((name.to_string(), Vec::new()));
        }
    };
    for line in text.split('\n') {
        let stripped = line.trim();
        if let Some(found) = commented_head
            .captures(stripped)
            .or_else(|| written_head.captures(stripped))
        {
            table = found[1].to_string();
            open(&table, &mut tables);
            continue;
        }
        let Some(found) = commented_key.captures(stripped) else {
            continue;
        };
        if table.is_empty() {
            continue;
        }
        let row = found[1].to_string();
        if toml::from_str::<toml::Table>(&row).is_err() {
            continue;
        }
        if let Some(slot) = tables.iter_mut().find(|(known, _)| *known == table) {
            slot.1.push(row);
        }
    }
    tables
}

/// What the comparison with the defaults in the code found: keys whose commented value differs, keys that have no line,
/// and tables that have no heading.
#[derive(Default)]
struct Findings {
    mismatched: Vec<String>,
    missing: Vec<String>,
    missing_tables: Vec<String>,
}

/// The rows of one commented table (an empty list when the table is not in the template).
fn rows_of(tables: &[(String, Vec<String>)], name: &str) -> Vec<String> {
    tables
        .iter()
        .find(|(known, _)| known == name)
        .map_or_default(|(_, rows)| rows.clone())
}

/// The key name of a `key = value` row.
fn key_of(row: &str) -> String {
    row.split_once('=').map_or(row, |(k, _)| k).trim().to_string()
}

/// The section is the part before the last "." (git.pre_commit.enabled is `enabled` of [git.pre_commit]).
fn split_path(path: &str) -> (String, String) {
    let (section, key) = path.rsplit_once('.').unwrap_or(("", path));
    (section.to_string(), key.to_string())
}

/// Stage 1: the evidence that every outcome shares (the path of the settings).
fn base_evidence() -> J {
    let mut evidence = J::obj();
    evidence.set("path", config::load::CONFIG_REL);
    evidence
}

/// Stage 2: reads the distributed settings. When it cannot be read, returns the row of the outcome: a file that is absent
/// is `missing` (the user has not placed it; installed and invocation are not checked), and a file that exists but cannot
/// be read is a defect (all cells fail).
fn read_template(origin: Origin, evidence: &mut J) -> Result<String, Vec<Row>> {
    let path = root().join(config::load::CONFIG_REL);
    std::fs::read_to_string(&path).map_err(|err| {
        evidence.set("error", crate::reasons::os_error(&err, &path));
        vec![template_row(
            origin,
            evidence.clone(),
            err.kind() == std::io::ErrorKind::NotFound,
        )]
    })
}

/// The row for a distributed settings file that could not be read (`absent`: the file does not exist).
fn template_row(origin: Origin, evidence: J, absent: bool) -> Row {
    if absent {
        let mut draft = Draft::of(Conds::new(DECLS), evidence);
        draft
            .conds
            .put_exc(&CONFIG_READABLE, "", "absent", config::load::CONFIG_REL);
        draft.put_not_checked(&INSTALLED_READY, "", "absent", config::load::CONFIG_REL);
        draft.put_not_checked(&INVOCATION_READY, "", "absent", config::load::CONFIG_REL);
        return draft.row("T09", origin).remediation(msg!(
            "doctor.t09.absent",
            "{path} が無い（配布する形は、全行をコメントにした設定ファイル。置くと、コメントの既定値をコードと比較できる）",
            path = config::load::CONFIG_REL
        ));
    }
    let why = evidence
        .get("error")
        .and_then(J::as_str)
        .unwrap_or_default()
        .to_string();
    let mut draft = Draft::of(Conds::new(DECLS), evidence);
    for decl in [&CONFIG_READABLE, &INSTALLED_READY, &INVOCATION_READY] {
        draft.conds.put(decl, "", Outcome::Fail, why.as_str());
    }
    draft.row("T09", origin).remediation(msg!(
        "doctor.t09.unreadable",
        "{path} が読めない（配布する形は、全行をコメントにした設定ファイル）",
        path = config::load::CONFIG_REL
    ))
}

/// Stage 3: reads the commented-out lines as TOML, joined table by table. When they cannot be read, returns the row of
/// the outcome (fail).
fn load_commented(origin: Origin, evidence: &mut J, tables: &[(String, Vec<String>)]) -> Result<toml::Table, Vec<Row>> {
    let joined: Vec<String> = tables
        .iter()
        .map(|(name, rows)| format!("[{name}]\n{}", rows.join("\n")))
        .collect();
    let joined = joined.join("\n");
    toml::from_str(&joined).map_err(|err| {
        let why = crate::reasons::toml_error(&err, &joined);
        evidence.set("error", why.as_str());
        let mut conds = read_conds();
        conds.put(&COMMENTED_PARSES, "", Outcome::Fail, why.as_str());
        conds.put(&INVOCATION_READY, "", Outcome::Fail, why.as_str());
        vec![
            Row::new("T09", origin)
                .judged(conds)
                .evidence(evidence.clone())
                .remediation(msg!(
                    "doctor.t09.not_toml",
                    "コメントを外すと TOML として読めない行がある"
                )),
        ]
    })
}

/// Stage 4: finds the keys of one section whose line is in neither the commented lines nor the written keys, and
/// sorts them into keys and tables.
fn collect_missing(
    section: &str,
    defaults: &Defaults,
    tables: &[(String, Vec<String>)],
    written_tables: &[(String, std::collections::BTreeSet<String>)],
    found: &mut Findings,
) {
    let mut written: std::collections::BTreeSet<String> =
        rows_of(tables, section).iter().map(|row| key_of(row)).collect();
    for (name, keys) in written_tables {
        if name == section || name.starts_with(&format!("{section}.")) {
            written.extend(keys.iter().cloned());
        }
    }
    for (path_name, name) in crate::config::paths::paths_for(section, defaults) {
        let key = path_name.rsplit('.').next().unwrap_or(&path_name).to_string();
        let nested = path_name != key;
        if written.contains(&key) {
            continue;
        }
        let first = path_name.split('.').next().unwrap_or("");
        if nested
            && rows_of(tables, &format!("{section}.{first}"))
                .iter()
                .any(|row| key_of(row) == key)
        {
            continue;
        }
        let default = crate::config::defaults::find(defaults, &name);
        if matches!(default, Some(crate::config::value::Value::Table(_))) {
            let head = format!("{section}.{path_name}");
            let in_tables = tables.iter().any(|(known, _)| *known == head);
            let in_written = written_tables.iter().any(|(known, _)| *known == head);
            if !in_tables && !in_written {
                found.missing_tables.push(head);
            }
        } else {
            found.missing.push(format!("{section}.{path_name}"));
        }
    }
}

/// Stage 5: collects the keys of one section whose commented value differs from the default in the code.
fn collect_mismatched(section: &str, defaults: &Defaults, loaded: &toml::Table, found: &mut Findings) {
    let empty = toml::Table::new();
    let table = loaded.get(section).and_then(toml::Value::as_table).unwrap_or(&empty);
    let (got, _problems) = crate::config::coerce::coerce_table(table, defaults, section);
    for (name, default) in defaults {
        if matches!(default, crate::config::value::Value::Table(_)) {
            continue;
        }
        if let Some((_, value)) = got.iter().find(|(n, _)| n == name)
            && value != default
        {
            found.mismatched.push(msg!(
                "doctor.t09.mismatch",
                "{key}: コメント={comment} / コード={code}",
                key = format!("{section}.{name}"),
                comment = py_repr(value),
                code = py_repr(default)
            ));
        }
    }
}

/// Stage 6: the row for the keys whose commented value differs (fail). At most the first 5 are listed.
fn mismatched_row(origin: Origin, evidence: J, mismatched: &[String]) -> Row {
    let shown: Vec<String> = mismatched.iter().take(5).cloned().collect();
    let mut conds = parsed_conds();
    conds.put(&DEFAULTS_AGREE, "", Outcome::Fail, list(&shown));
    Row::new("T09", origin)
        .judged(conds)
        .evidence(evidence)
        .remediation(msg!(
            "doctor.t09.mismatched",
            "配布する設定ファイルのコメントが、コードの既定値と違う: {keys}",
            keys = list(&shown)
        ))
}

/// Stage 7: the guidance for the tables that have no heading. At most the first 3 are listed in the guidance. The rest
/// is shown by the count and a pointer to the list in evidence (the output for people has one line per item).
fn missing_tables_hint(missing_tables: &[String]) -> Option<String> {
    if missing_tables.is_empty() {
        return None;
    }
    let heads: Vec<String> = missing_tables
        .iter()
        .take(3)
        .map(|head| format!("# [{head}]"))
        .collect();
    Some(if missing_tables.len() > 3 {
        msg!(
            "doctor.t09.missing_tables_more",
            "既定値がテーブルのキーのうち、配布する設定ファイルにセクションの見出しが無いものが {count} 件ある（全件は doctor --json の evidence の missingTables）。追加する行の先頭の 3 件: {lines}",
            count = missing_tables.len(),
            lines = list(&heads)
        )
    } else {
        msg!(
            "doctor.t09.missing_tables",
            "既定値がテーブルのキーのうち、配布する設定ファイルにセクションの見出しが無いものが {count} 件ある。追加する行: {lines}",
            count = missing_tables.len(),
            lines = list(&heads)
        )
    })
}

/// Stage 8: the guidance for the keys that have no line. At most the first 3 are listed, as in stage 7.
fn missing_lines_hint(missing: &[String]) -> Option<String> {
    if missing.is_empty() {
        return None;
    }
    let sections: std::collections::BTreeSet<String> = missing.iter().map(|path| split_path(path).0).collect();
    let lines: Vec<String> = missing
        .iter()
        .take(3)
        .map(|path| {
            let (section, key) = split_path(path);
            msg!(
                "doctor.t09.line",
                "[{section}] # {key} = <既定値>",
                section = section,
                key = key
            )
        })
        .collect();
    Some(if missing.len() > 3 {
        msg!(
            "doctor.t09.missing_lines_more",
            "コードの既定値にあって、配布する設定ファイルに行が無いキーが {count} 件ある（{sections} セクション。バージョンアップで増えた分。全件は doctor --json の evidence の missingLines）。追加する行の先頭の 3 件: {lines}",
            count = missing.len(),
            sections = sections.len(),
            lines = list(&lines)
        )
    } else {
        msg!(
            "doctor.t09.missing_lines",
            "コードの既定値にあって、配布する設定ファイルに行が無いキーが {count} 件ある（{sections} セクション。バージョンアップで増えた分）。追加する行: {lines}",
            count = missing.len(),
            sections = sections.len(),
            lines = list(&lines)
        )
    })
}

/// Stage 9: the row when nothing differs. All cells pass; when a table or a key has no line, the guidance for it is kept
/// in the remediation as a note (the written values agree with the defaults in the code, so it is not a gap).
fn guidance_row(origin: Origin, evidence: J, hints: &[String]) -> Row {
    let mut conds = parsed_conds();
    conds.check(&DEFAULTS_AGREE, "", true);
    let row = Row::new("T09", origin).judged(conds).evidence(evidence);
    if hints.is_empty() {
        return row;
    }
    row.remediation(notes(hints))
}

/// Whether this clone has declined the settings unit in its seed record. The decision is the settings command's
/// (`configure::plan::declined`: the harness repository never counts, and a record that is absent or cannot be read is read as
/// not declined, so the distributed form is judged as before); doctor reads it and keeps no copy.
fn config_declined() -> bool {
    crate::configure::plan::declined(root())
}

/// The keys written (uncommented) in the file whose value is the same as the default in the code, as `section.key`
/// paths. `[language] repository` is left out because the rule writes it even when it is the same as the default. A
/// section with a value of a wrong type is skipped (T02 reports it).
fn same_as_default(loaded: &toml::Table, sections: &[(&'static str, Defaults)]) -> Vec<String> {
    let empty = toml::Table::new();
    let mut same = Vec::new();
    for (section, defaults) in sections {
        let table = loaded.get(*section).and_then(toml::Value::as_table).unwrap_or(&empty);
        let (got, problems) = crate::config::coerce::coerce_table(table, defaults, section);
        if !problems.is_empty() {
            continue;
        }
        let Some(section_table) = loaded.get(*section).and_then(toml::Value::as_table) else {
            continue;
        };
        for (path, name) in crate::config::paths::paths_for(section, defaults) {
            let path_name = format!("{section}.{path}");
            if crate::configure::keys::ALWAYS_WRITTEN.contains(&path_name.as_str())
                || crate::config::paths::dig(section_table, &path).is_none()
            {
                continue;
            }
            let default = crate::config::defaults::find(defaults, &name);
            if matches!(default, Some(crate::config::value::Value::Table(_))) {
                continue;
            }
            if let Some((_, value)) = got.iter().find(|(n, _)| *n == name)
                && Some(value) == default
            {
                same.push(path_name);
            }
        }
    }
    same
}

/// The row for a clone that has declined the settings unit: fail only when a written key has the same value as the
/// default in the code (at most the first 5 are listed), and pass otherwise. A file that is absent, cannot be read, or
/// is not TOML is not judged here (T02 reports it).
fn check_declined(origin: Origin, mut evidence: J) -> Row {
    evidence.set("declined", true);
    let same = std::fs::read_to_string(root().join(config::load::CONFIG_REL))
        .ok()
        .and_then(|text| toml::from_str::<toml::Table>(&text).ok())
        .map_or_default(|loaded| same_as_default(&loaded, &crate::config::defaults::section_defaults()));
    evidence.set("sameAsDefault", same.clone());
    let mut conds = Conds::new(DECLS);
    conds.check(&DECLINED_CONFIGURED, "", true);
    conds.check(&DECLINED_INSTALLED, "", true);
    if same.is_empty() {
        conds.check(&DECLINED_NO_DEFAULT_COPY, "", true);
        return Row::new("T09", origin).judged(conds).evidence(evidence);
    }
    let shown: Vec<String> = same.iter().take(5).cloned().collect();
    conds.put(&DECLINED_NO_DEFAULT_COPY, "", Outcome::Fail, list(&shown));
    Row::new("T09", origin)
        .judged(conds)
        .evidence(evidence)
        .remediation(msg!(
            "doctor.t09.same_as_default",
            "設定の単位 config を断った clone で、コメントを外して書いたキーの値が、コードの既定値と同じ（行を削除すると既定値が適用される）: {keys}",
            keys = list(&shown)
        ))
}

/// T09: whether the default values shown by the comments of the distributed settings are the same as the default values
/// in the code.
pub fn check_t09() -> Vec<Row> {
    let origin = here!("check_t09");
    let sections = crate::config::defaults::section_defaults();
    let mut evidence = base_evidence();
    if config_declined() {
        return vec![check_declined(origin, evidence)];
    }
    let text = match read_template(origin, &mut evidence) {
        Ok(text) => text,
        Err(rows) => return rows,
    };
    let tables = commented_tables(&text);
    let written_tables = written_keys(&text);
    let loaded = match load_commented(origin, &mut evidence, &tables) {
        Ok(loaded) => loaded,
        Err(rows) => return rows,
    };
    let mut found = Findings::default();
    for (section, defaults) in &sections {
        collect_missing(section, defaults, &tables, &written_tables, &mut found);
        collect_mismatched(section, defaults, &loaded, &mut found);
    }
    let keys: usize = tables.iter().map(|(_, rows)| rows.len()).sum();
    evidence
        .set("keys", keys)
        .set("mismatched", found.mismatched.clone())
        .set("missingLines", found.missing.clone())
        .set("missingTables", found.missing_tables.clone());
    if !found.mismatched.is_empty() {
        return vec![mismatched_row(origin, evidence, &found.mismatched)];
    }
    let hints: Vec<String> = [
        missing_tables_hint(&found.missing_tables),
        missing_lines_hint(&found.missing),
    ]
    .into_iter()
    .flatten()
    .collect();
    vec![guidance_row(origin, evidence, &hints)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::doctor::row::{FAIL, MISSING, NOT_CHECKED, PASS, UNCHECKED};

    // What T09 picks up is the commented-out lines that can be read as TOML on one line (commented prose is not picked
    // up).
    #[test]
    fn commented_tables_skip_prose() {
        let text = "# [docs]\n# index = \"AGENTS.md\"\n# docs_only = true は「文書だけの変更でも回す」。\n[git]\n# enabled = true\n";
        let tables = commented_tables(text);
        assert_eq!(
            tables,
            [
                ("docs".to_string(), vec!["index = \"AGENTS.md\"".to_string()]),
                ("git".to_string(), vec!["enabled = true".to_string()])
            ]
        );
        let written = written_keys("[docs]\nindex = \"README.md\"\n# roots = []\n");
        assert_eq!(written.len(), 1);
        assert!(written[0].1.contains("index"));
    }

    // The section is the part before the last "." (a path with no "." has an empty section).
    #[test]
    fn split_path_cuts_at_the_last_dot() {
        assert_eq!(
            split_path("git.pre_commit.enabled"),
            ("git.pre_commit".to_string(), "enabled".to_string())
        );
        assert_eq!(split_path("docs.index"), ("docs".to_string(), "index".to_string()));
        assert_eq!(split_path("index"), (String::new(), "index".to_string()));
    }

    #[test]
    fn key_of_takes_the_name_before_the_equal_sign() {
        assert_eq!(key_of("enabled = true"), "enabled");
        assert_eq!(key_of("roots=[]"), "roots");
        assert_eq!(key_of("bare"), "bare");
    }

    // Pairs of the examples that give no guidance and the examples that give it. Up to 3 items use the form without
    // the pointer to the list in evidence, and 4 or more use the form with it.
    #[test]
    fn hints_are_given_only_for_what_is_missing() {
        assert_eq!(missing_tables_hint(&[]), None);
        assert_eq!(missing_lines_hint(&[]), None);
        let tables: Vec<String> = ["a.x", "a.y", "a.z"].iter().map(ToString::to_string).collect();
        let few = missing_tables_hint(&tables).expect("3 entries give a hint");
        assert!(few.contains("# [a.z]") && !few.contains("missingTables"));
        let tables: Vec<String> = ["a.x", "a.y", "a.z", "a.w"].iter().map(ToString::to_string).collect();
        let many = missing_tables_hint(&tables).expect("4 entries give a hint");
        assert!(many.contains("# [a.z]") && !many.contains("# [a.w]") && many.contains("missingTables"));
        let lines: Vec<String> = ["git.a", "git.b", "git.c"].iter().map(ToString::to_string).collect();
        let few = missing_lines_hint(&lines).expect("3 entries give a hint");
        assert!(few.contains("[git] # c = ") && !few.contains("missingLines"));
        let lines: Vec<String> = ["git.a", "git.b", "git.c", "git.d"]
            .iter()
            .map(ToString::to_string)
            .collect();
        let many = missing_lines_hint(&lines).expect("4 entries give a hint");
        assert!(!many.contains("# d = ") && many.contains("missingLines"));
    }

    // Pairs of the examples with and without guidance: both pass, and the guidance is kept only as a note in the
    // remediation (it does not turn a pass into a gap; falsifying: a cell that is not a pass when only a hint exists).
    #[test]
    fn guidance_row_passes_and_keeps_the_hints_as_a_note() {
        let origin = crate::here!("t");
        let plain = guidance_row(origin, J::obj(), &[]);
        assert_eq!(
            (plain.configured, plain.installed, plain.invocation),
            (PASS, PASS, PASS)
        );
        assert!(plain.remediation.is_empty());
        let hinted = guidance_row(origin, J::obj(), &["足す".to_string()]);
        assert_eq!(
            (hinted.configured, hinted.installed, hinted.invocation),
            (PASS, PASS, PASS)
        );
        assert_eq!(hinted.remediation, "足す");
    }

    // A settings file that is absent is `missing` with a reason for each cell that is not checked; one that exists but cannot
    // be read is a defect with all cells failing (falsifying: an absent file that fails hides that nothing is placed yet;
    // an unreadable file that is `missing` hides a broken file).
    #[test]
    fn template_row_tells_an_absent_file_from_an_unreadable_one() {
        // The absent file is `missing` in the settings and not checked in the other two, each by its own condition; the unreadable file
        // fails all three conditions, with the error as the reason.
        fn kinds(row: &Row) -> Vec<(&str, Outcome)> {
            row.conditions.iter().map(|c| (c.id.as_str(), c.outcome)).collect()
        }

        let origin = crate::here!("t");
        let absent = template_row(origin, J::obj(), true);
        assert_eq!(
            (absent.configured, absent.installed, absent.invocation),
            (MISSING, UNCHECKED, UNCHECKED)
        );
        assert!(!absent.remediation.is_empty());
        let reasons = absent.evidence.get(NOT_CHECKED).expect("reason");
        assert!(reasons.get("installed").is_some() && reasons.get("invocation").is_some());
        let unreadable = template_row(origin, J::obj(), false);
        assert_eq!(
            (unreadable.configured, unreadable.installed, unreadable.invocation),
            (FAIL, FAIL, FAIL)
        );
        assert!(!unreadable.remediation.is_empty());
        assert!(unreadable.evidence.get(NOT_CHECKED).is_none());
        assert_eq!(
            kinds(&absent),
            [
                ("config.readable", Outcome::Missing),
                ("installed.file_ready", Outcome::NotChecked),
                ("invocation.commented_ready", Outcome::NotChecked)
            ]
        );
        assert!(absent.conditions[1].reason.contains(config::load::CONFIG_REL));
        let mut broken = J::obj();
        broken.set("error", "denied");
        let unreadable = template_row(origin, broken, false);
        assert!(
            unreadable
                .conditions
                .iter()
                .all(|c| c.outcome == Outcome::Fail && c.reason == "denied")
        );
        assert_eq!(unreadable.conditions.len(), 3);
    }

    // Failing example: written keys with the default value, including a nested key and a table key that is left out.
    // Passing examples: a different value, `[language] repository`, and a section with a value of a wrong type.
    #[test]
    fn same_as_default_names_only_written_keys_with_the_default_value() {
        let sections = crate::config::defaults::section_defaults();
        let read = |text: &str| same_as_default(&text.parse::<toml::Table>().expect("TOML"), &sections);
        assert_eq!(
            read("[docs]\nenabled = true\n[git.pre_commit]\nenabled = true\n"),
            ["git.pre_commit.enabled", "docs.enabled"]
        );
        assert!(read("[docs]\nenabled = false\n").is_empty());
        assert!(read("[language]\nrepository = \"en\"\n").is_empty());
        assert!(read("[docs]\nenabled = \"yes\"\n").is_empty());
        assert!(read("").is_empty());
    }
}
