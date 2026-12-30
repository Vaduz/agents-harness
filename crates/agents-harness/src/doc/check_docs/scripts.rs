//! Script names in procedure documents: whether the run commands that a document lists exist in `scripts` of
//! `package.json` (inside the language guard).

use std::collections::BTreeSet;
use std::fs;
use std::sync::LazyLock;

use regex::Regex;

use super::{Problem, problem};
use crate::config::value::Value;
use crate::doc::{common, exemptions};
use crate::strings::json_strings_only;
use crate::{languages, msg};

/// A run command written in inline code. Takes the name with Python's `\w` (letters, digits, `_`).
static RUN_SCRIPT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"`(?:bun|npm|pnpm|yarn) run ([\p{L}\p{N}_:-]+)").unwrap());

/// Whether the run command names that a procedure document lists exist in `scripts` of `package.json` (inside the
/// language guard).
pub fn check_npm_scripts(targets: &[String], values: &[(String, Value)]) -> Vec<Problem> {
    let root = common::root();
    if !languages::node::enabled("node", root).is_ok_and(|(on, _)| on) {
        return Vec::new();
    }
    let Some(manifest) = fs::read_to_string(root.join("package.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
    else {
        return Vec::new();
    };
    let scripts: BTreeSet<String> = match manifest.get("scripts") {
        Some(serde_json::Value::Object(map)) => map.keys().cloned().collect(),
        other => json_strings_only(other).into_iter().collect(),
    };
    let allowed = exemptions::pairs(values, "SCRIPT_PLACEHOLDERS");
    let mut problems = Vec::new();
    for rel in targets {
        let Some(body) = common::read_text(&root.join(rel)) else {
            continue;
        };
        for (index, line) in body.split('\n').enumerate() {
            for found in RUN_SCRIPT.captures_iter(line) {
                let name = &found[1];
                if scripts.contains(name) {
                    continue;
                }
                if allowed.iter().any(|(file, script)| file == rel && script == name) {
                    continue;
                }
                problems.push(problem(
                    rel,
                    index + 1,
                    name,
                    "missing-script",
                    &msg!(
                        "docs.missing_script",
                        "package.json の scripts に `{name}` が無い",
                        name = name
                    ),
                ));
            }
        }
    }
    problems
}
