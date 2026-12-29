//! The harness-side ledger: the units (`[[unit]]`) and the history columns (`[history.<language>]`), and how they are read and
//! rewritten (→ docs/adr/0003-bundle-template-seeds-in-harness.md#決定).

use std::fmt::Write as _;

use super::{ORIGINAL, list_separator, parse_table, string_of, strings_of};
use crate::i18n::Lang;
use crate::msg;
use crate::pyjson;
use crate::pytext;

/// The harness-side ledger (a path inside the package).
pub const LEDGER: &str = "harness-template.toml";
/// The table inside the ledger that the tool writes (`[history.<language>]`). Placed as the last table of the ledger.
pub(super) const HISTORY: &str = "history";
pub(super) const RETIRED: &str = "retired";

/// A unit (a meaningful group).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unit {
    pub name: String,
    pub description: String,
    /// A file, or a directory ending in `/` (paths in the derived repository).
    pub paths: Vec<String>,
    /// The condition for applying (the name of a language in `languages::node::MARKERS`). If absent, it applies to every
    /// clone.
    pub when: Option<String>,
    /// Name prefixes (compared without regard to case) of entries in the root of the derived repository. If any entry
    /// begins with one of them, the unit is left alone: nothing is placed, and the record does not change. Empty means
    /// the unit does not look.
    pub skip_if_present: Vec<String>,
    /// Whether the placeholder heading on the first line of the unit's Markdown files (`# <プロジェクト名>` or
    /// `# (Project name)`) is replaced with the name of the project when the file is placed. Such a unit also has
    /// `skip_if_present`, because the placed file no longer matches the seed's blob.
    pub fill_project_name: bool,
}

impl Unit {
    /// Whether a path in the derived repository matches any of this unit's `paths`.
    pub fn covers(&self, rel: &str) -> bool {
        self.paths.iter().any(|path| hits(path, rel))
    }
}

/// Whether `path` (a file, or a directory ending in `/`) matches `rel` (a path in the derived repository).
pub(super) fn hits(path: &str, rel: &str) -> bool {
    if path.ends_with('/') {
        rel.starts_with(path)
    } else {
        rel == path
    }
}

/// The history columns of one language (a sequence of (path in the derived repository, sequence of blob names (newest
/// first))).
///
/// A seed that left the units (`[[retired]]`): the path in the derived repository, the file the harness manages in its place
/// (if any), and every version it had (blob names, in every language; the newest first). `sync` deletes a copy that
/// still equals one of the versions, and leaves a copy that was edited (→ docs/decisions/sync.md#外した-seed-の写しは手を入れていなければ消す).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Retired {
    pub path: String,
    /// The unit the seed belonged to. A clone that declined the unit keeps its file under this path whatever the contents are.
    pub unit: Option<String>,
    pub replaced_by: Option<String>,
    pub blobs: Vec<String>,
}

pub type Rows = Vec<(String, Vec<String>)>;

/// The harness-side ledger as read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ledger {
    pub units: Vec<Unit>,
    pub retired: Vec<Retired>,
    /// The history columns per language (`[history.<language>]`). The order is the ledger's order.
    pub history: Vec<(Lang, Rows)>,
}

impl Ledger {
    /// The history column of that language (empty if the ledger has none).
    pub fn rows(&self, lang: Lang) -> &[(String, Vec<String>)] {
        self.history
            .iter()
            .find(|(each, _)| *each == lang)
            .map_or(&[], |(_, rows)| rows.as_slice())
    }

    /// The blob names of the past versions of that path in that language (newest first). None if it is not in that
    /// language's column (it does not fall back to the original's column).
    pub fn row(&self, lang: Lang, rel: &str) -> Option<&[String]> {
        self.rows(lang)
            .iter()
            .find(|(path, _)| path == rel)
            .map(|(_, blobs)| blobs.as_slice())
    }
}

/// Reads the ledger. If the form is wrong, the reason (what to fix).
pub fn parse_ledger(text: &str) -> Result<Ledger, String> {
    let table = parse_table(text)?;
    let mut ledger = Ledger::default();
    for (key, value) in &table {
        match key.as_str() {
            "unit" => {
                let items = value
                    .as_array()
                    .ok_or_else(|| msg!("template_ledger.unit_not_array", "unit が表の配列（[[unit]]）でない"))?;
                for (index, item) in items.iter().enumerate() {
                    ledger.units.push(parse_unit(item, index + 1)?);
                }
            }
            RETIRED => {
                let items = value.as_array().ok_or_else(|| {
                    msg!(
                        "template_ledger.retired_not_array",
                        "retired が表の配列（[[retired]]）でない"
                    )
                })?;
                for (index, item) in items.iter().enumerate() {
                    ledger.retired.push(parse_retired(item, index + 1)?);
                }
            }
            HISTORY => {
                let langs = value.as_table().ok_or_else(|| {
                    msg!(
                        "template_ledger.history_not_table",
                        "history が表でない（[history.<言語>] の形で書く）"
                    )
                })?;
                for (code, rows) in langs {
                    let lang = Lang::from_code(code).ok_or_else(|| {
                        msg!(
                            "template_ledger.history_not_language",
                            "history.{code} は言語でない（[history.<言語>] の形で書く。言語は {codes}）",
                            code = code,
                            codes = language_codes()
                        )
                    })?;
                    let rows = rows.as_table().ok_or_else(|| {
                        msg!(
                            "template_ledger.history_lang_not_table",
                            "history.{code} が表でない",
                            code = code
                        )
                    })?;
                    let mut table = Vec::new();
                    for (path, blobs) in rows {
                        table.push((
                            path.clone(),
                            strings_of(
                                blobs,
                                &msg!(
                                    "template_ledger.history_path",
                                    "history.{code} の {path}",
                                    code = code,
                                    path = path
                                ),
                            )?,
                        ));
                    }
                    ledger.history.push((lang, table));
                }
            }
            other => {
                return Err(msg!(
                    "template_ledger.unknown_top_key",
                    "知らないキー {other}（使えるのは unit・retired・history）",
                    other = other
                ));
            }
        }
    }
    Ok(ledger)
}

fn parse_retired(item: &toml::Value, number: usize) -> Result<Retired, String> {
    let at = msg!("template_ledger.retired_at", "{number} 番目の retired", number = number);
    let table = item
        .as_table()
        .ok_or_else(|| msg!("template_ledger.retired_not_table", "{at} が表でない", at = at))?;
    let mut path = None;
    let mut unit = None;
    let mut replaced_by = None;
    let mut blobs = None;
    for (key, value) in table {
        let what = msg!("template_ledger.retired_key", "{at} の {key}", at = at, key = key);
        match key.as_str() {
            "path" => path = Some(string_of(value, &what)?),
            "unit" => unit = Some(string_of(value, &what)?),
            "replaced_by" => replaced_by = Some(string_of(value, &what)?),
            "blobs" => blobs = Some(strings_of(value, &what)?),
            other => {
                return Err(msg!(
                    "template_ledger.unknown_retired_key",
                    "{at} に知らないキー {other}（使えるのは path・unit・replaced_by・blobs）",
                    at = at,
                    other = other
                ));
            }
        }
    }
    let missing = |key: &str| {
        msg!(
            "template_ledger.missing_retired_key",
            "{at} に {key} が無い",
            at = at,
            key = key
        )
    };
    Ok(Retired {
        path: path.ok_or_else(|| missing("path"))?,
        unit,
        replaced_by,
        blobs: blobs.ok_or_else(|| missing("blobs"))?,
    })
}

fn parse_unit(item: &toml::Value, number: usize) -> Result<Unit, String> {
    let at = msg!("template_ledger.unit_at", "{number} 番目の unit", number = number);
    let table = item
        .as_table()
        .ok_or_else(|| msg!("template_ledger.unit_not_table", "{at} が表でない", at = at))?;
    let mut name = None;
    let mut description = None;
    let mut paths = None;
    let mut when = None;
    let mut skip_if_present = Vec::new();
    let mut fill_project_name = false;
    for (key, value) in table {
        let what = msg!("template_ledger.unit_key", "{at} の {key}", at = at, key = key);
        match key.as_str() {
            "name" => name = Some(string_of(value, &what)?),
            "description" => description = Some(string_of(value, &what)?),
            "paths" => paths = Some(strings_of(value, &what)?),
            "when" => when = Some(string_of(value, &what)?),
            "skip_if_present" => skip_if_present = strings_of(value, &what)?,
            "fill_project_name" => {
                fill_project_name = value.as_bool().ok_or_else(|| {
                    msg!(
                        "template_ledger.unit_key_not_bool",
                        "{what} が真偽値でない",
                        what = what
                    )
                })?;
            }
            other => {
                return Err(msg!(
                    "template_ledger.unknown_unit_key",
                    "{at} に知らないキー {other}（使えるのは name・description・paths・when・skip_if_present・fill_project_name）",
                    at = at,
                    other = other
                ));
            }
        }
    }
    let missing = |key: &str| {
        msg!(
            "template_ledger.missing_unit_key",
            "{at} に {key} が無い",
            at = at,
            key = key
        )
    };
    Ok(Unit {
        name: name.ok_or_else(|| missing("name"))?,
        description: description.ok_or_else(|| missing("description"))?,
        paths: paths.ok_or_else(|| missing("paths"))?,
        when,
        skip_if_present,
        fill_project_name,
    })
}

/// The names of languages that can be written in the history table (`ja, en`).
fn language_codes() -> String {
    Lang::ALL.map(Lang::code).join(&list_separator())
}

/// The `[history.<language>]` tables (the form written as the last tables of the ledger). Languages are in the order of
/// `Lang::ALL`, and keys in path order. The original's table is written even with no rows, and a translation's
/// language's table only when it has rows.
fn history_block(history: &[(Lang, Rows)]) -> String {
    let mut out = String::new();
    for lang in Lang::ALL {
        let Some((_, rows)) = history.iter().find(|(each, _)| *each == lang) else {
            continue;
        };
        if lang != ORIGINAL && rows.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        let mut rows: Vec<&(String, Vec<String>)> = rows.iter().collect();
        rows.sort_by(|a, b| a.0.cmp(&b.0));
        let _ = writeln!(out, "[{HISTORY}.{}]", lang.code());
        for (rel, blobs) in rows {
            let _ = writeln!(out, "{} = [", pyjson::dump::quoted(rel));
            for blob in blobs {
                let _ = writeln!(out, "  {},", pyjson::dump::quoted(blob));
            }
            out.push_str("]\n");
        }
    }
    out
}

/// Replaces only the `[history.<language>]` tables in the body of the ledger. Adds them at the end if there are none.
///
/// `[history.<language>]` follows the rule of being placed as the last table of the ledger, and everything from the
/// first heading line to the end is replaced. If a table heading that is not a history column (`[` at the start of a
/// line) comes after it, it stops without rewriting. Other tables and comments are kept. The earlier form's heading
/// `[history]` is also treated as a history column's heading.
pub fn rewrite_history(text: &str, history: &[(Lang, Rows)]) -> Result<String, String> {
    let lines = pytext::splitlines_keepends(text);
    let head = msg!("template_ledger.history_head", "[{history}.<言語>]", history = HISTORY);
    let is_history = |line: &str| {
        let line = line.trim_end();
        line == format!("[{HISTORY}]") || (line.starts_with(&format!("[{HISTORY}.")) && line.ends_with(']'))
    };
    let block = history_block(history);
    let Some(start) = lines.iter().position(|line| is_history(line)) else {
        let prefix = if text.is_empty() || text.ends_with("\n\n") {
            text.to_string()
        } else if text.ends_with('\n') {
            format!("{text}\n")
        } else {
            format!("{text}\n\n")
        };
        return Ok(format!("{prefix}{block}"));
    };
    if let Some(after) = lines[start + 1..]
        .iter()
        .find(|line| line.starts_with('[') && !is_history(line))
    {
        return Err(msg!(
            "template_ledger.table_after",
            "{head} の後に別の表（{table}）がある。{head} は一覧の最後の表に置く（書き換えずに停止する）",
            head = head,
            table = after.trim_end()
        ));
    }
    Ok(format!("{}{block}", lines[..start].concat()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    const C: &str = "cccccccccccccccccccccccccccccccccccccccc";

    fn history(rows: &[(&str, &[&str])]) -> Vec<(String, Vec<String>)> {
        rows.iter()
            .map(|(rel, blobs)| {
                (
                    rel.to_string(),
                    blobs.iter().map(std::string::ToString::to_string).collect(),
                )
            })
            .collect()
    }

    #[test]
    fn ledger_parses_units_and_history() {
        let text = format!(
            "# 説明\n[[unit]]\nname = \"readme\"\ndescription = \"README\"\npaths = [\"README.md\"]\n\n\
             [[unit]]\nname = \"node\"\ndescription = \"Node\"\npaths = [\"tsconfig.json\"]\nwhen = \"node\"\nskip_if_present = [\"LICENSE\"]\nfill_project_name = true\n\n\
             [history.ja]\n\"README.md\" = [\"{A}\", \"{B}\"]\n\n[history.en]\n\"README.md\" = [\"{C}\"]\n"
        );
        let ledger = parse_ledger(&text).unwrap();
        assert_eq!(ledger.units.len(), 2);
        assert_eq!(ledger.units[1].when.as_deref(), Some("node"));
        assert_eq!(ledger.units[0].when, None);
        assert_eq!(ledger.units[1].skip_if_present, ["LICENSE"]);
        assert!(ledger.units[0].skip_if_present.is_empty());
        assert!(ledger.units[1].fill_project_name && !ledger.units[0].fill_project_name);
        assert_eq!(ledger.row(Lang::Ja, "README.md").unwrap(), [A, B]);
        assert!(ledger.row(Lang::Ja, "LICENSE").is_none());
        assert_eq!(ledger.rows(Lang::En), history(&[("README.md", &[C])]));
    }

    #[test]
    fn ledger_parses_retired() {
        let text = format!(
            "[[retired]]\npath = \"a.yml\"\nreplaced_by = \"b.yml\"\nblobs = [\"{A}\", \"{B}\"]\n\n\
             [[retired]]\npath = \"c.yaml\"\nblobs = [\"{C}\"]\n"
        );
        let ledger = parse_ledger(&text).unwrap();
        assert_eq!(ledger.retired.len(), 2);
        assert_eq!(ledger.retired[0].replaced_by.as_deref(), Some("b.yml"));
        assert_eq!(ledger.retired[0].blobs, [A, B]);
        assert_eq!(ledger.retired[1].replaced_by, None);
        assert!(parse_ledger("").unwrap().retired.is_empty());
    }

    #[test]
    fn ledger_rejects_wrong_shapes() {
        let cases = [
            ("x = 1\n", "知らないキー x"),
            ("unit = 1\n", "表の配列"),
            ("[[unit]]\nname = \"a\"\ndescription = \"d\"\n", "paths が無い"),
            (
                "[[unit]]\nname = \"a\"\ndescription = \"d\"\npaths = \"README.md\"\n",
                "配列でない",
            ),
            (
                "[[unit]]\nname = \"a\"\ndescription = \"d\"\npaths = []\npath = []\n",
                "知らないキー path",
            ),
            (
                "[history.ja]\n\"README.md\" = \"x\"\n",
                "history.ja の README.md が配列でない",
            ),
            // The earlier form ([history] without a language) and an unknown language.
            ("[history]\n\"README.md\" = [\"x\"]\n", "history.README.md は言語でない"),
            ("[history.fr]\n\"README.md\" = [\"x\"]\n", "history.fr は言語でない"),
            ("history = 1\n", "history が表でない"),
            ("[history]\nja = 1\n", "history.ja が表でない"),
            ("[[unit]\n", "TOML として読めない"),
            ("retired = 1\n", "表の配列"),
            ("[[retired]]\npath = \"a\"\n", "blobs が無い"),
            ("[[retired]]\nblobs = []\n", "path が無い"),
            ("[[retired]]\npath = \"a\"\nblobs = []\nx = 1\n", "知らないキー x"),
        ];
        for (text, needle) in cases {
            let err = parse_ledger(text).unwrap_err();
            assert!(err.contains(needle), "{text:?} → {err} (does not contain {needle})");
        }
    }

    #[test]
    fn history_block_is_sorted_and_parses_back() {
        let ja = history(&[("b.md", &[B, A]), ("a \"q\".md", &[C])]);
        let block = history_block(&[(Lang::Ja, ja.clone())]);
        assert_eq!(
            block,
            format!("[history.ja]\n\"a \\\"q\\\".md\" = [\n  \"{C}\",\n]\n\"b.md\" = [\n  \"{B}\",\n  \"{A}\",\n]\n")
        );
        let back = parse_ledger(&block).unwrap();
        assert_eq!(back.row(Lang::Ja, "b.md").unwrap(), [B, A]);
        assert_eq!(back.row(Lang::Ja, "a \"q\".md").unwrap(), [C]);
        // A translation language's table is written after the original's table, and only when it has rows. The order is
        // ja, en regardless of the order passed in.
        let en = history(&[("b.md", &[A])]);
        let both = history_block(&[(Lang::En, en.clone()), (Lang::Ja, ja.clone())]);
        assert_eq!(both, format!("{block}\n[history.en]\n\"b.md\" = [\n  \"{A}\",\n]\n"));
        let back = parse_ledger(&both).unwrap();
        assert_eq!(back.rows(Lang::En), en);
        assert_eq!(back.row(Lang::Ja, "b.md").unwrap(), [B, A]);
        assert_eq!(history_block(&[(Lang::Ja, ja), (Lang::En, Vec::new())]), block);
    }

    #[test]
    fn rewrite_history_replaces_only_the_last_table() {
        let rows = vec![(Lang::Ja, history(&[("README.md", &[A])]))];
        let units = "# 手で書いた説明\n[[unit]]\nname = \"readme\"\ndescription = \"d\"\npaths = [\"README.md\"]\n";
        // Passing example: if there is no table, it is added at the end.
        let added = rewrite_history(units, &rows).unwrap();
        assert_eq!(added, format!("{units}\n{}", history_block(&rows)));
        // Passing example: if a table exists, everything from the first heading to the end is replaced and the earlier
        // part (including comments) is kept. The same when there are 2 language tables, and also with the earlier form
        // ([history]).
        for table in [
            format!(
                "[history.ja]\n\"README.md\" = [\n  \"{B}\",\n]\n\n[history.en]\n\"README.md\" = [\n  \"{C}\",\n]\n"
            ),
            format!("[history]\n\"README.md\" = [\n  \"{B}\",\n]\n"),
        ] {
            let old = format!("{units}\n# 道具が書く\n{table}");
            let replaced = rewrite_history(&old, &rows).unwrap();
            assert_eq!(replaced, format!("{units}\n# 道具が書く\n{}", history_block(&rows)));
            assert_eq!(
                parse_ledger(&replaced).unwrap().row(Lang::Ja, "README.md").unwrap(),
                [A]
            );
        }
        // Failing example: another table comes after the history column.
        let old = format!("{units}\n[history.ja]\n\"README.md\" = [\n  \"{B}\",\n]\n");
        let after = format!("{old}\n[[unit]]\nname = \"x\"\n");
        let err = rewrite_history(&after, &rows).unwrap_err();
        assert!(err.contains("最後の表"), "{err}");
    }
}
