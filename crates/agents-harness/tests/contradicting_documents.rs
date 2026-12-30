//! Decision table: the first paragraph of the rule about existing documents that contradict newly written text is the same in the document of
//! the rules and in the Worker role prompt, and the Organizer role prompt names that rule
//! (→ docs/decisions/docs-checks.md#新しく書いた内容と食い違う既存の文書は同じ変更で直し担当の範囲に入れる).
//!
//! The Worker reads its role prompt at the start of a session and does not read the document by itself, so the prompt repeats the paragraph.
//! The document is the source. The Organizer only refers to the rule by the name of its section, which the link checks do not follow in a
//! prompt (that a named section exists is checked by `crates/agents-harness/src/section_names.rs`). Whether the English follows the Japanese is
//! the job of the table of translations (`harness translations --check`).

use std::fs;
use std::path::Path;

/// The first paragraph under the heading `# <heading>`: the lines from the first one that is not blank up to the next blank line or heading. Empty
/// when there is no such section.
fn first_paragraph(text: &str, heading: &str) -> String {
    let title = format!("# {heading}");
    text.lines()
        .skip_while(|line| line.trim_end() != title)
        .skip(1)
        .skip_while(|line| line.trim().is_empty())
        .take_while(|line| !line.trim().is_empty() && !line.starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Whether `text` names the section, in the quotes of its language. A line break inside the name does not count as a difference.
fn names_the_rule(text: &str, heading: &str) -> bool {
    let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
    [format!("「{heading}」"), format!("\"{heading}\"")]
        .iter()
        .any(|quoted| joined.contains(quoted))
}

fn read(relative: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../src/agents_harness")
        .join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// The source, the copy and the reference of one language, under the folder `base` (empty for the source language).
fn assert_tied(base: &str, heading: &str) {
    let source = first_paragraph(&read(&format!("{base}docs/documentation.md")), heading);
    assert!(
        !source.is_empty(),
        "{base}docs/documentation.md: no section '{heading}'"
    );
    assert_eq!(
        first_paragraph(&read(&format!("{base}prompts/worker.md")), heading),
        source,
        "the first paragraphs of {base}prompts/worker.md and {base}docs/documentation.md differ under '{heading}'"
    );
    assert!(
        names_the_rule(&read(&format!("{base}prompts/organizer.md")), heading),
        "{base}prompts/organizer.md does not name the section '{heading}'"
    );
}

#[test]
fn japanese_prompts_follow_the_rule() {
    assert_tied("", "新しく書いた内容と食い違う既存の文書は同じ変更で直す");
}

#[test]
fn english_prompts_follow_the_rule() {
    assert_tied(
        "locales/en/",
        "Fix existing documents that contradict newly written text in the same change",
    );
}

const SOURCE: &str = "# Rule\n\nFix the passage.\nIt is in scope.\n\nThe reason.\n\n# Next\n";

#[test]
fn a_copy_that_drops_or_rewords_a_sentence_is_a_difference() {
    // Stopped: the copy lacks a sentence, words it differently, or stands under another heading.
    for copy in [
        "# Rule\n\nFix the passage.\n\nSee the document.\n",
        "# Rule\n\nFix the passage.\nIt may be in scope.\n",
        "# Another\n\nFix the passage.\nIt is in scope.\n",
    ] {
        assert_ne!(first_paragraph(SOURCE, "Rule"), first_paragraph(copy, "Rule"), "{copy}");
    }
    // Passes through: the same first paragraph followed by another text.
    let copy = "# Rule\n\nFix the passage.\nIt is in scope.\n\nSee the document.\n";
    assert_eq!(first_paragraph(SOURCE, "Rule"), first_paragraph(copy, "Rule"));
}

#[test]
fn only_the_quoted_section_name_counts_as_naming_the_rule() {
    // Stopped: the words without quotes, or another name.
    for text in ["Fix the other rule.", "the \"Old rule\" of the document"] {
        assert!(!names_the_rule(text, "New rule"), "{text}");
    }
    // Passes through: quoted in either form, also over a line break.
    for text in ["see \"New\n  rule\"", "「New rule」を見る"] {
        assert!(names_the_rule(text, "New rule"), "{text}");
    }
}
