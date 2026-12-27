//! Decision table: the viewpoints the Worker role prompt lists for the self-review before reporting are the same, in the same order, as the
//! viewpoints the Organizer role prompt lists for the code review (→ docs/decisions/agent-rules.md#コードレビューの観点に写しの結びを足し指摘の重さと優先の決まりを役割文に書く).
//!
//! The two prompts are read by different roles, so each keeps its own text; only the names of the viewpoints are copies of one
//! another. Nothing else ties them, so this table does: a viewpoint added to or removed from one side fails here until the
//! other side follows. The wording after the name is not compared. Each rule has a pair of examples: one the comparison
//! stops, and one it lets through.

use std::fs;
use std::path::Path;

/// The names of the first list in the section of `heading`: the text of each top-level `- ` item before ` — ` (Japanese) or `: ` (English).
fn viewpoint_names(text: &str, heading: &str) -> Vec<String> {
    let mut in_section = false;
    let mut in_list = false;
    let mut names = Vec::new();
    for line in text.lines() {
        if let Some(title) = line.strip_prefix("# ") {
            if in_section {
                break;
            }
            in_section = title.trim() == heading;
            continue;
        }
        if !in_section {
            continue;
        }
        if let Some(item) = line.strip_prefix("- ") {
            in_list = true;
            let end = [item.find(" — "), item.find(": ")]
                .into_iter()
                .flatten()
                .min()
                .unwrap_or(item.len());
            names.push(item[..end].trim().to_string());
        } else if in_list && !line.starts_with("  ") {
            break;
        }
    }
    names
}

fn read(relative: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../src/agents_harness")
        .join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn assert_same_viewpoints(organizer: (&str, &str), worker: (&str, &str)) {
    let from_organizer = viewpoint_names(&read(organizer.0), organizer.1);
    let from_worker = viewpoint_names(&read(worker.0), worker.1);
    assert!(
        from_organizer.len() >= 5,
        "{}: the list under '{}' has {} items, too few viewpoints: {from_organizer:?}",
        organizer.0,
        organizer.1,
        from_organizer.len()
    );
    assert_eq!(
        from_organizer, from_worker,
        "the viewpoints of {} ('{}') and {} ('{}') differ in name or order",
        organizer.0, organizer.1, worker.0, worker.1
    );
}

#[test]
fn japanese_prompts_list_the_same_viewpoints() {
    assert_same_viewpoints(
        ("prompts/organizer.md", "コードレビュー"),
        ("prompts/worker.md", "報告の前に自分で見ること"),
    );
}

#[test]
fn english_prompts_list_the_same_viewpoints() {
    assert_same_viewpoints(
        ("locales/en/prompts/organizer.md", "Code review"),
        (
            "locales/en/prompts/worker.md",
            "What to look at yourself before reporting",
        ),
    );
}

const ORGANIZER_SAMPLE: &str =
    "# Code review\n\nLook at:\n\n- Scope: fits.\n  more.\n- Ties between copies: copies.\n\nGrades:\n\n- Fix: x.\n";

#[test]
fn names_stop_at_the_separator_and_only_the_first_list_is_read() {
    // Passes through: the first list only, names without the text after the separator.
    assert_eq!(
        viewpoint_names(ORGANIZER_SAMPLE, "Code review"),
        vec!["Scope".to_string(), "Ties between copies".to_string()]
    );
}

#[test]
fn a_viewpoint_missing_on_one_side_is_a_difference() {
    // Stopped: the Worker side lacks the last viewpoint.
    let worker = "# Before\n\n- Scope: fits.\n";
    assert_ne!(
        viewpoint_names(ORGANIZER_SAMPLE, "Code review"),
        viewpoint_names(worker, "Before")
    );
    // Passes through: the same names with different wording after them.
    let worker = "# Before\n\n- Scope: other words.\n- Ties between copies: other words.\n";
    assert_eq!(
        viewpoint_names(ORGANIZER_SAMPLE, "Code review"),
        viewpoint_names(worker, "Before")
    );
}
