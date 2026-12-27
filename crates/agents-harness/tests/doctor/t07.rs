//! T07 Zero documents depends on the form of the clone.

use super::support::*;
use crate::common::*;

// The pair for T07. In a package-form clone holding only delivered files, 0 documents is skipped and
// not a failure; in the harness repository, 0 documents is fail as before.
#[test]
fn t07_zero_docs_depends_on_tree_form() {
    let scratch = Scratch::new("doctor-t07-delivered");
    let rows = doctor(&git_tree(
        &scratch,
        &[
            (".agents/harness/docs/a.md", "# 届けた文書\n"),
            (
                ".agents/harness/harness-pin.toml",
                "delivered = [\n  \".agents/harness/docs/a.md\",\n]\n",
            ),
            (CONFIG, "[docs]\nenabled = true\n"),
        ],
    ));
    assert_eq!(evidence(&rows, "T07")["docs"], 0);
    assert_eq!(
        [cell(&rows, "T07", "configured"), cell(&rows, "T07", "invocation")],
        [UNCHECKED, UNCHECKED]
    );
    assert_eq!(state(&rows, "T07"), "skipped");
    let harness = Scratch::new("doctor-t07-harness");
    let rows = doctor(&harness_tree(&harness, &[(CONFIG, "[docs]\nenabled = true\n")]));
    assert_eq!(evidence(&rows, "T07")["docs"], 0);
    assert_eq!(
        [cell(&rows, "T07", "configured"), cell(&rows, "T07", "invocation")],
        [PASS, FAIL]
    );
    assert_eq!(state(&rows, "T07"), "defect");
}
