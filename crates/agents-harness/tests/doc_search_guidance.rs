//! Decision table: the first paragraph of the rule about searching for past decisions is the same text in the document of the rules and in both
//! role prompts (→ docs/decisions/search.md#doc-search-を使う場面は役割文に書き規則の最初の段落を写す).
//!
//! The role prompts repeat the paragraph because the host reads them at the start of a session and does not read the document of the rules by
//! itself. The document is the source; the prompts are copies, and nothing else ties them. The text after the first paragraph differs (the
//! reasons in the document, a reference to it in the prompts) and is not compared. Whether the English follows the Japanese is the job of the
//! table of translations (`harness translations --check`).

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

fn read(relative: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../src/agents_harness")
        .join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// The source and the two copies of one language, under the folder `base` (empty for the source language).
fn assert_same_paragraph(base: &str, heading: &str) {
    let source = first_paragraph(&read(&format!("{base}docs/agent-rules.md")), heading);
    assert!(
        source.contains("`harness doc-search "),
        "{base}docs/agent-rules.md: the first paragraph under '{heading}' does not name the command: {source:?}"
    );
    for prompt in ["prompts/organizer.md", "prompts/worker.md"] {
        assert_eq!(
            first_paragraph(&read(&format!("{base}{prompt}")), heading),
            source,
            "{base}{prompt} and {base}docs/agent-rules.md differ under '{heading}'"
        );
    }
}

#[test]
fn japanese_prompts_repeat_the_rule() {
    assert_same_paragraph("", "過去の決定と規則は検索して確認する");
}

#[test]
fn english_prompts_repeat_the_rule() {
    assert_same_paragraph("locales/en/", "Search for past decisions and rules");
}

const SOURCE: &str =
    "# Search\n\nRun `harness doc-search <words>...`.\ngrep is fine for an identifier.\n\nThe reason.\n\n# Next\n";

#[test]
fn a_copy_that_drops_or_rewords_a_sentence_is_a_difference() {
    // Stopped: the copy lacks the exception, or words it differently.
    for copy in [
        "# Search\n\nRun `harness doc-search <words>...`.\n\nSee the rules.\n",
        "# Search\n\nRun `harness doc-search <words>...`.\ngrep is allowed for an identifier.\n\nSee the rules.\n",
        "# Another heading\n\nRun `harness doc-search <words>...`.\ngrep is fine for an identifier.\n",
    ] {
        assert_ne!(
            first_paragraph(SOURCE, "Search"),
            first_paragraph(copy, "Search"),
            "{copy}"
        );
    }
}

#[test]
fn the_text_after_the_first_paragraph_may_differ() {
    // Passes through: the same first paragraph, followed by another text.
    let copy =
        "# Search\n\nRun `harness doc-search <words>...`.\ngrep is fine for an identifier.\n\nSee the rules.\n# Next\n";
    assert_eq!(first_paragraph(SOURCE, "Search"), first_paragraph(copy, "Search"));
}
