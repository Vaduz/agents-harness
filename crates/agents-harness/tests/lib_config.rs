//! Decision tables for reading the settings (`.config/agent-harness.toml`), the template, and the root of the target
//! clone (→ docs/decisions/architecture.md#rust-の依存は-serde_json-と-regex-だけを足す).
//!
//! The settings are placed in a temporary git clone and queried through the hidden subcommand `__config`. Checks that
//! the template, the defaults and the reading do not disagree with one another.
//! Failing and passing examples are kept in pairs.

mod common;

use std::fmt::Write as _;
use std::path::Path;

use common::{Scratch, git_tree, json_of, run_isolated, text, write};
use serde_json::{Value, json};

fn config(root: &Path, what: &str, env: &[(&str, String)]) -> Value {
    let done = run_isolated(root, &["__config", what], env);
    assert!(done.status.success(), "__config {what} failed");
    json_of(&done)
}

fn template(root: &Path) -> String {
    let done = run_isolated(root, &["__config", "template"], &[]);
    assert!(done.status.success());
    text(&done.stdout)
}

/// The settings with the template's comments removed (the leading `# ` of each line is removed; lines of only `#` and
/// description lines are dropped).
fn uncommented(template: &str) -> String {
    template
        .lines()
        .filter_map(|line| line.strip_prefix("# "))
        .filter(|line| line.starts_with('[') || line.contains(" = "))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn template_round_trips_to_defaults() {
    let scratch = Scratch::new("config-template");
    let root = git_tree(&scratch, &[]);
    let body = template(&root);
    assert!(
        body.lines().all(|line| line.is_empty() || line.starts_with('#')),
        "the template has a line that is not a comment"
    );
    let defaults = config(&root, "defaults", &[]);
    // Table keys (tables whose keys the user names) hold only the comment of the section heading.
    for (section, values) in defaults.as_object().unwrap() {
        for (name, value) in values.as_object().unwrap() {
            if value.is_object() && !["advisory", "git"].contains(&section.as_str()) {
                let heading = format!("# [{section}.{}]", name.to_lowercase());
                assert!(
                    body.lines().any(|line| line == heading),
                    "no section heading comment for the table key: {heading}"
                );
            }
        }
    }
    // With the comments removed, every value reads the same as its default (passing example).
    write(&root, ".config/agent-harness.toml", &uncommented(&body));
    let got = config(&root, "values", &[]);
    assert_eq!(
        got["warning"],
        json!(""),
        "a warning was reported with the uncommented template as settings"
    );
    assert_eq!(
        got["values"], defaults,
        "the values in the template comments differ from the defaults in the code"
    );
    let audit = config(&root, "audit", &[]);
    assert_eq!(
        (audit["unknown"].clone(), audit["unmapped"].clone()),
        (json!([]), json!([])),
        "{audit}"
    );
    // Changing one value makes it read differently from the default (failing example. The comparison is not in a form
    // that passes anything).
    write(
        &root,
        ".config/agent-harness.toml",
        &uncommented(&body).replace("max_items = 0", "max_items = 5"),
    );
    let changed = config(&root, "values", &[]);
    assert_eq!(changed["values"]["guard"]["MAX_ITEMS"], json!(5));
    assert_ne!(changed["values"], defaults);
}

// The note at the top of the template is rendered in the language of the settings (`[language] repository`) and is not
// changed by the environment. The key lines do not change with the language, so the English template also reads the
// same as in the round trip above.
#[test]
fn template_header_follows_the_repository_language() {
    let scratch = Scratch::new("config-template-en");
    let root = git_tree(&scratch, &[]);
    // A clone without settings is rendered in the default language (en since v2.0.0).
    let default = template(&root);
    write(&root, ".config/agent-harness.toml", "[language]\nrepository = \"ja\"\n");
    let ja = template(&root);
    write(&root, ".config/agent-harness.toml", "[language]\nrepository = \"en\"\n");
    let en = template(&root);
    assert_eq!(
        default, en,
        "the template of a clone without settings is not rendered in the default language (en)"
    );
    assert!(
        ja.starts_with("# エージェント共有設定の、このリポジトリ固有の値。"),
        "{ja}"
    );
    assert!(
        en.starts_with("# Values of the shared agent settings that are specific to this repository."),
        "{en}"
    );
    assert!(
        en.lines().all(|line| line.is_empty() || line.starts_with('#')),
        "the English template has a line that is not a comment"
    );
    // The form read with the comments removed (section headings and key lines) does not change with the language.
    assert_eq!(uncommented(&en), uncommented(&ja));
    // Even if the environment (display language) is changed, the language of the settings is kept.
    let done = run_isolated(
        &root,
        &["__config", "template"],
        &[("AGENTS_HARNESS_LANG", "ja".to_string())],
    );
    assert_eq!(
        text(&done.stdout),
        en,
        "the display language changed the header comment of the template"
    );
    write(&root, ".config/agent-harness.toml", "[language]\nrepository = \"ja\"\n");
    let done = run_isolated(
        &root,
        &["__config", "template"],
        &[("AGENTS_HARNESS_LANG", "en".to_string())],
    );
    assert_eq!(
        text(&done.stdout),
        ja,
        "the display language changed the header comment of the template"
    );
}

#[test]
fn missing_and_broken_config_fall_back_to_defaults() {
    let scratch = Scratch::new("config-missing");
    let root = git_tree(&scratch, &[]);
    let defaults = config(&root, "defaults", &[]);
    let path = root.join(".config/agent-harness.toml").display().to_string();
    let got = config(&root, "values", &[]);
    assert_eq!(
        got["warning"],
        json!(format!(
            "{path} が無いので、エージェントの設定は既定値を使っている（リポジトリ固有の規則は適用されない）。"
        ))
    );
    assert_eq!(got["values"], defaults);
    assert_eq!(config(&root, "audit", &[])["exists"], json!(false));

    write(&root, ".config/agent-harness.toml", "[guard]\nmax_items = \n");
    let got = config(&root, "values", &[]);
    let warning = got["warning"].as_str().unwrap();
    assert!(warning.starts_with(&format!("{path} を読めない（")), "{warning}");
    assert!(
        warning.ends_with("TOML の書き方が合わない（2 行 13 列））。エージェント設定は既定値で動いている。"),
        "{warning}"
    );
    assert_eq!(got["values"], defaults);
}

#[test]
fn values_coerce_to_default_types() {
    let scratch = Scratch::new("config-coerce");
    let root = git_tree(&scratch, &[]);
    write(
        &root,
        ".config/agent-harness.toml",
        r#"
[guard]
max_items = true
docs = "x"
required_limits = { scan = ["--limit"], other = "n" }
bare_runners = "ab"

[advisory.format]
extensions = ["ts", "md", "ts"]

[advisory.lint]
max_files = 2.5

[git]
forbid_add_all = "yes"

[git.pre_commit]
steps = ["docs", "markup"]

[node]
enabled = false
checks = { exports = 1 }

[docs]
index = 3
"#,
    );
    let got = config(&root, "values", &[]);
    let values = &got["values"];
    // Values whose written types match are accepted (nested paths; sets are sorted; arrays of tables keep their order;
    // strings are per character; tables are per key).
    assert_eq!(values["advisory"]["FORMAT_EXTENSIONS"], json!(["md", "ts"]));
    assert_eq!(values["git"]["PRE_COMMIT_STEPS"], json!(["docs", "markup"]));
    assert_eq!(
        values["guard"]["REQUIRED_LIMITS"],
        json!({"scan": ["--limit"], "other": "n"})
    );
    assert_eq!(values["guard"]["BARE_RUNNERS"], json!(["a", "b"]));
    assert_eq!(values["node"]["ENABLED"], json!("false"));
    assert_eq!(values["node"]["CHECKS"], json!(["exports"]));
    // Values whose types do not match fall back to the default, and the reason is added to warning (separated by a
    // middle dot within a section, and by a space between sections).
    assert_eq!(values["guard"]["MAX_ITEMS"], json!(0));
    assert_eq!(values["docs"]["INDEX"], json!("AGENTS.md"));
    assert_eq!(
        got["warning"],
        json!(
            "guard.docs の型が違う（表（table）で書く）・guard.max_items の型が違う（整数で書く） \
             advisory.lint.max_files の型が違う（整数で書く） git.forbid_add_all の型が違う（bool で書く） \
             docs.index の型が違う（str で書く）"
        )
    );
    assert_eq!(got["written"]["guard"], json!(true));
    assert_eq!(got["written"]["session"], json!(false));
}

#[test]
fn tristate_and_unknown_keys() {
    let scratch = Scratch::new("config-tristate");
    let root = git_tree(&scratch, &[]);
    write(
        &root,
        ".config/agent-harness.toml",
        "[node]\nenabled = \"maybe\"\n\n[docs]\nnonsense = 1\n\n[advisory.format]\ncommand = [\"x\"]\nnoise = 1\n",
    );
    let got = config(&root, "values", &[]);
    assert_eq!(got["values"]["node"]["ENABLED"], json!("auto"));
    assert_eq!(
        got["warning"],
        json!("node.enabled は true / false / \"auto\" のどれか")
    );
    let audit = config(&root, "audit", &[]);
    assert_eq!(audit["unknown"], json!(["advisory.format.noise", "docs.nonsense"]));
    assert_eq!(audit["sections"], json!(["advisory", "docs", "node"]));
    assert_eq!(audit["exists"], json!(true));
}

#[test]
fn root_is_the_worktree_top_or_the_project() {
    let scratch = Scratch::new("config-root");
    let root = git_tree(&scratch, &[("sub/dir/x.txt", "x")]);
    let got = config(&root.join("sub/dir"), "root", &[]);
    assert_eq!(
        got["root"],
        json!(root.display().to_string()),
        "the top level of the clone even when launched from a subdirectory"
    );
    assert_eq!(got["declares_harness"], json!(false));
    assert_eq!(
        got["ledger"],
        json!(root.join(".agents/harness/harness-template.toml").display().to_string())
    );

    // If cwd is inside the clone of CLAUDE_PROJECT_DIR, that clone (even inside a nested git clone).
    let nested = root.join("sub/inner");
    std::fs::create_dir_all(&nested).unwrap();
    common::git(&nested, &["init", "-q", "."]);
    let project = vec![("CLAUDE_PROJECT_DIR", root.display().to_string())];
    assert_eq!(
        config(&nested, "root", &project)["root"],
        json!(root.display().to_string())
    );
    assert_eq!(
        config(&nested, "root", &[])["root"],
        json!(nested.display().to_string()),
        "the nearest clone when nothing is declared"
    );

    // The harness repository (distinguished by the name in crates/agents-harness/Cargo.toml) holds
    // the ledger inside the package. The name in pyproject.toml at the root is not looked at.
    write(&root, "pyproject.toml", "[project]\nname = \"agents-harness\"\n");
    assert_eq!(config(&root, "root", &[])["declares_harness"], json!(false));
    write(&root, common::HARNESS_MARKER, "[package]\nname = \"agents-harness\"\n");
    let got = config(&root, "root", &[]);
    assert_eq!(got["declares_harness"], json!(true));
    assert_eq!(
        got["ledger"],
        json!(
            root.join("src/agents_harness/harness-template.toml")
                .display()
                .to_string()
        )
    );
    write(&root, common::HARNESS_MARKER, "[package]\nname = \"other\"\n");
    assert_eq!(config(&root, "root", &[])["declares_harness"], json!(false));
}

/// Tables written by the user come out in the output in the order written (toml's preserve_order). With 2 settings that differ in the order written, the evidence tables of doctor's C21 and T06
/// (`[docs.exempt]` and `[docs.markup_exempt]`) each come out in the order written. Reading the JSON back loses the
/// order, so it is checked with the standard output string.
#[test]
fn tables_appear_in_the_written_order() {
    for keys in [["z.md", "m.md", "a.md"], ["a.md", "m.md", "z.md"]] {
        let scratch = Scratch::new("config-order");
        let root = git_tree(&scratch, &[("README.md", "# r\n")]);
        let mut rows = String::new();
        for key in keys {
            let _ = writeln!(rows, "\"{key}\" = \"理由\"");
        }
        write(
            &root,
            ".config/agent-harness.toml",
            &format!("[docs.exempt]\n{rows}\n[docs.markup_exempt]\n{rows}"),
        );
        let stdout = text(&run_isolated(&root, &["doctor", "--json"], &[]).stdout);
        let blocks: Vec<&str> = stdout
            .split("\"exempt\": {")
            .skip(1)
            .map(|rest| rest.split('}').next().unwrap_or(""))
            .collect();
        assert!(
            blocks.len() >= 2,
            "the two exempt tables of the evidence are not in the output: {stdout}"
        );
        for block in blocks {
            let at: Vec<usize> = keys
                .iter()
                .map(|key| block.find(&format!("\"{key}\"")).unwrap_or(usize::MAX))
                .collect();
            assert!(
                at.windows(2).all(|pair| pair[0] < pair[1]),
                "the table is not output in the written order {keys:?}: {block}"
            );
        }
    }
}

// A settings file that exists but cannot be read (here a directory) is told by the kind of the failure, in the display
// language, and the settings run with the defaults.
#[test]
fn an_unreadable_config_is_told_by_the_kind_of_the_failure() {
    let scratch = Scratch::new("config-unreadable");
    let root = git_tree(&scratch, &[]);
    let defaults = config(&root, "defaults", &[]);
    let path = root.join(".config/agent-harness.toml");
    std::fs::create_dir_all(&path).expect("directory");
    let got = config(&root, "values", &[]);
    assert_eq!(
        got["warning"],
        json!(format!(
            "{} はディレクトリ。エージェント設定は既定値で動いている。",
            path.display()
        ))
    );
    assert_eq!(got["values"], defaults);
}
