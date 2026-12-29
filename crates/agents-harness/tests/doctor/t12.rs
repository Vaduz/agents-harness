//! T12 The features that the registry lists and the files of the clone.

use super::support::*;
use crate::common::*;

fn t12_rows(label: &str, registry: &str) -> Rows {
    let scratch = Scratch::new(label);
    doctor(&harness_tree(
        &scratch,
        &[(FEATURES, registry), ("README.md", "# probe\n")],
    ))
}

#[test]
fn t12_fails_for_a_registry_that_cannot_be_read_or_lists_no_feature() {
    // Failing examples: a registry that is not TOML, one with no `feature` array, and one with an empty array are all defects with every cell failing. The first two carry the reason read from the file.
    for (label, registry) in [
        ("doctor-t12-bad-toml", "[[feature\nid = 1"),
        ("doctor-t12-no-array", "title = \"x\"\n"),
    ] {
        let rows = t12_rows(label, registry);
        assert_eq!(cells(&rows, "T12"), [FAIL, FAIL, FAIL], "{label}: {}", rows["T12"]);
        assert_eq!(state(&rows, "T12"), "defect", "{label}");
        assert!(
            evidence(&rows, "T12")["error"]
                .as_str()
                .is_some_and(|error| !error.is_empty()),
            "{label}: {}",
            rows["T12"]
        );
    }
    let rows = t12_rows("doctor-t12-empty", "feature = []\n");
    assert_eq!(cells(&rows, "T12"), [FAIL, FAIL, FAIL], "{}", rows["T12"]);
    // One condition for each cell, all failing: the registry is what the other cells compare with, so they fail with it (the other
    // conditions are not put: nothing was compared).
    assert_eq!(
        conditions_of(&rows, "T12"),
        [
            ("configured", "registry.read.configured", FAIL),
            ("installed", "registry.read.installed", FAIL),
            ("invocation", "registry.read.invocation", FAIL),
        ]
        .map(|(c, id, r)| (c.to_string(), id.to_string(), r.to_string()))
    );
    assert_eq!(evidence(&rows, "T12")["features"], 0);
    assert!(evidence(&rows, "T12").get("error").is_none());
}

#[test]
fn t12_compares_what_each_feature_lists_with_the_clone_and_reports_each_difference_apart() {
    // `alpha` lists a file that is gone, a seed file (absent in the harness repository by design), a doctor item that does not exist and a prerequisite the clone lacks; `beta` has neither a doctor item nor cases.
    let registry = "[[feature]]\nid = \"alpha\"\nname = \"A\"\nrequires = [\"package.json\"]\nfiles = [\"README.md\", \"gone.md\"]\ntemplate_files = [\"seed.toml\"]\ndoctor = [\"T05\", \"T99\"]\n\n[[feature]]\nid = \"beta\"\nname = \"B\"\nfiles = [\"README.md\"]\ngaps = \"nothing checks it\"\n";
    let rows = t12_rows("doctor-t12-compare", registry);
    let found = evidence(&rows, "T12");
    // The file that is gone fails the installed cell, the unknown id and the unclaimed items fail the invocation cell, and the configured cell passes.
    assert_eq!(cells(&rows, "T12"), [PASS, FAIL, FAIL], "{}", rows["T12"]);
    // Each difference is its own condition: the gone file, the unknown id and the unclaimed items; the registry was read.
    assert_eq!(
        not_passed(&rows, "T12"),
        [
            ("installed".to_string(), "files.exist".to_string()),
            ("invocation".to_string(), "items.resolve".to_string()),
            ("invocation".to_string(), "items.claimed".to_string()),
        ]
    );
    assert_eq!(condition(&rows, "T12", "files.exist").unwrap().1, "alpha: gone.md");
    assert_eq!(condition(&rows, "T12", "items.resolve").unwrap().1, "alpha: T99");
    assert_eq!(condition(&rows, "T12", "registry.read.configured").unwrap().0, PASS);
    assert_eq!(strings(&found["missingFiles"]), ["alpha: gone.md"]);
    assert_eq!(strings(&found["absentSeed"]), ["alpha: seed.toml"]);
    assert_eq!(strings(&found["unknownItems"]), ["alpha: T99"]);
    assert!(!strings(&found["unclaimedItems"]).is_empty());
    assert!(!strings(&found["unclaimedItems"]).contains(&"T05".to_string()));
    // Each feature's own status: out of scope for the missing prerequisite, and no way of checking it for `beta`.
    assert_eq!(found["byFeature"]["alpha"]["status"], "skipped");
    assert_eq!(
        strings(&found["byFeature"]["alpha"]["missingRequires"]),
        ["package.json"]
    );
    assert_eq!(found["byFeature"]["beta"]["status"], "unverified");
    assert_eq!(found["byFeature"]["beta"]["gaps"], "nothing checks it");
    assert_eq!(found["tools"].get("package.json"), None);
    let remediation = rows["T12"]["remediation"].to_string();
    for needle in ["gone.md", "T99", "beta"] {
        assert!(remediation.contains(needle), "{needle}: {remediation}");
    }
    // Passing example for the installed cell: when the listed files exist it passes, whatever else the registry gets wrong.
    let present = registry.replace("\"gone.md\"", "\"Cargo.toml\"");
    let scratch = Scratch::new("doctor-t12-present");
    let rows = doctor(&harness_tree(
        &scratch,
        &[(FEATURES, &present), ("README.md", "# probe\n"), ("Cargo.toml", "x\n")],
    ));
    assert_eq!(cells(&rows, "T12"), [PASS, PASS, FAIL], "{}", rows["T12"]);
    assert!(strings(&evidence(&rows, "T12")["missingFiles"]).is_empty());
}

#[test]
fn t12_invocation_fails_for_a_doctor_id_that_resolves_to_nothing_even_when_every_item_is_listed() {
    // Passing example: the registry of this repository lists every doctor item, so the invocation cell passes in a clone that has it.
    let real = package_file(FEATURES);
    let rows = t12_rows("doctor-t12-listed", &real);
    assert_eq!(cell(&rows, "T12", "invocation"), PASS, "{}", rows["T12"]);
    assert!(strings(&evidence(&rows, "T12")["unclaimedItems"]).is_empty());
    // Every condition passes (the seven of the three cells), and the document lists them: T12 is skipped in a derived clone, which
    // has none of them.
    //
    // The files the registry lists are not in this clone, so a registry with the same doctor items and a file that is there is used.
    let items: Vec<&str> = real
        .lines()
        .filter(|line| line.starts_with("doctor = ["))
        .flat_map(|line| line.split('"').skip(1).step_by(2))
        .collect();
    let all = format!(
        "[[feature]]\nid = \"all\"\nname = \"A\"\nfiles = [\"README.md\"]\ndoctor = [{}]\n",
        items
            .iter()
            .map(|item| format!("\"{item}\""))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let rows = t12_rows("doctor-t12-all-pass", &all);
    assert_eq!(cells(&rows, "T12"), [PASS, PASS, PASS], "{}", rows["T12"]);
    let ids: Vec<(String, String)> = conditions_of(&rows, "T12")
        .into_iter()
        .map(|(cell, id, result)| {
            assert_eq!(result, PASS, "{id}");
            (cell, id)
        })
        .collect();
    assert_eq!(ids.len(), 7, "{ids:?}");
    let derived = Scratch::new("doctor-t12-listed-derived");
    let derived_rows = doctor(&git_tree(&derived, &[("README.md", "# probe\n")]));
    assert_eq!(state(&derived_rows, "T12"), "skipped");
    assert_listed_conditions("T12", &derived_rows, Some(&rows));
    // Failing example: one more feature lists an id that is no item. Nothing else changes, yet the cell fails and the id is named.
    let more = format!("{real}\n[[feature]]\nid = \"extra\"\nname = \"X\"\ndoctor = [\"T99\"]\n");
    let rows = t12_rows("doctor-t12-unknown-id", &more);
    assert_eq!(cell(&rows, "T12", "invocation"), FAIL, "{}", rows["T12"]);
    assert_eq!(strings(&evidence(&rows, "T12")["unknownItems"]), ["extra: T99"]);
    // From the clone where every condition passes, one more feature that lists an id that is no item drops only the condition of the
    // ids, with the id as its reason.
    let rows = t12_rows(
        "doctor-t12-drop-one",
        &format!("{all}\n[[feature]]\nid = \"extra\"\nname = \"X\"\ndoctor = [\"T99\"]\n"),
    );
    assert_eq!(
        not_passed(&rows, "T12"),
        [("invocation".to_string(), "items.resolve".to_string())]
    );
    assert_eq!(condition(&rows, "T12", "items.resolve").unwrap().1, "extra: T99");
    assert!(strings(&evidence(&rows, "T12")["unclaimedItems"]).is_empty());
}

#[test]
fn t12_fails_for_an_id_that_two_features_have_and_passes_when_the_ids_differ() {
    let registry = "[[feature]]\nid = \"config\"\nfiles = [\"README.md\"]\n\n[[feature]]\nid = \"config\"\nfiles = [\"README.md\"]\n";
    let rows = t12_rows("doctor-t12-duplicate", registry);
    assert_eq!(cell(&rows, "T12", "configured"), FAIL, "{}", rows["T12"]);
    assert_eq!(state(&rows, "T12"), "defect");
    assert_eq!(condition(&rows, "T12", "ids.unique").unwrap().1, "config");
    assert_eq!(strings(&evidence(&rows, "T12")["duplicateIds"]), ["config"]);
    assert!(rows["T12"]["remediation"].to_string().contains("config"));
    let distinct = registry.replacen("\"config\"", "\"config-file\"", 1);
    let rows = t12_rows("doctor-t12-distinct", &distinct);
    assert_eq!(cell(&rows, "T12", "configured"), PASS, "{}", rows["T12"]);
    assert!(strings(&evidence(&rows, "T12")["duplicateIds"]).is_empty());
}
