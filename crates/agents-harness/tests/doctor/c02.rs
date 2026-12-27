//! C02: the links of the harness tree.

use super::support::*;
use crate::common::*;

#[test]
fn c02_links_in_harness_tree() {
    let scratch = Scratch::new("doctor-c02");
    let root = harness_tree(
        &scratch,
        &[
            ("src/agents_harness/skills/a/SKILL.md", "x\n"),
            (".agents/hooks.json", "{}\n"),
        ],
    );
    // Failing example: no symlink.
    assert_eq!(cell(&doctor(&root), "C02", "installed"), FAIL);
    link_agent_tools(&root);
    let rows = doctor(&root);
    assert_eq!(
        cells(&rows, "C02"),
        [PASS, PASS, UNCHECKED],
        "{}",
        evidence(&rows, "C02")
    );
}
