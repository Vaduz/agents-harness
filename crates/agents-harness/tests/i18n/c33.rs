//! Decision table for the C33 item of `doctor` (the settings field and the pin variable that is not used).

use crate::common::*;
use crate::{c33, json_rows, run_lang, tree};
use serde_json::Value;
use std::path::Path;

fn c33_cells(root: &Path, env: &[(&str, &str)]) -> (Vec<String>, Value) {
    let rows = json_rows(&run_lang(root, &["doctor", "--json"], env));
    let row = c33(&rows).clone();
    let cells = ["configured", "installed", "invocation"]
        .iter()
        .map(|cell| row[*cell].as_str().unwrap_or("null").to_string())
        .collect();
    (cells, row)
}

// The settings field of C33: ja / en that was written is pass, unwritten is pass too (the default language is in effect,
// with guidance), an unknown value is fail (with a fix). The fields for the entity and the behavior look at the bundled
// translations, so they are pass on any clone.
#[test]
fn c33_reads_the_repository_setting() {
    for (label, config, want) in [
        ("ja", Some("[language]\nrepository = \"ja\"\n"), "pass"),
        ("en", Some("[language]\nrepository = \"en\"\n"), "pass"),
        ("none", None, "pass"),
        ("fr", Some("[language]\nrepository = \"fr\"\n"), "fail"),
        ("int", Some("[language]\nrepository = 1\n"), "fail"),
    ] {
        let scratch = Scratch::new(&format!("i18n-c33-{label}"));
        let root = tree(&scratch, config);
        let (cells, row) = c33_cells(&root, &[("LANG", "C.UTF-8")]);
        assert_eq!(cells, [want, "pass", "pass"], "{label}: {row}");
        let remediation = row["remediation"].as_str().unwrap_or("");
        // The guidance is given when the setting is unwritten or wrong, not when it is written well.
        assert_eq!(
            remediation.contains("[language] repository"),
            label != "ja" && label != "en",
            "{label}: {remediation}"
        );
    }
}

// The value of the pin variable that does not indicate a language is not used, and is left in the evidence of C33.
#[test]
fn c33_reports_an_ignored_harness_value() {
    let scratch = Scratch::new("i18n-c33-ignored");
    let root = tree(&scratch, None);
    let (_, row) = c33_cells(&root, &[(LANG_ENV, "fr"), ("LC_ALL", "en_US.UTF-8")]);
    assert_eq!(row["evidence"]["ignoredEnv"], format!("{LANG_ENV}=fr"));
    assert_eq!(row["evidence"]["display"], "en");
    let (_, row) = c33_cells(&root, &[(LANG_ENV, "en")]);
    assert!(row["evidence"].get("ignoredEnv").is_none(), "{row}");
}
