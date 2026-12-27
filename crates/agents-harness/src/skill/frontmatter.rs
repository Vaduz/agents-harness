//! Checks that a skill's frontmatter (`name` / `description`) is in a form the host can read.
//!
//! The host reads the `description` of every SKILL.md at startup, so the table of contents does not hold a list of skills (→
//! src/agents_harness/skills/_template/SKILL.md#frontmatter-の規則). If an unquoted value contains ` #`, YAML treats the rest as a comment and cuts it
//! off while the body stays intact, so nobody notices without passing it through a parser. The decision is closed in a pure function (`lint_skill_frontmatter`),
//! and the decision table is held by the unit tests below. C03 of doctor calls `run()`.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::Regex;

use crate::msg;

/// The source of this checker (the checker in the evidence of doctor's C03).
pub const SOURCE: &str = file!();

/// Indicators in which only the first character is significant.
const INDICATORS: &str = "[]{}&*!|>%@`,";

fn frontmatter_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?s)\A---\r?\n(.*?)\r?\n---\r?\n").expect("regex"))
}

fn field_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^(name|description):[ \t]*(.*)$").expect("regex"))
}

/// Reads only the one-line scalars of the frontmatter (values are kept raw = quotes are not removed). If the same key appears twice, the earlier one is taken.
fn read_fields(raw: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for line in raw.split('\n') {
        let Some(found) = field_re().captures(line.trim_end_matches('\r')) else {
            continue;
        };
        if !out.iter().any(|(key, _)| *key == found[1]) {
            out.push((found[1].to_string(), found[2].trim().to_string()));
        }
    }
    out
}

fn is_quoted(value: &str) -> bool {
    (value.starts_with('"') && value.ends_with('"')) || (value.starts_with('\'') && value.ends_with('\''))
}

fn empty_description() -> String {
    msg!("skill.empty_description", "`description` が空")
}

fn lint_description(value: Option<&str>) -> Vec<String> {
    let Some(value) = value else {
        return vec![msg!("skill.no_description", "`description` が無い")];
    };
    if value.is_empty() {
        return vec![empty_description()];
    }
    if is_quoted(value) {
        return if value.chars().count() <= 2 {
            vec![empty_description()]
        } else {
            Vec::new()
        };
    }
    let mut problems = Vec::new();
    if value.contains(" #") {
        problems.push(msg!(
            "skill.quote_comment",
            "`description` をクォートする: ` #` 以降がコメント扱いで切られる"
        ));
    }
    if value.contains(": ") {
        problems.push(msg!(
            "skill.quote_mapping",
            "`description` をクォートする: `: ` が mapping と解釈されうる"
        ));
    }
    if let Some(first) = value.chars().next().filter(|first| INDICATORS.contains(*first)) {
        problems.push(msg!(
            "skill.quote_indicator",
            "`description` をクォートする: 先頭の `{first}` が YAML の指示子になる",
            first = first
        ));
    }
    problems
}

/// The problems for one file (one human-readable line each). Empty means no problem.
fn lint_skill_frontmatter(dir_name: &str, text: &str) -> Vec<String> {
    let Some(found) = frontmatter_re().captures(text) else {
        return vec![msg!(
            "skill.no_frontmatter",
            "frontmatter (`---` で囲んだ先頭ブロック) が無い"
        )];
    };
    let fields = read_fields(&found[1]);
    let field = |key: &str| {
        fields
            .iter()
            .find(|(known, _)| known == key)
            .map(|(_, value)| value.as_str())
    };
    let mut problems = Vec::new();
    match field("name") {
        None => problems.push(msg!("skill.no_name", "`name` が無い")),
        Some(name) if name != dir_name => problems.push(msg!(
            "skill.name_mismatch",
            "`name` ({name}) がディレクトリ名と違う",
            name = name
        )),
        Some(_) => {}
    }
    problems.extend(lint_description(field("description")));
    problems
}

/// The SKILL.md files to check (with no arguments, `<root>/.agents/skills/*/SKILL.md` in path order).
pub fn skill_files(root: &Path, args: &[String]) -> Vec<PathBuf> {
    if !args.is_empty() {
        return args.iter().map(PathBuf::from).collect();
    }
    let Ok(entries) = std::fs::read_dir(root.join(".agents/skills")) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path().join("SKILL.md"))
        .filter(|path| path.is_file())
        .collect();
    files.sort();
    files
}

/// Runs the check and returns (exit code, stdout) (if there are problems, one line each, and 1).
pub fn run(root: &Path, args: &[String]) -> (i32, String) {
    let files = skill_files(root, args);
    if files.is_empty() {
        return (0, format!("{}\n", msg!("skill.none", "SKILL.md が見つかりません")));
    }
    let mut failures = Vec::new();
    for path in &files {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(err) => {
                failures.push(msg!(
                    "skill.unreadable",
                    "{path}: 読めない ({why})",
                    path = path.display(),
                    why = crate::reasons::os_error(&err, path)
                ));
                continue;
            }
        };
        let dir_name = path
            .parent()
            .and_then(Path::file_name)
            .map_or_default(|name| name.to_string_lossy().into_owned());
        for problem in lint_skill_frontmatter(&dir_name, &text) {
            failures.push(format!("{}: {problem}", path.display()));
        }
    }
    let mut out = format!("{} skills, {} problems\n", files.len(), failures.len());
    for line in &failures {
        let _ = writeln!(out, "  {line}");
    }
    (i32::from(!failures.is_empty()), out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(front: &str) -> String {
        format!("---\n{front}\n---\n\n# 見出し\n\n本文。\n")
    }

    // Decision table (expected number of problems, directory name, full text of SKILL.md, description).
    // It holds failing examples (1 or more) and passing examples (0) in pairs.
    #[test]
    fn frontmatter_cases() {
        let cases: Vec<(usize, &str, String, &str)> = vec![
            (
                0,
                "tmp-workspace",
                body("name: tmp-workspace\ndescription: 一時ファイルを作るときの規則。"),
                "plain form",
            ),
            (
                0,
                "a",
                body("name: a\ndescription: 'X: Y のとき読む'"),
                "`: ` is fine inside single quotes",
            ),
            (
                0,
                "a",
                body("name: a\ndescription: \"tag #<番号> を付けるとき\""),
                "` #` is fine inside double quotes",
            ),
            (
                0,
                "a",
                body("name: a\ndescription: '[x] の形を作るとき'"),
                "a leading indicator is also fine when quoted",
            ),
            (
                0,
                "_template",
                body("name: _template\ndescription: 雛形。"),
                "a name that starts with an underscore is also fine if it matches",
            ),
            (
                0,
                "a",
                body("description: 説明。\nname: a"),
                "key order does not matter",
            ),
            (
                0,
                "a",
                "---\r\nname: a\r\ndescription: 説明。\r\n---\r\n\r\n本文。\r\n".to_string(),
                "CRLF is read too",
            ),
            (1, "a", "# 見出し\n\n本文だけ。\n".to_string(), "no frontmatter"),
            (
                1,
                "a",
                "\n---\nname: a\ndescription: 説明。\n---\n".to_string(),
                "does not start with `---` (blank line before it)",
            ),
            (1, "a", body("description: 説明。"), "no `name`"),
            (
                1,
                "a",
                body("name: b\ndescription: 説明。"),
                "`name` differs from the directory name",
            ),
            (
                2,
                "a",
                body("name: b"),
                "2 findings: `name` mismatch and no `description`",
            ),
            (1, "a", body("name: a"), "no `description`"),
            (1, "a", body("name: a\ndescription:"), "`description` is empty"),
            (1, "a", body("name: a\ndescription: ''"), "the quoted content is empty"),
            (
                1,
                "a",
                body("name: a\ndescription: \"\""),
                "the double-quoted content is empty",
            ),
            (
                1,
                "a",
                body("name: a\ndescription: issue を直すとき #<番号> の形で書く"),
                "cut at an unquoted ` #`",
            ),
            (
                1,
                "a",
                body("name: a\ndescription: 見出し: の形を作るとき"),
                "an unquoted `: ` may be read as a mapping",
            ),
            (
                1,
                "a",
                body("name: a\ndescription: [x] を作るとき"),
                "a leading `[` is an indicator",
            ),
            (
                0,
                "a",
                body("name: a\ndescription: '''"),
                "known limitation: an unclosed quote is not caught",
            ),
            (
                1,
                "a",
                body("name: a\ndescription: @mention を付けるとき"),
                "a leading `@` is an indicator",
            ),
            (
                1,
                "a",
                body("name: a\ndescription: | の形"),
                "a leading `|` is an indicator",
            ),
            (
                2,
                "a",
                body("name: a\ndescription: 見出し: の形 #<番号> を作る"),
                "2 findings for both `: ` and ` #`",
            ),
        ];
        let mut failures = Vec::new();
        for (expected, dir_name, text, label) in &cases {
            let problems = lint_skill_frontmatter(dir_name, text);
            if problems.len() != *expected {
                failures.push(format!(
                    "expected={expected} actual={}  {label}  {problems:?}",
                    problems.len()
                ));
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    #[test]
    fn messages_match_python() {
        assert_eq!(
            lint_skill_frontmatter("a", &body("name: b")),
            ["`name` (b) がディレクトリ名と違う", "`description` が無い"]
        );
        assert_eq!(
            lint_skill_frontmatter("a", &body("name: a\ndescription: [x]: y #z")),
            [
                "`description` をクォートする: ` #` 以降がコメント扱いで切られる",
                "`description` をクォートする: `: ` が mapping と解釈されうる",
                "`description` をクォートする: 先頭の `[` が YAML の指示子になる",
            ]
        );
    }
}
