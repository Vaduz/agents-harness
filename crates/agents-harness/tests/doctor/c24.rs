//! C24 tmp/ must be ignored.

use super::support::*;
use crate::common::*;

#[test]
fn c24_tmp_must_be_ignored() {
    let scratch = Scratch::new("doctor-c24-pass");
    let rows = doctor(&git_tree(&scratch, &[(".gitignore", "tmp/*\n")]));
    assert_eq!(cells(&rows, "C24"), [PASS, PASS, PASS], "{}", evidence(&rows, "C24"));
    // Failing example: .gitignore exists but does not ignore tmp/.
    let other = Scratch::new("doctor-c24-fail");
    let rows = doctor(&git_tree(&other, &[(".gitignore", "log/\n")]));
    assert_eq!(cell(&rows, "C24", "configured"), FAIL);
}

// The conditions of C24. Passing example: a clone that ignores `tmp/` lists the condition of the settings cell, the four templates
// (each passing; here the Node tools are removed with their place, which is said as the reason), and the invocation cell that is
// decided like the settings cell, and the document lists the same ones. Failing example: a `.gitignore` that does not ignore `tmp/`
// fails the settings condition and the invocation condition and leaves the templates passing. The seed pair: a clone with no
// `.gitignore` keeps what it checked and has the settings condition missing with the file as the reason, and one `absent_seed` condition
// for each cell, which the clone that has the file does not have.
#[test]
fn c24_lists_the_conditions_of_its_cells() {
    let scratch = Scratch::new("doctor-c24-conds");
    let rows = doctor(&git_tree(&scratch, &[(".gitignore", "tmp/*\n")]));
    let ids: Vec<(String, String)> = conditions_of(&rows, "C24")
        .into_iter()
        .map(|(cell, id, result)| {
            assert_eq!(result, PASS, "{id}");
            (cell, id)
        })
        .collect();
    let want = [
        ("installed", "prettierignore.excludes_tmp"),
        ("installed", "tsconfig.excludes_tmp"),
        ("installed", "bunfig.excludes_tmp"),
        ("installed", "eslint.excludes_tmp"),
        ("configured", "tmp.ignored"),
        ("invocation", "invocation.same_as_configured"),
    ];
    assert_eq!(ids, want.map(|(c, id)| (c.to_string(), id.to_string())));
    assert_listed_conditions("C24", &rows, None);
    assert!(condition(&rows, "C24", "absent_seed.configured").is_none());

    let other = Scratch::new("doctor-c24-conds-fail");
    let rows = doctor(&git_tree(&other, &[(".gitignore", "log/\n")]));
    assert_eq!(condition(&rows, "C24", "tmp.ignored").unwrap().0, FAIL);
    assert_eq!(
        condition(&rows, "C24", "invocation.same_as_configured").unwrap().0,
        FAIL
    );
    assert_eq!(condition(&rows, "C24", "tsconfig.excludes_tmp").unwrap().0, PASS);
    assert_eq!(cells(&rows, "C24"), [FAIL, PASS, FAIL]);
    assert!(condition(&rows, "C24", "absent_seed.configured").is_none());

    let none = Scratch::new("doctor-c24-conds-seed");
    let rows = doctor(&git_tree(&none, &[("README.md", "# probe\n")]));
    assert_eq!(cells(&rows, "C24"), [MISSING, MISSING, MISSING]);
    let (result, reason) = condition(&rows, "C24", "tmp.ignored").unwrap();
    assert_eq!(result, MISSING);
    assert!(reason.contains(".gitignore"), "{reason}");
    assert_eq!(condition(&rows, "C24", "tsconfig.excludes_tmp").unwrap().0, PASS);
    for cell in CELLS {
        assert_eq!(
            condition(&rows, "C24", &format!("absent_seed.{cell}")).unwrap().0,
            MISSING
        );
    }
}
