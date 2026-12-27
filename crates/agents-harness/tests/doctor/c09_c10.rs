//! C09 and C10: the hooks that keep sessions apart.

use super::support::*;
use crate::common::*;

#[test]
fn c09_c10_hooks_keep_sessions_apart() {
    // In a harness-form clone, the hook of the executable running doctor is launched in a temporary repository.
    let scratch = Scratch::new("doctor-c09");
    let rows = doctor(&harness_tree(&scratch, &[]));
    assert_eq!(cells(&rows, "C09"), [PASS, PASS, PASS], "{}", evidence(&rows, "C09"));
    assert_eq!(strings(&evidence(&rows, "C09")["formatInvoked"]), ["a.txt", "b.txt"]);
    assert_eq!(cells(&rows, "C10"), [PASS, PASS, PASS], "{}", evidence(&rows, "C10"));
    // The conditions: every one passes in a clone where the hooks start, and the document lists the same ones.
    for (item, ids) in [
        (
            "C09",
            vec![
                "configured.fixed",
                "hook.launchable",
                "ledgers.exist",
                "ledgers.separate",
            ],
        ),
        (
            "C10",
            vec![
                "configured.fixed",
                "hook.launchable",
                "stop.own_edits_only",
                "stop.second_skipped",
            ],
        ),
    ] {
        let found: Vec<(String, String)> = conditions_of(&rows, item)
            .into_iter()
            .map(|(_, id, result)| (id, result))
            .collect();
        assert_eq!(
            found,
            ids.iter()
                .map(|id| (id.to_string(), PASS.to_string()))
                .collect::<Vec<_>>(),
            "{item}"
        );
        assert_listed_conditions(item, &rows, None);
    }
    // If the pinned version is not installed in a derived clone, both are missing, with how to install it.
    let other = Scratch::new("doctor-c09-derived");
    let rows = doctor(&git_tree(&other, &[("README.md", "# probe\n")]));
    assert_eq!(cells(&rows, "C09"), [PASS, FAIL, UNCHECKED]);
    assert_eq!(cells(&rows, "C10"), [PASS, FAIL, UNCHECKED]);
    assert_eq!(state(&rows, "C09"), "defect");
    assert!(!cell(&rows, "C10", "remediation").is_empty());
    // Only the launching condition fails; the conditions that need the hooks are not checked, with the reason that the pinned version
    // cannot be launched (the cascade), and the cell with nothing to check still passes.
    for (item, rest) in [
        ("C09", ["ledgers.exist", "ledgers.separate"]),
        ("C10", ["stop.own_edits_only", "stop.second_skipped"]),
    ] {
        assert_eq!(condition(&rows, item, "configured.fixed").unwrap().0, PASS, "{item}");
        assert_eq!(condition(&rows, item, "hook.launchable").unwrap().0, FAIL, "{item}");
        for id in rest {
            let (result, reason) = condition(&rows, item, id).unwrap();
            assert_eq!(result, "null", "{item} {id}");
            assert!(reason.contains("起動できない"), "{item} {id}: {reason}");
        }
    }
}
