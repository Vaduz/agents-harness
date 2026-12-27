//! Reading the output of `doctor --json` in the clones that check-derived and harness-only build: which items are a
//! defect, which `partial` items are expected, and the problem to report. The lines of the human-oriented summary change
//! with the display language, so only `--json` is read.

use super::closed_clone::tail;

/// The items that doctor may report as `partial` in the clones that these tools build: the closed mise of the clone has no
/// tool installed, so the declared tools (C31) and the linters (C32) are not installed there, which doctor reports as a
/// partly implemented item and the exit code 1. Any other `partial` item is a problem.
const EXPECTED_PARTIAL: [&str; 2] = ["C31", "C32"];

/// From the standard output of `doctor --json`, reads (id, how to fix) of the items that are a `defect` (or, for a row
/// without `state`, have a fail cell). Err if it cannot be read as a JSON array.
///
/// The lines of the human-oriented summary change with the display language, so they are not read. The keys and values
/// of `--json` do not change with the language.
pub(super) fn doctor_failures(stdout: &str) -> Result<Vec<(String, String)>, String> {
    let rows: serde_json::Value =
        serde_json::from_str(stdout).map_err(|err| format!("doctor --json の出力を JSON として読めない（{err}）"))?;
    let rows = rows.as_array().ok_or("doctor --json の出力が配列でない")?;
    Ok(rows
        .iter()
        .filter(|row| match row["state"].as_str() {
            Some(state) => state == "defect",
            None => ["configured", "installed", "invocation"]
                .iter()
                .any(|cell| row[*cell].as_str() == Some("fail")),
        })
        .map(|row| {
            (
                row["id"].as_str().unwrap_or("?").to_string(),
                row["remediation"].as_str().unwrap_or("").to_string(),
            )
        })
        .collect())
}

/// The ids of the items whose state is `partial` in the standard output of `doctor --json` (empty if it cannot be read).
fn doctor_partials(stdout: &str) -> Vec<String> {
    serde_json::from_str::<serde_json::Value>(stdout)
        .ok()
        .and_then(|rows| {
            rows.as_array().map(|rows| {
                rows.iter()
                    .filter(|row| row["state"].as_str() == Some("partial"))
                    .filter_map(|row| row["id"].as_str().map(str::to_string))
                    .collect()
            })
        })
        .unwrap_or_default()
}

/// From the exit code of `doctor --json` and the result of `doctor_failures`, builds the problem's (heading, body)
/// (None if there is none). The exit code 1 with no defect is accepted only when every `partial` item is one of
/// `EXPECTED_PARTIAL`. If it cannot be read, the tail of the output is attached.
pub(super) fn doctor_problem(
    code: i32,
    failures: &Result<Vec<(String, String)>, String>,
    out: &str,
    err: &str,
) -> Option<(String, String)> {
    let partials = doctor_partials(out);
    let only_expected_partials =
        !partials.is_empty() && partials.iter().all(|id| EXPECTED_PARTIAL.contains(&id.as_str()));
    let body = match failures {
        Ok(rows) if rows.is_empty() && code == 0 => return None,
        Ok(rows) if rows.is_empty() && code == 1 && only_expected_partials => return None,
        Ok(rows) if !rows.is_empty() => rows
            .iter()
            .map(|(id, fix)| format!("defect {id}  {fix}"))
            .collect::<Vec<_>>()
            .join("\n"),
        Ok(_) => tail(&format!("{out}{err}"), 2000),
        Err(why) => format!("{why}\n{}", tail(&format!("{out}{err}"), 2000)),
    };
    Some((
        format!("doctor（終了コード {code}・defect {}）", failure_count(failures)),
        body,
    ))
}

/// The number of defect items ("unknown" if it cannot be read).
pub(super) fn failure_count(failures: &Result<Vec<(String, String)>, String>) -> String {
    failures
        .as_ref()
        .map_or_else(|_| "不明".to_string(), |rows| rows.len().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doctor_json(rows: &[(&str, &str)]) -> String {
        let items: Vec<String> = rows
            .iter()
            .map(|(id, state)| format!(r#"{{"id": "{id}", "state": "{state}", "remediation": "直す"}}"#))
            .collect();
        format!("[{}]", items.join(","))
    }

    // Passing example: exit code 0 with no defect is no problem, and exit code 1 is accepted when the only partial items
    // are the tools that the closed mise of the clone does not have (C31, C32). Failing examples: a defect, an exit code of 1
    // from a partial item that is not expected, an exit code of 1 with no partial item at all, and an unreadable output.
    #[test]
    fn doctor_problem_accepts_only_the_expected_partial_items() {
        let judge = |code: i32, out: &str| doctor_problem(code, &doctor_failures(out), out, "");
        let clean = doctor_json(&[("C05", "implemented"), ("C13", "missing"), ("T13", "skipped")]);
        assert_eq!(judge(0, &clean), None);
        let tools = doctor_json(&[("C05", "implemented"), ("C31", "partial"), ("C32", "partial")]);
        assert_eq!(judge(1, &tools), None);
        let defect = doctor_json(&[("C05", "defect"), ("C31", "partial")]);
        let (head, body) = judge(1, &defect).expect("a defect is a problem");
        assert!(head.contains("defect 1"), "{head}");
        assert!(body.contains("defect C05"), "{body}");
        let unexpected = doctor_json(&[("C08", "partial"), ("C31", "partial")]);
        assert!(judge(1, &unexpected).is_some());
        assert!(judge(1, &clean).is_some());
        assert!(judge(2, &tools).is_some());
        assert!(judge(0, "not json").is_some());
    }
}
