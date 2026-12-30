//! Table tests for the links from the seeds to documents of agents-harness
//! (→ docs/decisions/template.md#seed-の説明の文書は-agents-harness-の文書へ-main-の-url-でリンクする). A derived
//! repository opens such a link on GitHub, so the checks of the documents cannot see it: here each path in a
//! `blob/main` URL has to exist in this repository, and the URL has no anchor.

use std::path::{Path, PathBuf};

const PREFIX: &str = "https://github.com/Vaduz/agents-harness/blob/main/";

/// The links of `text` that do not open a file of `repo` as they are written.
fn broken_links(repo: &Path, text: &str) -> Vec<String> {
    text.split(PREFIX)
        .skip(1)
        .map(|rest| {
            rest.split(|c: char| c.is_whitespace() || matches!(c, ')' | '>' | '`' | '"'))
                .next()
                .unwrap_or_default()
        })
        .filter(|path| path.contains('#') || !repo.join(path).is_file())
        .map(str::to_string)
        .collect()
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn seeds_under(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("readable directory") {
        let path = entry.expect("readable entry").path();
        if path.is_dir() {
            seeds_under(&path, found);
        } else if path.extension().is_some_and(|ext| ext == "seed") {
            found.push(path);
        }
    }
}

#[test]
fn broken_links_cases() {
    let cases: Vec<(&str, usize, &str)> = vec![
        ("[a](PREFIXdocs/install.md)", 0, "a file that exists"),
        (
            "[a](PREFIXdocs/en/install.md) <PREFIXdocs/upgrade.md>",
            0,
            "two files that exist",
        ),
        ("[a](PREFIXdocs/no-such-file.md)", 1, "a file that does not exist"),
        (
            "[a](PREFIXdocs/install.md#ハーネスのインストール)",
            1,
            "an anchor, which nothing checks over time",
        ),
        ("[a](PREFIXdocs)", 1, "a directory is not a document"),
        (
            "[a](https://github.com/Vaduz/agents-harness/releases)",
            0,
            "a URL that is not a file",
        ),
    ];
    for (text, expected, label) in cases {
        let text = text.replace("PREFIX", PREFIX);
        assert_eq!(broken_links(&repo_root(), &text).len(), expected, "{label}");
    }
}

#[test]
fn the_links_of_the_seeds_open_files_of_this_repository() {
    let mut seeds = Vec::new();
    for dir in ["src/agents_harness/template", "src/agents_harness/locales/en/template"] {
        seeds_under(&repo_root().join(dir), &mut seeds);
    }
    let mut linked = 0;
    for seed in &seeds {
        let text = std::fs::read_to_string(seed).expect("readable seed");
        linked += text.matches(PREFIX).count();
        assert_eq!(
            broken_links(&repo_root(), &text),
            Vec::<String>::new(),
            "{}",
            seed.display()
        );
    }
    assert!(
        linked > 0,
        "no seed links to a document: the prefix of this test is out of date"
    );
}
