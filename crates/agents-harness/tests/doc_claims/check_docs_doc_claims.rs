//! Decision table for `claims` and `docs` run on the same clone: the exemptions of `claims` and of both.

use crate::doc_tree::{Tree, field, report};
use crate::{SOURCE, froms};

/// The `[docs.claims_exempt]` family excludes only this tool, while the `[docs.exempt]` family also excludes from the
/// reference-existence check. Both are run on the same clone.
#[test]
fn scope() {
    let scope_doc = "# 節\n\n`MISSING_NAME` を読む。見るのは 4 つ。\n\n[行き先](./missing.md#無い節)\n";
    let base = "[docs]\nenabled = true\ncount_units = [\"つ\"]\nrequire_index_coverage = false\n";
    // (description, lines to add to TOML, whether the periodic review checks it,
    // whether the reference-existence check checks it)
    let cases = [
        ("with empty exempt tables, both checks look", "", true, true),
        (
            "[docs.claims_exempt] exempts only from the periodic review",
            "\n[docs.claims_exempt]\n\"note/a.md\" = \"決定の記録。当時の識別子が残っているのが正常\"\n",
            false,
            true,
        ),
        (
            "[docs.claims_exempt_dirs] also exempts a whole directory, from the periodic review only",
            "\n[docs.claims_exempt_dirs]\n\"note/\" = \"決定の記録の置き場\"\n",
            false,
            true,
        ),
        (
            "[docs.exempt] exempts from both checks",
            "\n[docs.exempt]\n\"note/a.md\" = \"どちらの検査もしない\"\n",
            false,
            false,
        ),
        (
            "[docs.exempt_dirs] also exempts from both checks",
            "\n[docs.exempt_dirs]\n\"note/\" = \"どちらの検査もしない置き場\"\n",
            false,
            false,
        ),
    ];
    let mut failures = Vec::new();
    for (label, extra, in_claims, in_reference) in cases {
        let tree = Tree::new(
            &[("note/a.md", scope_doc), ("src.py", SOURCE)],
            &format!("{base}{extra}"),
        );
        let found = tree.json("claims", &["--json"]);
        if froms(&found).contains(&"note/a.md".to_string()) != in_claims {
            failures.push(format!(
                "periodic review expected={in_claims} actual={:?}  {label}",
                froms(&found)
            ));
        }
        if (found["docs"] == 1) != in_claims {
            failures.push(format!(
                "periodic review targets expected={in_claims} actual={} docs  {label}",
                found["docs"]
            ));
        }
        let rows = tree.json("docs", &["--json"]);
        let hit = rows
            .as_array()
            .is_some_and(|rows| rows.iter().any(|row| field(row, "from") == "note/a.md"));
        if hit != in_reference {
            failures.push(format!(
                "reference existence expected={in_reference} actual={rows}  {label}"
            ));
        }
    }
    report(failures);
}
