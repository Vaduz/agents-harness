//! The settings of the harness repository (`.config/agent-harness.toml`) carry the comments of the English template
//! seed (→ docs/decisions/config.md#このリポジトリの設定は英語の-seed-のコメントの写しを持ちテストで結ぶ).
//!
//! The file may differ from the seed in the key and heading lines (a written value in place of a commented one), in the
//! comments about its own values, which start with `# Here: `, and in the document paths, which point into the source tree.

use std::fmt::Write as _;

use super::commented::{commented_tables, gaps, written_keys};
use super::defaults::section_defaults;

const SEED: &str = include_str!("../../../../src/agents_harness/locales/en/template/.config/agent-harness.toml.seed");
const REPOSITORY: &str = include_str!("../../../../.config/agent-harness.toml");

/// The mark of a comment that only this repository has.
const OWN: &str = "# Here: ";

/// The comment lines that are prose, and the name of the key or table they stand above.
#[derive(Debug, PartialEq)]
struct Block {
    above: String,
    lines: Vec<String>,
}

/// The blocks of a settings file. Comments marked `# Here: ` are left out.
fn blocks(text: &str) -> Vec<Block> {
    let heading_or_key = regex::Regex::new(r"^(?:#\s*)?(\[[^=]*\]\s*$|[A-Za-z_][\w-]*\s*=)").expect("regex");
    let mut found = Vec::new();
    let mut lines = Vec::new();
    for line in text.lines() {
        if let Some(name) = heading_or_key.captures(line) {
            if !lines.is_empty() {
                found.push(Block {
                    above: name[1].trim_end_matches(['=', ' ']).to_string(),
                    lines: std::mem::take(&mut lines),
                });
            }
        } else if line.starts_with('#') && !line.starts_with(OWN) {
            lines.push(line.to_string());
        }
    }
    if !lines.is_empty() {
        found.push(Block {
            above: "the end of the file".to_string(),
            lines,
        });
    }
    found
}

/// The blocks of the seed as this repository writes them: with the document paths of the source tree.
fn expected(seed: &str) -> Vec<Block> {
    blocks(&seed.replace(".agents/harness/docs/", "src/agents_harness/locales/en/docs/"))
}

/// What to do about a difference: the blocks to copy from the seed, and the ones the seed does not have.
fn to_copy(repository: &[Block], seed: &[Block]) -> String {
    let mut out = String::new();
    for (title, from, other) in [
        ("copy from the seed", seed, repository),
        ("not in the seed (remove, or start with `# Here: `)", repository, seed),
    ] {
        for block in from.iter().filter(|block| !other.contains(block)) {
            let _ = writeln!(out, "--- {title}, above `{}`:\n{}", block.above, block.lines.join("\n"));
        }
    }
    out
}

#[test]
fn the_comments_of_this_repository_are_those_of_the_english_seed() {
    let (repository, seed) = (blocks(REPOSITORY), expected(SEED));
    assert!(
        repository == seed,
        ".config/agent-harness.toml does not carry the comments of the English seed (when nothing is listed below, the \
         order differs)\n{}",
        to_copy(&repository, &seed)
    );
}

#[test]
fn every_key_has_a_line_in_this_repository() {
    let found = gaps(
        &section_defaults(),
        &commented_tables(REPOSITORY),
        &written_keys(REPOSITORY),
        &[],
    );
    assert_eq!(found, super::commented::Gaps::default());
}

#[test]
fn only_own_comments_values_and_paths_may_differ() {
    let seed = expected("# What the key does (→ .agents/harness/docs/configuration.md#a).\n# key = 1\n");
    // Passing example: the path of the source tree, a written value and a comment with the mark.
    let same =
        "# What the key does (→ src/agents_harness/locales/en/docs/configuration.md#a).\n# Here: why 2.\nkey = 2\n";
    assert_eq!(blocks(same), seed);
    // Failing examples: a changed comment, another heading of the document, and a comment without the mark.
    for other in [
        "# What the key did (→ src/agents_harness/locales/en/docs/configuration.md#a).\n# key = 1\n",
        "# What the key does (→ src/agents_harness/locales/en/docs/configuration.md#b).\n# key = 1\n",
        "# What the key does (→ src/agents_harness/locales/en/docs/configuration.md#a).\n# why 2.\nkey = 2\n",
    ] {
        assert_ne!(blocks(other), seed, "{other}");
    }
    // The message carries the line to copy, after the path mapping, and the key it belongs above.
    let message = to_copy(&blocks("# old\n# key = 1\n"), &seed);
    assert!(
        message.contains("above `key`:\n# What the key does (→ src/agents_harness/locales/en/docs/"),
        "{message}"
    );
}
