//! Decision table: the Worker role prompt says, in the line that asks for the periodic review of documents, which command to run and which
//! section says what to write; that section exists, and the fix-issue skill and its seeds point to it
//! (→ docs/decisions/docs-checks.md#定期精査に何を書くかの説明は届ける文書の節に置き役割文はその節を名指す).
//!
//! The link checks do not follow the references inside a role prompt. `crates/agents-harness/src/section_names.rs` fails when a named section does not exist;
//! this table also ties the line of the prompt to this command, document and section, and to what the section says.

use std::fs;
use std::path::Path;

const DOCUMENT: &str = "src/agents_harness/docs/checks.md";

/// The lines of the section `# <heading>`, up to the next heading. Empty when there is no such section.
fn section(text: &str, heading: &str) -> String {
    let title = format!("# {heading}");
    text.lines()
        .skip_while(|line| line.trim_end() != title)
        .skip(1)
        .take_while(|line| !line.starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Whether one line of the prompt asks for the review and names the command, the document and the section (quoted) together.
fn guides(prompt: &str, review: &str, heading: &str) -> bool {
    prompt.lines().any(|line| {
        [review, "`harness claims`", DOCUMENT]
            .iter()
            .all(|part| line.contains(part))
            && [format!("「{heading}」"), format!("\"{heading}\"")]
                .iter()
                .any(|quoted| line.contains(quoted.as_str()))
    })
}

fn read(relative: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../src/agents_harness")
        .join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// One language under the folder `base` (empty for the source language).
fn assert_tied(base: &str, review: &str, heading: &str, anchor: &str, skills: &[&str]) {
    // The words that only the description of what to write has: the empty `count_units`.
    let said = section(&read(&format!("{base}docs/checks.md")), heading);
    assert!(
        said.contains("`harness claims`") && said.contains("count_units"),
        "{base}docs/checks.md: '{heading}' does not say what to write"
    );
    assert!(
        guides(&read(&format!("{base}prompts/worker.md")), review, heading),
        "{base}prompts/worker.md does not guide to '{heading}'"
    );
    for skill in skills {
        assert!(
            read(skill).contains(&format!("docs/checks.md#{anchor})")),
            "{skill} does not link to '{heading}'"
        );
    }
}

#[test]
fn japanese_texts_lead_to_the_section() {
    assert_tied(
        "",
        "文書の定期精査",
        "commit を止めない一覧を読む時点",
        "commit-を止めない一覧を読む時点",
        &[
            "skills/fix-issue/SKILL.md",
            "template/.agents/skills/fix-issue/SKILL.md.seed",
        ],
    );
}

#[test]
fn english_texts_lead_to_the_section() {
    assert_tied(
        "locales/en/",
        "the periodic review of documents",
        "When to read the lists that do not block",
        "when-to-read-the-lists-that-do-not-block",
        &["locales/en/template/.agents/skills/fix-issue/SKILL.md.seed"],
    );
}

#[test]
fn only_a_line_with_the_command_the_document_and_the_quoted_name_guides() {
    // Stopped: one of the parts is missing, or stands on another line.
    for prompt in [
        format!("review 「Rule」 {DOCUMENT}"),
        "review 「Rule」 `harness claims`".to_string(),
        format!("review Rule `harness claims` {DOCUMENT}"),
        format!("review `harness claims`\n「Rule」 {DOCUMENT}"),
    ] {
        assert!(!guides(&prompt, "review", "Rule"), "{prompt}");
    }
    // Passes through: all on one line, quoted in either form.
    for prompt in [
        format!("review (`harness claims`; 「Rule」 of `{DOCUMENT}`)"),
        format!("review (`harness claims`; \"Rule\" of `{DOCUMENT}`)"),
    ] {
        assert!(guides(&prompt, "review", "Rule"), "{prompt}");
    }
}
