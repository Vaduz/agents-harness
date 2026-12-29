//! T08 No repository-specific values in deny messages.
//!
//! The executable bundles the .rs files under src/hooks/. In a clone in the harness form, it reads the table of the
//! executable running doctor; in a derived clone, it has the binary in the pinned version's location output the table
//! with `__hooks literals`. The table also holds rows for the translations of the hook messages (The translation file is the one messages.toml).

use std::fs;
use std::path::Path;

use super::support::*;
use crate::common::*;
use serde_json::Value;

/// The file that holds the translations of the hook messages (the one that puts translation rows in the table).
const HOOK_TRANSLATIONS: &str = "src/agents_harness/locales/en/messages.toml";

/// The number of files T08 reads: the number of .rs files under src/hooks/ in this repository (should equal the bundled
/// number), plus the translation file.
fn t08_files_on_disk() -> u64 {
    fn count(dir: &Path) -> u64 {
        fs::read_dir(dir)
            .expect("hooks directory")
            .map(|entry| entry.expect("hooks directory").path())
            .map(|path| {
                if path.is_dir() {
                    count(&path)
                } else {
                    u64::from(path.extension().is_some_and(|ext| ext == "rs"))
                }
            })
            .sum()
    }
    count(&repo_root().join("crates/agents-harness/src/hooks")) + 1
}

// A clone in the harness form: reads the table bundled in the executable running doctor, and passes because there are no
// ADR numbers. The number of files read is the number of .rs files under src/hooks/ plus the translation file. Failing
// example: a derived clone with no version pin has no location, so the installed cell is fail and the invocation cell is
// null (not checked; the chain of the fail).
#[test]
fn t08_harness_tree_reads_its_own_table() {
    let scratch = Scratch::new("doctor-t08-harness");
    let rows = doctor(&harness_tree(&scratch, &[]));
    assert_eq!(cells(&rows, "T08"), [PASS, PASS, PASS], "{}", evidence(&rows, "T08"));
    let found = evidence(&rows, "T08");
    assert_eq!(found["scanned"].as_u64(), Some(t08_files_on_disk()), "{found}");
    assert!(strings(&found["hits"]).is_empty(), "{found}");
    assert!(
        found["hookCode"]
            .as_str()
            .is_some_and(|code| code.starts_with("同梱した hook の本体（") && code.contains("harness")),
        "{found}"
    );
    let bare = Scratch::new("doctor-t08-bare");
    let rows = doctor(&git_tree(&bare, &[("README.md", "# probe\n")]));
    assert_eq!(
        cells(&rows, "T08"),
        [PASS, FAIL, UNCHECKED],
        "{}",
        evidence(&rows, "T08")
    );
    assert_eq!(state(&rows, "T08"), "defect");
    assert!(evidence(&rows, "T08")["notCheckedHere"]["invocation"].is_string());
    assert_eq!(evidence(&rows, "T08")["scanned"], 0);
    assert!(evidence(&rows, "T08")["hookCode"].is_string());
    assert!(cell(&rows, "T08", "remediation").contains(".config/mise/conf.d/agents-harness.toml が無い"));
}

/// The body with which the location's fake version answers `__hooks literals` (2 rows. The first is line 7 of `file`
/// and its content is `text`). It does not answer other arguments.
fn literals_answer(file: &str, text: &str) -> String {
    format!(
        "if [ \"$1\" = __hooks ] && [ \"$2\" = literals ]; then\n  cat <<'EOF'\n[{{\"file\": \"{file}\", \"line\": 7, \"text\": \"{text}\"}}, {{\"file\": \"crates/agents-harness/src/hooks/util.rs\", \"line\": 3, \"text\": \"ok\"}}]\nEOF\n  exit 0\nfi\nexit 2"
    )
}

/// The file of the first row, the hook body, in the fake version's table.
const GIT_RS: &str = "crates/agents-harness/src/hooks/guard/git.rs";

// A derived clone: reads the table of the binary in the pinned version's location. Passing example: a location holding
// the built binary (the number of files read is the same as in the harness form). Failing example: the location's table
// has an ADR number (fake version). If the location's binary does not answer (exit code 1, prints nothing), the
// installed cell is fail and the invocation cell is null (not checked), and the way to reinstall is shown.
#[test]
fn t08_derived_tree_reads_the_place_binary() {
    let Some(mise) = ClosedMise::new("doctor-t08-derived") else {
        eprintln!("no mise, so the T08 derived-clone set is not run");
        return;
    };
    mise.install(VERSION);
    let tree = DerivedTree::build(&mise, VERSION);
    let t08 = || rows_of(&tree.run(None, &["doctor", "--json"]));
    let rows = t08();
    assert_eq!(cells(&rows, "T08"), [PASS, PASS, PASS], "{}", evidence(&rows, "T08"));
    let found = evidence(&rows, "T08");
    assert_eq!(found["scanned"].as_u64(), Some(t08_files_on_disk()), "{found}");
    let placed = mise.place(VERSION).join("harness").display().to_string();
    assert_eq!(found["hookCode"], format!("同梱した hook の本体（{placed}）"));
    // The fake version answers after reading all of standard input (an item that launches a hook writes the payload to
    // standard input, so if it ends without reading, doctor may stop with SIGPIPE).
    let fake = mise.scratch.path.join("fake");
    let place = |body: &str| {
        let script = fake_bin(&fake, "harness", &format!("cat >/dev/null\n{body}"));
        mise.install_exe(VERSION, &script)
    };
    // Passing example (fake version): a table with no ADR number. The number of files read is the number of files that
    // appear in the table.
    place(&literals_answer(GIT_RS, "行き先は [guard.docs] から取得する"));
    let rows = t08();
    assert_eq!(cells(&rows, "T08"), [PASS, PASS, PASS], "{}", evidence(&rows, "T08"));
    assert_eq!(evidence(&rows, "T08")["scanned"], 2);
    // Failing example: a message with an ADR number. The same for a literal in the hook body and for a translation row.
    for (file, text) in [(GIT_RS, "ADR 0042 を見る"), (HOOK_TRANSLATIONS, "see ADR 0042")] {
        place(&literals_answer(file, text));
        let rows = t08();
        assert_eq!(
            cells(&rows, "T08"),
            [PASS, PASS, FAIL],
            "{file}: {}",
            evidence(&rows, "T08")
        );
        assert_eq!(strings(&evidence(&rows, "T08")["hits"]), [format!("{file}:7")]);
        // The condition that fails is the scan, with the places as the reason; the table was read.
        assert_eq!(
            condition(&rows, "T08", "deny.no_adr_number"),
            Some((FAIL.to_string(), format!("{file}:7")))
        );
        assert_eq!(
            condition(&rows, "T08", "hook_table.read").map(|c| c.0),
            Some(PASS.to_string())
        );
        assert!(cell(&rows, "T08", "remediation").contains("[guard.docs] から取得する"));
    }
    // A binary in the location that does not answer (exit code 1, and exit 0 with no output).
    for (body, why) in [
        ("exit 1", "__hooks literals が終了コード 1 で終わった"),
        ("exit 0", "__hooks literals の出力が、想定した JSON ではない"),
    ] {
        place(body);
        let rows = t08();
        assert_eq!(
            cells(&rows, "T08"),
            [PASS, FAIL, UNCHECKED],
            "{body}: {}",
            evidence(&rows, "T08")
        );
        assert_eq!(evidence(&rows, "T08")["scanned"], 0);
        assert_eq!(
            evidence(&rows, "T08")["hookCode"],
            format!("同梱した hook の本体（{placed}）")
        );
        // Not read: the first condition fails, and the scan is not checked, with its reason.
        assert_eq!(
            condition(&rows, "T08", "hook_table.read").map(|c| c.0),
            Some(FAIL.to_string())
        );
        let (outcome, reason) = condition(&rows, "T08", "deny.no_adr_number").expect("condition");
        assert_eq!(outcome, UNCHECKED);
        assert!(reason.contains("「実体」が fail"), "{reason}");
        let remediation = cell(&rows, "T08", "remediation");
        assert!(
            remediation.contains(why) && remediation.ends_with("でインストールし直す"),
            "{body}: {remediation}"
        );
    }
}

// The evidence of the T rows of a derived clone does not point to locations in the harness repository
// (src/agents_harness/…).
#[test]
fn derived_evidence_does_not_name_harness_places() {
    fn places(value: &Value, keys: &mut Vec<String>, found: &mut Vec<String>) {
        match value {
            Value::Object(map) => {
                for (key, inner) in map {
                    keys.push(key.clone());
                    places(inner, keys, found);
                    keys.pop();
                }
            }
            Value::Array(items) => items.iter().for_each(|inner| places(inner, keys, found)),
            Value::String(text) if text.contains("src/agents_harness/") => found.push(keys.join("/")),
            _ => {}
        }
    }

    let rows = node_rows(Some("[\"exports\"]"));
    let mut found = Vec::new();
    for (id, row) in &rows {
        if id.starts_with('T') || NODE_ITEMS.contains(&id.as_str()) {
            let mut keys = vec![id.clone()];
            places(&row["evidence"], &mut keys, &mut found);
        }
    }
    assert!(
        found.is_empty(),
        "evidence points to a location in the harness repository: {found:?}"
    );
}
