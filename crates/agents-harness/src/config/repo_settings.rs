//! The settings of the harness repository (`.config/agent-harness.toml`) carry the comments of the English template
//! seed (→ docs/decisions/config.md#このリポジトリの設定は英語の-seed-のコメントの写しを持ちテストで結ぶ).
//!
//! The file may differ from the seed in the key and heading lines (a written value in place of a commented one), in the
//! comments about its own values, which start with `# Here: `, and in the document paths.

use super::commented::{commented_tables, gaps, written_keys};
use super::defaults::section_defaults;

const SEED: &str = include_str!("../../../../src/agents_harness/locales/en/template/.config/agent-harness.toml.seed");
const REPOSITORY: &str = include_str!("../../../../.config/agent-harness.toml");

/// The mark of a comment that only this repository has.
const OWN: &str = "# Here: ";

/// The comment lines that are prose, with each document reference replaced, so that the paths of a derived repository
/// and of this one compare equal. Whether a reference resolves is the check of the documents.
fn prose(text: &str) -> Vec<String> {
    let heading_or_key = regex::Regex::new(r"^#\s*(\[|[A-Za-z_][\w-]*\s*=)").expect("regex");
    let reference = regex::Regex::new(r"[\w./-]*\.md(#[^\s)]*)?").expect("regex");
    text.lines()
        .filter(|line| line.starts_with('#') && !line.starts_with(OWN) && !heading_or_key.is_match(line))
        .map(|line| reference.replace_all(line, "REF").into_owned())
        .collect()
}

#[test]
fn the_comments_of_this_repository_are_those_of_the_english_seed() {
    assert_eq!(
        prose(REPOSITORY),
        prose(SEED),
        "copy the changed comment of the seed into .config/agent-harness.toml, or start a comment about a value of this \
         repository with `{OWN}`"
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
    let seed = "# What the key does (→ .agents/harness/docs/configuration.md#a).\n# key = 1\n";
    // Passing example: another path, a written value and a comment with the mark.
    let same = "# What the key does (→ src/agents_harness/docs/configuration.md#節).\n# Here: why 2.\nkey = 2\n";
    assert_eq!(prose(same), prose(seed));
    // Failing examples: a changed comment, and a comment of this repository without the mark.
    for other in [
        "# What the key did (→ .agents/harness/docs/configuration.md#a).\n# key = 1\n",
        "# What the key does (→ .agents/harness/docs/configuration.md#a).\n# why 2.\nkey = 2\n",
    ] {
        assert_ne!(prose(other), prose(seed), "{other}");
    }
}
