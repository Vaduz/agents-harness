//! One measured fact, and the JSON that the measurers hand to the check.
//!
//! Every measurer, whatever the language, hands over its result in this one form, so that the judgment and the output do
//! not depend on how a language is measured. A measurer that runs another program (the TypeScript checker) prints the
//! JSON, and `parse` reads it: one array whose elements are `{"path", "kind", "name", "line", "value"}`.
//!
//! - `path`: relative to the repository root, with `/`.
//! - `kind`: `file_lines`, `function_lines` or `arguments`.
//! - `name`: the name of the function. Empty for a file.
//! - `line`: the line of the function's declaration, counted from 1. 1 for a file.
//! - `value`: the lines of the file or the function, or the number of arguments.
//!
//! A measurer gives one `file_lines` for **every** file it counts (not only those over the limit; the check needs the
//! size of a file under the limit to find an exemption row that is no longer needed), and none for a file it does not
//! count (a file that only holds tests). It may give only the `function_lines` and `arguments` that are over the limit
//! it was given. The check applies the limits again, so giving more does no harm.

use serde_json::Value;

use crate::msg;

/// What a finding measures.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    FileLines,
    FunctionLines,
    Arguments,
}

impl Kind {
    /// The name in the JSON.
    fn name(self) -> &'static str {
        match self {
            Kind::FileLines => "file_lines",
            Kind::FunctionLines => "function_lines",
            Kind::Arguments => "arguments",
        }
    }

    fn from_name(name: &str) -> Option<Kind> {
        [Kind::FileLines, Kind::FunctionLines, Kind::Arguments]
            .into_iter()
            .find(|kind| kind.name() == name)
    }
}

/// One measured fact.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub path: String,
    pub kind: Kind,
    pub name: String,
    pub line: usize,
    pub value: usize,
}

impl Finding {
    /// The size of a counted file.
    pub fn file(path: &str, lines: usize) -> Finding {
        Finding {
            path: path.to_string(),
            kind: Kind::FileLines,
            name: String::new(),
            line: 1,
            value: lines,
        }
    }
}

fn field<'a>(row: &'a Value, key: &str, index: usize) -> Result<&'a Value, String> {
    row.get(key).ok_or_else(|| {
        msg!(
            "size.finding.missing_key",
            "{index} 番目の要素に \"{key}\" が無い",
            index = index + 1,
            key = key
        )
    })
}

fn number(row: &Value, key: &str, index: usize) -> Result<usize, String> {
    field(row, key, index)?
        .as_u64()
        .and_then(|number| usize::try_from(number).ok())
        .ok_or_else(|| {
            msg!(
                "size.finding.not_number",
                "{index} 番目の要素の \"{key}\" が 0 以上の整数でない",
                index = index + 1,
                key = key
            )
        })
}

fn text(row: &Value, key: &str, index: usize) -> Result<String, String> {
    field(row, key, index)?.as_str().map(str::to_string).ok_or_else(|| {
        msg!(
            "size.finding.not_text",
            "{index} 番目の要素の \"{key}\" が文字列でない",
            index = index + 1,
            key = key
        )
    })
}

/// Reads the JSON array that a measurer prints. Err carries the reason, with the position of the element.
pub fn parse(json: &str) -> Result<Vec<Finding>, String> {
    let value: Value = serde_json::from_str(json).map_err(|why| {
        msg!(
            "size.finding.not_json",
            "JSON として読めない: {why}",
            why = crate::reasons::json_error(json, &why)
        )
    })?;
    let Value::Array(rows) = value else {
        return Err(msg!("size.finding.not_array", "JSON が配列でない"));
    };
    rows.iter()
        .enumerate()
        .map(|(index, row)| {
            let kind_name = text(row, "kind", index)?;
            let kind = Kind::from_name(&kind_name).ok_or_else(|| {
                msg!(
                    "size.finding.unknown_kind",
                    "{index} 番目の要素の kind \"{kind}\" を知らない",
                    index = index + 1,
                    kind = kind_name
                )
            })?;
            Ok(Finding {
                path: text(row, "path", index)?,
                kind,
                name: text(row, "name", index)?,
                line: number(row, "line", index)?,
                value: number(row, "value", index)?,
            })
        })
        .collect()
}

/// The JSON array of findings, in the form `parse` reads (for the tests of the form).
#[cfg(test)]
pub fn to_json(findings: &[Finding]) -> String {
    let rows: Vec<Value> = findings
        .iter()
        .map(|finding| {
            serde_json::json!({
                "path": finding.path,
                "kind": finding.kind.name(),
                "name": finding.name,
                "line": finding.line,
                "value": finding.value,
            })
        })
        .collect();
    Value::Array(rows).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Passing example: the JSON a measurer prints is read as it is written. Failing example: the same JSON with a
    /// kind, a missing key or a negative number is refused with the position of the element.
    #[test]
    fn reads_what_a_measurer_prints_and_refuses_the_rest() {
        let text = r#"[{"path":"a/b.ts","kind":"function_lines","name":"f","line":12,"value":130},
                       {"path":"a/b.ts","kind":"file_lines","name":"","line":1,"value":410}]"#;
        let found = parse(text).expect("parsed");
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].kind, Kind::FunctionLines);
        assert_eq!((found[0].name.as_str(), found[0].line, found[0].value), ("f", 12, 130));
        assert_eq!(found[1], Finding::file("a/b.ts", 410));
        assert_eq!(parse("[]"), Ok(Vec::new()));
        for bad in [
            r#"{"path":"a"}"#,
            r#"[{"path":"a","kind":"width","name":"","line":1,"value":1}]"#,
            r#"[{"path":"a","kind":"arguments","name":"","line":1}]"#,
            r#"[{"path":"a","kind":"arguments","name":"","line":1,"value":-3}]"#,
            r#"[{"path":1,"kind":"arguments","name":"","line":1,"value":3}]"#,
            "not json",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        assert!(parse(r#"[{"kind":"arguments"}]"#).unwrap_err().contains('1'));
    }

    /// The form `to_json` writes is the form `parse` reads.
    #[test]
    fn writes_the_form_it_reads() {
        let findings = vec![
            Finding::file("src/x.rs", 301),
            Finding {
                path: "src/x.rs".to_string(),
                kind: Kind::Arguments,
                name: "run".to_string(),
                line: 7,
                value: 9,
            },
        ];
        assert_eq!(parse(&to_json(&findings)), Ok(findings));
    }
}
