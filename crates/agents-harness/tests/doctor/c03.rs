//! C03: the skills and their frontmatter.

use super::support::*;
use crate::common::*;

#[test]
fn c03_skills_and_frontmatter() {
    // Bare clone: there is no SKILL.md, so the installed cell is fail. Guidance is also attached (T03 does not pick up
    // "a fail without guidance").
    let scratch = Scratch::new("doctor-c03-bare");
    let rows = doctor(&git_tree(&scratch, &[("README.md", "# probe\n")]));
    assert_eq!(cell(&rows, "C03", "installed"), FAIL);
    assert!(cell(&rows, "C03", "remediation").contains("SKILL.md が 1 つも無い"));
    assert_eq!(cell(&rows, "T03", "invocation"), PASS, "{}", evidence(&rows, "T03"));
    let fine = Scratch::new("doctor-c03-fine");
    let rows = doctor(&git_tree(&fine, &[(".agents/skills/a/SKILL.md", SKILL)]));
    assert_eq!(cells(&rows, "C03"), [PASS, PASS, PASS], "{}", evidence(&rows, "C03"));
    // Failing example: an unquoted ` #` in description.
    let broken = Scratch::new("doctor-c03-broken");
    let rows = doctor(&git_tree(
        &broken,
        &[(".agents/skills/a/SKILL.md", &SKILL.replace("説明。", "issue #x を直す"))],
    ));
    assert_eq!(cell(&rows, "C03", "invocation"), FAIL);
}
