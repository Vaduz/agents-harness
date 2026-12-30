//! Reading the example of `[git.pre_commit] steps` in the harness document (docs/harness/overview.md): the toml code block, the steps in it, and the comment line
//! that launches the typecheck stage. Nothing is run here; `node` runs what is read.

use std::path::Path;

use crate::pyjson::value::Json;

/// The document of the harness' description that the template places (it holds the example of `[git.pre_commit] steps`).
const HARNESS_DOC: &str = "docs/harness/overview.md";

/// What is added after the Node preparation and after adding one's own `.ts` (comment lines in the steps example of the
/// harness document).
pub(super) const LINT: &str = "lint";
pub(super) const TYPECHECK: &str = "typecheck";

/// The toml code block in the harness document that contains `[git.pre_commit]`. Returns Ok(body) or Err(the reason it could not
/// be read).
fn readme_block(repo: &Path) -> Result<String, String> {
    let path = repo.join(HARNESS_DOC);
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Err(format!("{HARNESS_DOC} が無い（例を読むファイルが無い）"));
    };
    let block = regex::Regex::new(r"(?s)```toml\n(.*?)```").expect("regex");
    let blocks: Vec<String> = block
        .captures_iter(&text)
        .map(|found| found[1].to_string())
        .filter(|body| body.contains("[git.pre_commit]"))
        .collect();
    if blocks.len() != 1 {
        return Err(format!(
            "{HARNESS_DOC} の [git.pre_commit] を含む toml のコードブロックが {} 個（1 個でない）",
            blocks.len()
        ));
    }
    Ok(blocks.into_iter().next().expect("1 block"))
}

/// The example of `[git.pre_commit] steps` in the harness document. If it cannot be read, returns the reason instead of silently
/// skipping.
pub(super) fn readme_steps(repo: &Path) -> Result<Vec<toml::Table>, String> {
    let block = readme_block(repo)?;
    let parsed: toml::Table = block.parse().map_err(|err: toml::de::Error| {
        format!(
            "{HARNESS_DOC} の例が TOML として読めない: {}",
            crate::reasons::toml_error(&err, &block)
        )
    })?;
    let steps: Vec<toml::Table> = parsed
        .get("git")
        .and_then(|git| git.get("pre_commit"))
        .and_then(|pre| pre.get("steps"))
        .and_then(toml::Value::as_array)
        .map_or_default(|items| items.iter().filter_map(|item| item.as_table().cloned()).collect());
    if steps.is_empty() {
        return Err(format!("{HARNESS_DOC} の例に steps が 1 つも無い"));
    }
    Ok(steps)
}

/// In the example of the harness document, the step of the comment line that launches the fragment's `script` (with the comment
/// removed).
pub(super) fn later_step(repo: &Path, script: &str) -> Result<toml::Table, String> {
    let block = readme_block(repo)?;
    let commented = regex::Regex::new(r"^\s*#\s*(\{.*\})\s*,?\s*$").expect("regex");
    let runs = regex::Regex::new(&format!(r"\brun {}\b", regex::escape(script))).expect("regex");
    let lines: Vec<String> = block
        .lines()
        .filter_map(|line| commented.captures(line).map(|found| found[1].to_string()))
        .filter(|row| runs.is_match(row))
        .collect();
    if lines.len() != 1 {
        return Err(format!(
            "{HARNESS_DOC} の例に、{script} を起動するコメントの行が {} 個（1 個でない）",
            lines.len()
        ));
    }
    let text = format!("step = {}\n", lines[0]);
    let parsed: toml::Table = text.parse().map_err(|err: toml::de::Error| {
        format!(
            "{HARNESS_DOC} の例の {script} を起動するコメントの行が TOML として読めない: {}",
            crate::reasons::toml_error(&err, &text)
        )
    })?;
    let step = parsed
        .get("step")
        .and_then(toml::Value::as_table)
        .cloned()
        .unwrap_or_default();
    let filled = |key: &str| {
        step.get(key)
            .is_some_and(|value| value.as_str().is_none_or(|text| !text.is_empty()))
    };
    if !filled("id") || !filled("cmd") {
        return Err(format!(
            "{HARNESS_DOC} の例の {script} を起動するコメントの行に id か cmd が無い: {}",
            lines[0]
        ));
    }
    Ok(step)
}

/// Turns one step into a TOML inline table (a string's JSON notation is the same as TOML's basic string).
pub(super) fn toml_inline(step: &toml::Table) -> String {
    let parts: Vec<String> = step
        .iter()
        .map(|(key, value)| match value {
            toml::Value::Boolean(flag) => format!("{key} = {flag}"),
            toml::Value::Integer(number) => format!("{key} = {number}"),
            toml::Value::Float(number) => format!("{key} = {number}"),
            toml::Value::String(text) => {
                format!(
                    "{key} = {}",
                    crate::pyjson::dump::dumps_with(&Json::str(text), None, false)
                )
            }
            other => format!(
                "{key} = {}",
                crate::pyjson::dump::dumps_with(&Json::str(&other.to_string()), None, false)
            ),
        })
        .collect();
    format!("{{ {} }}", parts.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::delivery::template_ledger;
    use crate::i18n::Lang;
    use std::fmt::Write as _;
    use std::path::PathBuf;

    const STEPS_TOML: &str = "[git.pre_commit]\nsteps = [\n  { id = \"docs\", cmd = \".agents/harness/bin/bootstrap docs\", lane = \"static\", docs_only = true },\n  # コメントの行は例に入らない。\n  { id = \"lint\", cmd = \"bun run lint\", lane = \"static\" },\n]\n";

    const LATER_TYPES: &str = "  # { id = \"types\",  cmd = \"bun run typecheck\", lane = \"static\" },\n";

    const LATER_UNIT: &str = "  # { id = \"unit\", cmd = \"bun test ./src\", lane = \"heavy\" },\n";

    fn readme(blocks: &[&str]) -> String {
        let mut out = "# 見出し\n\n".to_string();
        for block in blocks {
            let _ = write!(out, "```toml\n{block}```\n\n");
        }
        out
    }

    /// Adds a comment line before the closing bracket of the example's steps.
    fn steps_with(extra: &str) -> String {
        let at = STEPS_TOML.rfind("]\n").expect("closing bracket");
        format!("{}{extra}{}", &STEPS_TOML[..at], &STEPS_TOML[at..])
    }

    fn repo_with(body: Option<&str>) -> PathBuf {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "agents-harness-check-derived-test-{}-{}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        if let Some(body) = body {
            let path = dir.join(HARNESS_DOC);
            std::fs::create_dir_all(path.parent().expect("parent")).unwrap();
            std::fs::write(path, body).unwrap();
        }
        dir
    }

    fn ids(steps: &[toml::Table]) -> Vec<String> {
        steps
            .iter()
            .map(|step| step["id"].as_str().unwrap_or("").to_string())
            .collect()
    }

    /// (the step id when it could be read (None means it could not be read), the contents of the document (None means not
    /// placing it), a description).
    type ReadmeCase<'a> = (Option<Vec<&'a str>>, Option<String>, &'a str);

    // Decision table of `readme_steps()`.
    #[test]
    fn readme_steps_cases() {
        let cases: Vec<ReadmeCase> = vec![
            (
                Some(vec!["docs", "lint"]),
                Some(readme(&[STEPS_TOML])),
                "readable if there is exactly one example (comment lines are not included)",
            ),
            (
                Some(vec!["docs", "lint"]),
                Some(readme(&["[node]\nrunner = \"bun\"\n", STEPS_TOML])),
                "a toml block without [git.pre_commit] is not counted",
            ),
            (None, None, "unreadable without the harness description document"),
            (
                None,
                Some(readme(&["[node]\nrunner = \"bun\"\n"])),
                "unreadable without a block that contains [git.pre_commit]",
            ),
            (
                None,
                Some(readme(&[STEPS_TOML, STEPS_TOML])),
                "unreadable with two blocks that contain [git.pre_commit]",
            ),
            (
                None,
                Some(readme(&["[git.pre_commit]\nsteps = [ { id = \n"])),
                "unreadable if it cannot be read as TOML",
            ),
            (
                None,
                Some(readme(&["[git.pre_commit]\nsteps = []\n"])),
                "unreadable without any step",
            ),
        ];
        for (expected, body, label) in cases {
            let repo = repo_with(body.as_deref());
            let got = readme_steps(&repo).ok().map(|steps| ids(&steps));
            let _ = std::fs::remove_dir_all(&repo);
            let want = expected.map(|ids| ids.iter().map(std::string::ToString::to_string).collect::<Vec<_>>());
            assert_eq!(got, want, "{label}");
        }
    }

    // Decision table of `later_step()` (the id of the comment line that launches typecheck. None means it could not
    // be read).
    #[test]
    fn later_step_cases() {
        let cases: Vec<(Option<&str>, String, &str)> = vec![
            (
                Some("types"),
                readme(&[&steps_with(&format!("{LATER_TYPES}{LATER_UNIT}"))]),
                "readable with one comment line that starts typecheck",
            ),
            (
                None,
                readme(&[&steps_with(LATER_UNIT)]),
                "unreadable without a comment line that starts typecheck (the unit line is not selected)",
            ),
            (
                None,
                readme(&[&steps_with(
                    "  # { id = \"types\", cmd = \"bun run typecheck\", lane = }\n",
                )]),
                "unreadable if the comment line that starts typecheck cannot be read as TOML",
            ),
            (
                Some("types"),
                readme(&[&steps_with(&format!(
                    "{LATER_UNIT}{LATER_TYPES}  # 型検査は bun run typecheck で回す。\n"
                ))]),
                "lines that start other scripts and comment lines not in the form of a step are not selected",
            ),
            (
                None,
                readme(&[&steps_with("  # { cmd = \"bun run typecheck\", lane = \"static\" },\n")]),
                "unreadable without an id",
            ),
        ];
        let lint = readme(&[&steps_with(&format!(
            "  # {{ id = \"lint\", cmd = \"bun run lint\", lane = \"static\" }},\n{LATER_TYPES}"
        ))]);
        for (body, expected, label) in [
            (lint, Some("lint"), "the comment line that starts lint is selected"),
            (
                readme(&[&steps_with(LATER_TYPES)]),
                None,
                "unreadable without a comment line that starts lint",
            ),
        ] {
            let repo = repo_with(Some(&body));
            let got = later_step(&repo, LINT)
                .ok()
                .map(|step| step["id"].as_str().unwrap_or("").to_string());
            let _ = std::fs::remove_dir_all(&repo);
            assert_eq!(got.as_deref(), expected, "{label}");
        }
        for (expected, body, label) in cases {
            let repo = repo_with(Some(&body));
            let got = later_step(&repo, TYPECHECK)
                .ok()
                .map(|step| step["id"].as_str().unwrap_or("").to_string());
            let _ = std::fs::remove_dir_all(&repo);
            assert_eq!(got.as_deref(), expected, "{label}");
        }
    }

    // Reading the restored lines as TOML gives the same as the original (including quotes, backslashes, booleans,
    // and numbers).
    #[test]
    fn toml_inline_round_trips() {
        let mut step = toml::Table::new();
        step.insert("id".to_string(), toml::Value::String("q".to_string()));
        step.insert("cmd".to_string(), toml::Value::String("echo \"a\\b\" 'c'".to_string()));
        step.insert("lane".to_string(), toml::Value::String("x".to_string()));
        step.insert("docs_only".to_string(), toml::Value::Boolean(true));
        step.insert("timeout".to_string(), toml::Value::Integer(30));
        let line = toml_inline(&step);
        let parsed: toml::Table = format!("steps = [{line}]\n").parse().expect("readable as TOML");
        assert_eq!(parsed["steps"][0].as_table(), Some(&step), "{line}");
    }

    // Reading the bundled seed of the harness document for each language, every language yields the example steps and the typecheck
    // stage, and the step tables (id, cmd, lane and so on) have the same order as the original's language. If the en
    // document example drifts from ja, it fails here without running bun.
    #[test]
    fn readme_seeds_give_the_same_steps_in_each_language() {
        let seeds: Vec<(Lang, &str)> = crate::data::files()
            .into_iter()
            .filter_map(|(path, bytes)| {
                let (lang, rel) = template_ledger::stored_lang_path(&path)?;
                (rel == HARNESS_DOC)
                    .then_some(lang)
                    .zip(std::str::from_utf8(bytes).ok())
            })
            .collect();
        let mut found: Vec<&str> = seeds.iter().map(|(lang, _)| lang.code()).collect();
        found.sort_unstable();
        let mut want: Vec<&str> = Lang::ALL.iter().map(|lang| lang.code()).collect();
        want.sort_unstable();
        assert_eq!(
            found, want,
            "there is not exactly one seed of the harness description document per language"
        );
        let read = |text: &str| {
            let repo = repo_with(Some(text));
            let got = readme_steps(&repo).and_then(|steps| {
                let later = [LINT, TYPECHECK]
                    .iter()
                    .map(|script| later_step(&repo, script))
                    .collect::<Result<Vec<_>, _>>()?;
                Ok::<_, String>((steps, later))
            });
            let _ = std::fs::remove_dir_all(&repo);
            got
        };
        let original = seeds
            .iter()
            .find(|(lang, _)| *lang == template_ledger::ORIGINAL)
            .map(|(_, text)| read(text).expect("cannot read the example in the original document"))
            .expect("the seed of the original document");
        for (lang, text) in &seeds {
            let got = read(text).unwrap_or_else(|why| panic!("{}: {why}", lang.code()));
            assert_eq!(
                got,
                original,
                "{}: the steps of the document example differ from the original",
                lang.code()
            );
        }
    }
}
