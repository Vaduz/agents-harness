//! T09 Default values shown by the comments in the distributed settings.

use super::support::*;
use crate::common::*;

fn t09_rows(body: &str) -> Rows {
    let scratch = Scratch::new("doctor-t09");
    let root = git_tree(&scratch, &[(CONFIG, body)]);
    doctor(&root)
}

/// Passing example: `body` as is passes all 3 cells. Failing example (the pair): with one default value shifted the invocation cell fails and names it. The name is the name in the table of default
/// values, and the value is in the form of Python's repr.
fn assert_passes_and_shifted_default_fails(body: &str) {
    let rows = t09_rows(body);
    assert_eq!(cells(&rows, "T09"), [PASS, PASS, PASS], "{}", evidence(&rows, "T09"));
    let rows = t09_rows(&comment_set(body, "max_items = 0", "max_items = 5"));
    assert_eq!(cell(&rows, "T09", "invocation"), FAIL);
    assert_eq!(
        strings(&evidence(&rows, "T09")["mismatched"]),
        ["guard.MAX_ITEMS: コメント=5 / コード=0"]
    );
}

#[test]
fn t09_template_passes_and_shifted_default_fails() {
    let scratch = Scratch::new("doctor-t09-template");
    let body = template(&scratch);
    assert_passes_and_shifted_default_fails(&body);
}

#[test]
fn t09_lists_its_conditions_and_names_the_one_that_fails() {
    // Passing example: the distributed form as is has the five conditions of the three cells, all `pass`, and the document lists them
    // (the conditions of a clone that has declined the settings unit are not required: only that clone has them). Failing example: one
    // default shifted fails only the condition of the defaults, with the key in its reason; the others keep `pass`.
    let scratch = Scratch::new("doctor-t09-conditions");
    let body = template(&scratch);
    let rows = t09_rows(&body);
    let ids: Vec<(String, String)> = conditions_of(&rows, "T09")
        .into_iter()
        .map(|(cell, id, result)| {
            assert_eq!(result, PASS, "{id}");
            (cell, id)
        })
        .collect();
    let want = [
        ("configured", "config.readable"),
        ("installed", "installed.file_ready"),
        ("installed", "commented.parses"),
        ("invocation", "invocation.commented_ready"),
        ("invocation", "defaults.agree"),
    ];
    assert_eq!(ids, want.map(|(c, id)| (c.to_string(), id.to_string())));
    assert_listed_conditions("T09", &rows, None);
    let rows = t09_rows(&comment_set(&body, "max_items = 0", "max_items = 5"));
    assert_eq!(
        not_passed(&rows, "T09"),
        [("invocation".to_string(), "defaults.agree".to_string())]
    );
    assert!(
        condition(&rows, "T09", "defaults.agree")
            .unwrap()
            .1
            .contains("guard.MAX_ITEMS")
    );
    // A line of the comments that cannot be read as TOML fails the installed cell by its own condition and the invocation cell by the
    // prerequisite (the defaults are not compared, so that condition is not put); a settings file that is absent is `missing` in the
    // configured cell and the other two are not checked, each with the reason.
    let broken = format!("{body}\n# [guard]\n# max_items = 1\n# max_items = 2\n");
    let rows = t09_rows(&broken);
    assert_eq!(cells(&rows, "T09"), [PASS, FAIL, FAIL], "{}", rows["T09"]);
    assert_eq!(
        not_passed(&rows, "T09"),
        [
            ("installed".to_string(), "commented.parses".to_string()),
            ("invocation".to_string(), "invocation.commented_ready".to_string())
        ]
    );
    assert!(condition(&rows, "T09", "defaults.agree").is_none());
    let scratch = Scratch::new("doctor-t09-conditions-absent");
    let rows = doctor(&git_tree(&scratch, &[("README.md", "# probe\n")]));
    assert_eq!(cells(&rows, "T09"), [MISSING, UNCHECKED, UNCHECKED]);
    assert_eq!(
        conditions_of(&rows, "T09"),
        [
            ("configured", "config.readable", MISSING),
            ("installed", "installed.file_ready", "null"),
            ("invocation", "invocation.commented_ready", "null"),
        ]
        .map(|(c, id, r)| (c.to_string(), id.to_string(), r.to_string()))
    );
    assert!(
        condition(&rows, "T09", "installed.file_ready")
            .unwrap()
            .1
            .contains(CONFIG)
    );
}

#[test]
fn t09_of_a_clone_that_declined_the_settings_unit_lists_the_conditions_only_that_clone_has() {
    // The conditions of a clone that declined the settings unit (`Reach::When`): the settings and the installed cell have nothing to
    // check, and the invocation cell asks that no written key has the default value. A written default fails only that condition,
    // with the key in its reason; the conditions of the distributed form are not in the row.
    let kept = t09_declined_rows(&declined_config("[session]\nformat = \"{root}\"\n"), DECLINED_CONFIG);
    assert_eq!(
        conditions_of(&kept, "T09"),
        [
            ("configured", "declined.configured.fixed", PASS),
            ("installed", "declined.installed.fixed", PASS),
            ("invocation", "declined.no_default_copy", PASS),
        ]
        .map(|(c, id, r)| (c.to_string(), id.to_string(), r.to_string()))
    );
    let config = declined_config("[session]\nformat = \"{root}-{id}\"\n\n[docs]\nenabled = true\n");
    let rows = t09_declined_rows(&config, DECLINED_CONFIG);
    assert_eq!(
        not_passed(&rows, "T09"),
        [("invocation".to_string(), "declined.no_default_copy".to_string())]
    );
    let (_, reason) = condition(&rows, "T09", "declined.no_default_copy").unwrap();
    assert!(
        reason.contains("session.format") && reason.contains("docs.enabled"),
        "{reason}"
    );
    assert!(condition(&rows, "T09", "config.readable").is_none());
}

// Even for the template of a clone whose language setting is en (the header note is in English), the T09 check is the
// same (the header note comes before the first section heading, so it is not picked up). The
// language line is the form where the comment was removed and en written (an operation the user performs).
#[test]
fn t09_english_header_is_not_read() {
    let scratch = Scratch::new("doctor-t09-en");
    write(&scratch.path, CONFIG, "[language]\nrepository = \"en\"\n");
    let body = template(&scratch);
    assert!(
        body.starts_with("# Values of the shared agent settings that are specific to this repository."),
        "{body}"
    );
    // The language line of the all-comment template shows the default value of the code (en since v2.0.0).
    let old = "# [language]\n# repository = \"en\"\n";
    assert!(body.contains(old), "{body}");
    let body = body.replacen(old, "[language]\nrepository = \"en\"\n", 1);
    // The distributed form as is (the form with only the language line written).
    assert_passes_and_shifted_default_fails(&body);
}

// A missing line or table heading is not a gap of the clone (the default in the code is in effect): all 3 cells pass and
// the lines to add are in the remediation. A shifted value is the failing example (t09_template_passes_and_shifted_default_fails).
#[test]
fn t09_missing_line_and_table_are_a_hint_not_a_gap() {
    let scratch = Scratch::new("doctor-t09-missing");
    let body = template(&scratch);
    let rows = t09_rows(&comment_drop(&body, "max_items = 0"));
    assert_eq!(cells(&rows, "T09"), [PASS, PASS, PASS]);
    assert_eq!(state(&rows, "T09"), "implemented");
    assert!(!cell(&rows, "T09", "remediation").is_empty());
    assert!(strings(&evidence(&rows, "T09")["missingLines"]).contains(&"guard.max_items".to_string()));
    let rows = t09_rows(&comment_drop(&body, "[docs.script_placeholders]"));
    assert_eq!(cells(&rows, "T09"), [PASS, PASS, PASS]);
    assert!(!cell(&rows, "T09", "remediation").is_empty());
    assert!(strings(&evidence(&rows, "T09")["missingTables"]).contains(&"docs.script_placeholders".to_string()));
}

const RECORD: &str = ".config/agent-harness-template.toml";

const DECLINED_CONFIG: &str = "version = \"v0.0.0\"\napplied = []\ndeclined = [\"config\", \"readme\"]\n\n[files]\n";

const APPLIED_CONFIG: &str = "version = \"v0.0.0\"\napplied = [\"config\"]\ndeclined = [\"readme\"]\n\n[files]\n";

/// The settings of a clone that declined the settings unit: prose comments, and the keys the user wrote.
fn declined_config(keys: &str) -> String {
    format!(
        "# この clone は設定の雛形を使わない。キーの一覧と既定値はコードが正本。\n# session の format = \"x\" は例。\n{keys}"
    )
}

fn t09_declined_rows(config: &str, record: &str) -> Rows {
    let scratch = Scratch::new("doctor-t09-declined");
    let root = git_tree(&scratch, &[(CONFIG, config), (RECORD, record)]);
    doctor(&root)
}

// A clone that declined the settings unit is judged by one case only: a written key whose value is the same as the
// default in the code (named in the guidance). `[language] repository` is left out because the rule writes it even
// when it is the same as the default.
#[test]
fn t09_declined_config_fails_only_for_written_default() {
    // Failing example: two keys written with the default value (and `repository`, which is left out).
    let config = declined_config(
        "[session]\nformat = \"{root}-{id}\"\n\n[docs]\nenabled = true\n\n[language]\nrepository = \"en\"\n",
    );
    let rows = t09_declined_rows(&config, DECLINED_CONFIG);
    assert_eq!(cells(&rows, "T09"), [PASS, PASS, FAIL], "{}", evidence(&rows, "T09"));
    assert_eq!(
        strings(&evidence(&rows, "T09")["sameAsDefault"]),
        ["session.format", "docs.enabled"]
    );
    let remediation = cell(&rows, "T09", "remediation");
    assert!(
        remediation.contains("session.format")
            && remediation.contains("docs.enabled")
            && !remediation.contains("language"),
        "{remediation}"
    );
    // Passing examples: a value that differs from the default, the written lines removed, only `repository`, and only
    // prose comments. None of them is fail, and the missing lines and tables are not asked for.
    for config in [
        declined_config("[session]\nformat = \"{root}\"\n\n[docs]\nenabled = false\n"),
        declined_config("[session]\nrename = false\n"),
        declined_config("[language]\nrepository = \"en\"\n"),
        declined_config(""),
    ] {
        let rows = t09_declined_rows(&config, DECLINED_CONFIG);
        assert_eq!(
            cells(&rows, "T09"),
            [PASS, PASS, PASS],
            "{config}: {}",
            evidence(&rows, "T09")
        );
    }
    // A missing settings file is not judged here either (the cells pass: a clone that declined the settings unit does not
    // use the distributed form).
    let scratch = Scratch::new("doctor-t09-declined-nofile");
    let root = git_tree(&scratch, &[(RECORD, DECLINED_CONFIG)]);
    let rows = doctor(&root);
    assert_eq!(cells(&rows, "T09"), [PASS, PASS, PASS], "{}", evidence(&rows, "T09"));
}

// The judgment does not change for a clone that did not decline the settings unit and for the harness repository: the
// same file gets the hint for the missing lines (all pass, with the lines to add in the remediation) for the former, and
// the harness repository does not use the declined path.
#[test]
fn t09_not_declined_keeps_the_distributed_form_judgment() {
    let config = declined_config("[session]\nformat = \"{root}-{id}\"\n");
    let rows = t09_declined_rows(&config, APPLIED_CONFIG);
    assert_eq!(cells(&rows, "T09"), [PASS, PASS, PASS], "{}", evidence(&rows, "T09"));
    assert!(!cell(&rows, "T09", "remediation").is_empty());
    assert!(evidence(&rows, "T09").get("declined").is_none());
    let scratch = Scratch::new("doctor-t09-declined-none");
    let root = git_tree(&scratch, &[(CONFIG, &config)]);
    let rows = doctor(&root);
    assert_eq!(cells(&rows, "T09"), [PASS, PASS, PASS], "{}", evidence(&rows, "T09"));
    assert!(!cell(&rows, "T09", "remediation").is_empty());
    let scratch = Scratch::new("doctor-t09-declined-harness");
    let root = harness_tree(&scratch, &[(CONFIG, &config), (RECORD, DECLINED_CONFIG)]);
    let rows = doctor(&root);
    assert_eq!(cells(&rows, "T09"), [PASS, PASS, PASS], "{}", evidence(&rows, "T09"));
    assert!(!cell(&rows, "T09", "remediation").is_empty());
    assert!(evidence(&rows, "T09").get("declined").is_none());
}

/// Drops the comment lines of `lines` from the template.
fn comment_drop_all(body: &str, lines: &[&str]) -> String {
    lines
        .iter()
        .fold(body.to_string(), |body, line| comment_drop(&body, line))
}

const T09_THREE_LINES: [&str; 3] = ["max_items = 0", "ignore_path = \"\"", "max_files = 20"];

const T09_FOUR_TABLES: [&str; 4] = [
    "[docs.exempt]",
    "[docs.exempt_dirs]",
    "[docs.path_placeholders]",
    "[docs.script_placeholders]",
];

// The guidance for missing lines and section headings states the count and the sections, and lists all of them up to 3.
#[test]
fn t09_three_missing_lines_are_all_listed_with_sections() {
    let scratch = Scratch::new("doctor-t09-three");
    let body = template(&scratch);
    let rows = t09_rows(&comment_drop_all(&body, &T09_THREE_LINES));
    assert_eq!(cells(&rows, "T09"), [PASS, PASS, PASS]);
    assert_eq!(
        cell(&rows, "T09", "remediation"),
        "コードの既定値にあって、配布する設定ファイルに行が無いキーが 3 件ある（3 セクション。バージョンアップで増えた分）。追加する行: \
         [guard] # max_items = <既定値>・[advisory.format] # ignore_path = <既定値>・[advisory.lint] # max_files = <既定値>"
    );
    let rows = t09_rows(&comment_drop(&body, "[docs.script_placeholders]"));
    assert_eq!(
        cell(&rows, "T09", "remediation"),
        "既定値がテーブルのキーのうち、配布する設定ファイルにセクションの見出しが無いものが 1 件ある。追加する行: # [docs.script_placeholders]"
    );
}

// For 4 or more, it shows the count, the number of sections and the first 3, and points to the list in evidence for the
// full set. The English translation has the same form.
#[test]
fn t09_many_missing_lines_point_to_evidence() {
    let scratch = Scratch::new("doctor-t09-many");
    let body = template(&scratch);
    let mut lines = T09_THREE_LINES.to_vec();
    lines.extend(["id_chars = 8", "role_format = \"{root}-{role}-{id}\""]);
    lines.extend(T09_FOUR_TABLES);
    let body = comment_drop_all(&body, &lines);
    let root = git_tree(&scratch, &[(CONFIG, &body)]);
    let rows = doctor(&root);
    assert_eq!(cells(&rows, "T09"), [PASS, PASS, PASS]);
    assert_eq!(strings(&evidence(&rows, "T09")["missingLines"]).len(), 5);
    assert_eq!(strings(&evidence(&rows, "T09")["missingTables"]).len(), 4);
    assert_eq!(
        cell(&rows, "T09", "remediation"),
        "既定値がテーブルのキーのうち、配布する設定ファイルにセクションの見出しが無いものが 4 件ある（全件は doctor --json の evidence の missingTables）。\
         追加する行の先頭の 3 件: # [docs.exempt]・# [docs.exempt_dirs]・# [docs.path_placeholders]。\
         コードの既定値にあって、配布する設定ファイルに行が無いキーが 5 件ある（4 セクション。バージョンアップで増えた分。全件は doctor --json の evidence の missingLines）。\
         追加する行の先頭の 3 件: [guard] # max_items = <既定値>・[advisory.format] # ignore_path = <既定値>・[advisory.lint] # max_files = <既定値>"
    );
    let english = rows_of(&run_isolated(
        &root,
        &["doctor", "--json"],
        &[(LANG_ENV, "en".to_string())],
    ));
    assert_eq!(
        cell(&english, "T09", "remediation"),
        "4 keys whose default is a table have no section header in the distributed settings (the full list is missingTables \
         in the evidence of doctor --json). The first 3 lines to add: # [docs.exempt], # [docs.exempt_dirs], \
         # [docs.path_placeholders]; 5 keys in the default values of the code have no line in the distributed settings \
         (sections: 4; added by an update; the full list is missingLines in the evidence of doctor --json). The first 3 lines \
         to add: [guard] # max_items = <default>, [advisory.format] # ignore_path = <default>, [advisory.lint] # max_files = <default>"
    );
}

// Lines the user wrote by uncommenting are treated neither as a deviation nor as "line missing".
#[test]
fn t09_ignores_lines_the_user_wrote() {
    let scratch = Scratch::new("doctor-t09-user");
    let body = template(&scratch);
    let rows = t09_rows(&uncomment(&body, "index = \"AGENTS.md\"", "index = \"README.md\""));
    assert_eq!(cell(&rows, "T09", "invocation"), PASS, "{}", evidence(&rows, "T09"));
}
