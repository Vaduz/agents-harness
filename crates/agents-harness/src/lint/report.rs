//! What `harness lint` prints: the text of a run, the JSON of a run, the JSON and the text for a count above the limit, and the
//! exit code.

use super::launch::Row;
use crate::languages;
use crate::msg;
use crate::pyjson::{self, value::Json};

fn row_json(row: &Row) -> Json {
    Json::object(vec![
        ("name", Json::str(row.name)),
        ("files", Json::Int(row.files as i64)),
        ("source", Json::str(row.source)),
        ("ok", Json::Bool(row.exit == 0)),
        ("exit", Json::Int(i64::from(row.exit))),
        ("output", Json::str(&row.output)),
        ("linkedMissing", Json::strings(&row.linked_missing)),
    ])
}

fn pretty(value: &Json) -> String {
    pyjson::dump::dumps_with(value, Some(2), false)
}

fn print_text(rows: &[Row], missing: &[&'static str], over_limit: usize, unreadable: usize) {
    if over_limit > 0 {
        println!(
            "{}",
            msg!(
                "lint.over_limit",
                "linter に渡すファイルが {count} 件で --max-files を超えたので、実行していない。手動で harness lint を実行する",
                count = over_limit
            )
        );
        return;
    }
    for row in rows {
        let mark = if row.exit == 0 { "✓" } else { "✗" };
        println!(
            "{mark} {}",
            msg!(
                "lint.ran",
                "{name} {count} 件（{source}）",
                name = row.name,
                count = row.files,
                source = row.source
            )
        );
    }
    for row in rows {
        for tool in &row.linked_missing {
            println!(
                "— {}",
                msg!(
                    "lint.linked_missing",
                    "{name} の {tool} 連携は、ツールが無いので実行していない。インストールする: {install}",
                    name = row.name,
                    tool = tool,
                    install = languages::tools::install_hint(std::slice::from_ref(tool))
                )
            );
        }
    }
    for name in missing {
        let targets = languages::tools::install_targets(&[name.to_string()]);
        println!(
            "— {}",
            msg!(
                "lint.tool_missing",
                "{name} は、ツールが無いので実行していない。インストールする: {install}",
                name = name,
                install = languages::tools::install_hint(&targets)
            )
        );
    }
    if unreadable > 0 {
        println!(
            "— {}",
            msg!(
                "lint.unreadable_names",
                "名前が UTF-8 でないファイル {count} 件は、lint の対象にしていない（git ls-files -z で確認する）",
                count = unreadable
            )
        );
    }
    if rows.is_empty() && missing.is_empty() {
        println!(
            "{}",
            msg!(
                "lint.nothing",
                "実行する linter が無い（対象の拡張子の追跡ファイルが無いか、設定で無効にしている）"
            )
        );
    }
    for row in rows {
        if row.exit != 0 && !row.output.is_empty() {
            println!("\n--- {} ---\n{}", row.name, row.output);
        }
    }
}

/// The JSON body printed when the count `total` is above the limit: nothing was run, and `overLimit` holds the count.
fn over_limit_body(total: usize) -> Json {
    Json::object(vec![
        ("ran", Json::Array(Vec::new())),
        ("missing", Json::Array(Vec::new())),
        ("skipped", Json::Array(Vec::new())),
        ("install", Json::str("")),
        ("overLimit", Json::Int(total as i64)),
    ])
}

/// Prints that the run was skipped because `total` is above the limit (JSON or text).
pub(super) fn print_over_limit(as_json: bool, total: usize) {
    if as_json {
        println!("{}", pretty(&over_limit_body(total)));
    } else {
        print_text(&[], &[], total, 0);
    }
}

/// The integrations that could not be resolved, one entry per (linter, tool), with the install command.
/// The command is included too, so the caller (the Stop hook) does not have to rebuild the guidance text.
fn skipped_entries(rows: &[Row]) -> Vec<Json> {
    rows.iter()
        .flat_map(|row| {
            row.linked_missing.iter().map(move |tool| {
                Json::object(vec![
                    ("linter", Json::str(row.name)),
                    ("tool", Json::str(tool)),
                    (
                        "install",
                        Json::str(&languages::tools::install_hint(std::slice::from_ref(tool))),
                    ),
                ])
            })
        })
        .collect()
}

/// The JSON body of a finished run. `unreadableNames` is present only when there are names that were left out.
fn result_body(rows: &[Row], missing: &[&'static str], unreadable: usize) -> Json {
    let missing_names: Vec<String> = missing.iter().map(std::string::ToString::to_string).collect();
    let mut body = vec![
        ("ran", Json::Array(rows.iter().map(row_json).collect())),
        ("missing", Json::strings(&missing_names)),
        ("skipped", Json::Array(skipped_entries(rows))),
        (
            "install",
            Json::str(&languages::tools::install_hint(&languages::tools::install_targets(
                &missing_names,
            ))),
        ),
        ("overLimit", Json::Int(0)),
    ];
    if unreadable > 0 {
        body.push(("unreadableNames", Json::Int(unreadable as i64)));
    }
    Json::object(body)
}

/// Prints the result of a run (JSON or text).
pub(super) fn print_result(as_json: bool, rows: &[Row], missing: &[&'static str], unreadable: usize) {
    if as_json {
        println!("{}", pretty(&result_body(rows, missing, unreadable)));
    } else {
        print_text(rows, missing, 0, unreadable);
    }
}

/// 1 if any linter reported a finding, otherwise 0.
pub(super) fn exit_code(rows: &[Row]) -> i32 {
    i32::from(rows.iter().any(|row| row.exit != 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(name: &'static str, exit: i32, linked_missing: &[&str]) -> Row {
        Row {
            name,
            files: 1,
            source: "mise",
            exit,
            output: String::new(),
            linked_missing: linked_missing.iter().map(std::string::ToString::to_string).collect(),
        }
    }

    // The over-limit JSON body runs nothing and carries the count; a finished run carries 0 there.
    #[test]
    fn over_limit_body_carries_the_count_and_nothing_ran() {
        let body = over_limit_body(7);
        assert_eq!(body.get("overLimit"), Some(&Json::Int(7)));
        assert_eq!(body.get("ran"), Some(&Json::Array(Vec::new())));
        assert_eq!(body.get("install"), Some(&Json::str("")));
        assert_eq!(result_body(&[], &[], 0).get("overLimit"), Some(&Json::Int(0)));
    }

    // `unreadableNames` is present only when names were left out.
    #[test]
    fn result_body_has_unreadable_names_only_when_some_were_left_out() {
        assert_eq!(result_body(&[], &[], 2).get("unreadableNames"), Some(&Json::Int(2)));
        assert_eq!(result_body(&[], &[], 0).get("unreadableNames"), None);
    }

    // One entry per (linter, tool) in `skipped`; a linter with nothing unresolved adds none.
    #[test]
    fn skipped_entries_has_one_entry_per_unresolved_tool() {
        let rows = vec![row("a", 0, &["t1", "t2"]), row("b", 0, &[]), row("c", 0, &["t3"])];
        let entries = skipped_entries(&rows);
        let pairs: Vec<(String, String)> = entries
            .iter()
            .map(|entry| {
                let text = |key: &str| entry.get(key).and_then(Json::as_str).unwrap_or("").to_string();
                (text("linter"), text("tool"))
            })
            .collect();
        let expected = [("a", "t1"), ("a", "t2"), ("c", "t3")];
        assert_eq!(
            pairs,
            expected
                .iter()
                .map(|(linter, tool)| (linter.to_string(), tool.to_string()))
                .collect::<Vec<_>>()
        );
        assert!(skipped_entries(&[row("b", 0, &[])]).is_empty());
    }

    // 1 when any linter reported a finding; 0 when none did, and 0 when nothing was run.
    #[test]
    fn exit_code_is_1_only_when_a_linter_reported_a_finding() {
        assert_eq!(exit_code(&[row("a", 0, &[]), row("b", 2, &[])]), 1);
        assert_eq!(exit_code(&[row("a", 0, &[]), row("b", 0, &[])]), 0);
        assert_eq!(exit_code(&[]), 0);
    }
}
