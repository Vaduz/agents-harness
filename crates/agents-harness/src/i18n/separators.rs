//! Self-check that a list in the output is not joined with a separator fixed in Japanese (→ docs/decisions/i18n.md#一覧の区切りと括弧は訳の表から取り日本語の文字を固定しない). Runs in the test stage of `check --harness`.
//!
//! A `join` whose separator is `、` or `・` written in the code prints that character in English too. The separator is taken from the translation table (`msg!("<namespace>.list_separator", "、")`).
//! The development subcommands (`devtools/`, which are not translated) and the test code (after the first `#[cfg(test)]` of a file) are not looked at.

use std::path::Path;

/// The separators that are not to be fixed in a `join`.
const FIXED: [&str; 3] = ["、", "・", "，"];

/// The lines of `text` (a source file) that join with a fixed separator, as (line number, line). Comments and the code after the first `#[cfg(test)]` are left out.
fn fixed_joins(text: &str) -> Vec<(usize, &str)> {
    let mut found = Vec::new();
    for (index, line) in text.lines().enumerate() {
        if line.trim_start().starts_with("#[cfg(test)]") {
            break;
        }
        if line.trim_start().starts_with("//") {
            continue;
        }
        if FIXED
            .iter()
            .any(|separator| line.contains(&format!(".join(\"{separator}\")")))
        {
            found.push((index + 1, line.trim()));
        }
    }
    found
}

/// The problems of the sources (path from the crate root, contents): each fixed join outside `devtools/` and the self-check's own report (`i18n/audit.rs`, test code that is not translated).
fn problems(sources: &[(String, String)]) -> Vec<String> {
    sources
        .iter()
        .filter(|(file, _)| !file.contains("/devtools/") && !file.contains("/i18n/audit"))
        .flat_map(|(file, text)| {
            fixed_joins(text).into_iter().map(move |(line, code)| {
                format!("{file}:{line}: the list separator is hard-coded as a Japanese character ({code}). Take it from the translation table with msg!(\"<namespace>.list_separator\", \"…\")")
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn collect(dir: &Path, base: &Path, out: &mut Vec<(String, String)>) {
        let mut entries: Vec<_> = std::fs::read_dir(dir)
            .expect("src")
            .flatten()
            .map(|e| e.path())
            .collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                collect(&path, base, out);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                let rel = path.strip_prefix(base).unwrap_or(&path).to_string_lossy().to_string();
                out.push((rel, std::fs::read_to_string(&path).expect("source")));
            }
        }
    }

    fn source(file: &str, text: &str) -> Vec<(String, String)> {
        vec![(file.to_string(), text.to_string())]
    }

    /// Failing examples: a fixed `、`, `・` and `，`. Passing examples: the separator from the table, an ASCII one, a comment, the test code, the development subcommands.
    #[test]
    fn a_join_with_a_separator_fixed_in_japanese_is_found_and_the_others_are_not() {
        let failing = [
            r#"let text = names.join("、");"#,
            r#"let text = names.join("・");"#,
            r#"let text = names.join("，");"#,
        ];
        for code in failing {
            let found = problems(&source("src/a/x.rs", code));
            assert_eq!(found.len(), 1, "{code}: {found:?}");
        }
        let passing = [
            r#"let text = names.join(&msg!("a.list_separator", "、"));"#,
            r#"let text = names.join(", ");"#,
            r#"// names.join("、")"#,
            "fn f() {}\n#[cfg(test)]\nmod tests { fn g() { let _ = names.join(\"、\"); } }",
        ];
        for code in passing {
            let found = problems(&source("src/a/x.rs", code));
            assert!(found.is_empty(), "{code}: {found:?}");
        }
        assert!(problems(&source("src/devtools/x.rs", r#"names.join("・")"#)).is_empty());
    }

    #[test]
    fn this_repository_joins_its_lists_with_the_separator_of_the_display_language() {
        let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut sources = Vec::new();
        collect(&crate_dir.join("src"), crate_dir, &mut sources);
        assert!(!sources.is_empty());
        let found = problems(&sources);
        assert!(found.is_empty(), "{}", found.join("\n"));
    }
}
