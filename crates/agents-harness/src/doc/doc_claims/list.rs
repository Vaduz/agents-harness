//! The text of the list: the counts, the identifiers that are not in the sources, the countable claims, and what to do
//! when the commit is stopped. It reads only the report that `collect` of the parent made (the form of `--json`).

use crate::delivery;
use crate::doc::common;
use crate::msg;
use crate::pyjson::value::Json;

fn int(report: &Json, key: &str) -> i64 {
    match report.get(key) {
        Some(Json::Int(number)) => *number,
        _ => 0,
    }
}

pub(super) fn rows<'a>(report: &'a Json, key: &str) -> &'a [Json] {
    match report.get(key) {
        Some(Json::Array(items)) => items,
        _ => &[],
    }
}

fn field(row: &Json, key: &str) -> String {
    match row.get(key) {
        Some(Json::Str(text)) => text.clone(),
        Some(Json::Int(number)) => number.to_string(),
        _ => String::new(),
    }
}

/// The note that `--json` writes to standard error: it only lists, and does not stop the commit.
pub(super) fn json_note() -> String {
    msg!(
        "claims.json_note",
        "--json は一覧を出力するだけで、失敗にしない（識別子でエラーにするには、オプションなしで実行する）"
    )
}

/// The first line of the list: the counts, and whether it was run in the form that stops.
pub(super) fn headline(report: &Json, gate: bool) -> String {
    msg!(
        "claims.headline",
        "{docs} docs, {tokens} identifier tokens・宣言済み {declared} 件（{hits} 回）・{mode}{delivered}{unreadable}",
        docs = int(report, "docs"),
        tokens = int(report, "tokens"),
        declared = rows(report, "declared").len(),
        hits = int(report, "declaredHits"),
        mode = if gate {
            msg!("claims.gate", "宣言の無い識別子はエラーにする")
        } else {
            msg!("claims.no_gate", "失敗にしない（--no-gate）")
        },
        delivered = delivery::tree::delivered_note(),
        unreadable = common::unreadable_note()
    )
}

/// A line of the list: where it is (`from:line`) and what is there (the `key` field of the row).
fn position_line(row: &Json, key: &str) -> String {
    format!("  {}:{}  {}", field(row, "from"), field(row, "line"), field(row, key))
}

/// One line for each named document that cannot be read, in the form of the findings of `harness docs`.
pub(super) fn unreadable_lines(unreadable: &[Json]) -> Vec<String> {
    unreadable
        .iter()
        .map(|row| {
            let name = match row {
                Json::Str(text) => text.as_str(),
                _ => "",
            };
            format!(
                "  {name}  [unreadable] {}",
                msg!("docs.unreadable", "ファイルを読み取れない")
            )
        })
        .collect()
}

/// The lines of the identifiers that are not in the sources: the heading, and one line for each.
pub(super) fn missing_lines(missing: &[Json]) -> Vec<String> {
    let head = msg!(
        "claims.missing_head",
        "# ソースに無い識別子 — {count} 件（`[docs.identifier_placeholders]` に理由つきで宣言したものは出さない）",
        count = missing.len()
    );
    std::iter::once(format!("\n{head}"))
        .chain(missing.iter().map(|row| position_line(row, "token")))
        .collect()
}

/// The lines of the countable claims: the heading, and one line for each. If `[docs] count_units` is empty, only the
/// heading that says so.
pub(super) fn claims_lines(report: &Json) -> Vec<String> {
    if rows(report, "countUnits").is_empty() {
        let head = msg!(
            "claims.no_units",
            "# 数えられる主張 — [docs] count_units が空なので出力しない"
        );
        return vec![format!("\n{head}")];
    }
    let claims = rows(report, "claims");
    let head = msg!(
        "claims.claims_head",
        "# 数えられる主張 — {count} 件（数は比較しない。読んで数え直す）",
        count = claims.len()
    );
    std::iter::once(format!("\n{head}"))
        .chain(claims.iter().map(|row| position_line(row, "text")))
        .collect()
}

/// Whether the commit is stopped: it is run in the form that stops (no `--no-gate`) and an identifier is not declared.
pub(super) fn blocks(gate: bool, missing: &[Json]) -> bool {
    gate && !missing.is_empty()
}

/// What to do when the commit is stopped (written to standard error).
pub(super) fn fix_text(count: usize) -> String {
    msg!(
        "claims.fix",
        "宣言の無い識別子が {count} 件ある。改名か廃止で残った名前なら文書を直し、残す理由があるなら .config/agent-harness.toml の [docs.identifier_placeholders] に理由つきで追加する（理由が空なら宣言と見なさない）",
        count = count
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(from: &str, line: i64, key: &str, text: &str) -> Json {
        Json::object(vec![
            ("from", Json::Str(from.to_string())),
            ("line", Json::Int(line)),
            (key, Json::Str(text.to_string())),
        ])
    }

    /// A line of the list is `from:line` and the field that is asked for.
    #[test]
    fn position_line_picks_the_asked_field() {
        let item = row("docs/a.md", 12, "token", "readPayload");
        assert_eq!(position_line(&item, "token"), "  docs/a.md:12  readPayload");
        assert_eq!(
            position_line(&item, "text"),
            "  docs/a.md:12  ",
            "a missing field is printed empty"
        );
    }

    /// The commit is stopped only when it is run in the form that stops and an identifier is not declared.
    #[test]
    fn blocks_only_with_gate_and_missing() {
        let missing = [row("a.md", 1, "token", "oldName")];
        assert!(
            blocks(true, &missing),
            "in blocking mode, there is an undeclared identifier"
        );
        assert!(!blocks(false, &missing), "does not block with --no-gate");
        assert!(
            !blocks(true, &[]),
            "does not block if there is no undeclared identifier"
        );
        assert!(!blocks(false, &[]), "does not block if there is neither");
    }

    /// The identifiers that are not in the sources: the heading, and one line for each.
    #[test]
    fn missing_lines_have_a_heading_and_a_line_each() {
        let none = missing_lines(&[]);
        assert_eq!(none.len(), 1, "prints the heading even with 0 entries: {none:?}");
        assert!(
            none[0].starts_with("\n#"),
            "puts 1 empty line before the heading: {none:?}"
        );
        let two = missing_lines(&[row("a.md", 1, "token", "oldName"), row("b.md", 7, "token", "goneKey")]);
        assert_eq!(two.len(), 3, "{two:?}");
        assert_eq!(two[1], "  a.md:1  oldName");
        assert_eq!(two[2], "  b.md:7  goneKey");
    }

    /// The countable claims: if the units are empty, only the heading that says so; otherwise the heading and one line
    /// for each.
    #[test]
    fn claims_lines_depend_on_the_units() {
        let report = |units: &[&str], claims: Vec<Json>| {
            Json::object(vec![
                (
                    "countUnits",
                    Json::strings(&units.iter().map(ToString::to_string).collect::<Vec<_>>()),
                ),
                ("claims", Json::Array(claims)),
            ])
        };
        let claims = vec![row("a.md", 3, "text", "見るのは 4 つ。")];
        let without_units = claims_lines(&report(&[], claims.clone()));
        assert_eq!(
            without_units.len(),
            1,
            "no claim line if the units are empty: {without_units:?}"
        );
        let with_units = claims_lines(&report(&["つ"], claims));
        assert_eq!(with_units.len(), 2, "{with_units:?}");
        assert_eq!(with_units[1], "  a.md:3  見るのは 4 つ。");
        let no_claims = claims_lines(&report(&["つ"], vec![]));
        assert_eq!(
            no_claims.len(),
            1,
            "prints the heading even with units and 0 claims: {no_claims:?}"
        );
    }
}
