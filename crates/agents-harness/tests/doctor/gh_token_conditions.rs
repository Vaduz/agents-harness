//! GH-token The conditions of the cells: one for each confirmed job and one for each workflow.

use super::support::*;
use crate::common::*;

/// The rows of a derived clone with `files`, with a fake `gh` whose body is `script`.
fn token_rows_with_gh(label: &str, files: &[(&str, &str)], script: &str) -> Rows {
    let scratch = Scratch::new(label);
    let root = git_tree(&scratch, files);
    let rows = doctor_with_gh_script(&scratch, &root, script, &[], &[]);
    assert_t03_passes(&rows);
    rows
}

type Files<'a> = [(&'a str, &'a str); 3];

/// The files of the clone: the seed workflow and the derived repository's linters.yml (2 files with an installing step) and
/// bun-audit.yml (with no installing step).
fn condition_files(seed: &str) -> Files<'_> {
    [
        (".github/workflows/checks.yml", seed),
        (".github/workflows/linters.yml", DERIVED_LINTERS),
        (".github/workflows/bun-audit.yml", DERIVED_AUDIT),
    ]
}

/// The conditions of the cell `cell` as (id, result).
fn token_conditions_of(rows: &Rows, cell: &str) -> Vec<(String, String)> {
    conditions_of(rows, TOKEN_ITEM)
        .into_iter()
        .filter(|(have, _, _)| have == cell)
        .map(|(_, id, result)| (id, result))
        .collect()
}

fn assert_each_job_and_file_has_its_condition(files: &Files) {
    let success = format!("printf '%s' '[{}]'", gh_run("completed", "success"));
    let rows = token_rows_with_gh("doctor-gh-token-cond-pass", files, &success);
    let got = conditions_of(&rows, TOKEN_ITEM);
    let configured = token_conditions_of(&rows, "configured");
    assert_eq!(configured.len(), 2, "{got:?}");
    assert!(
        configured
            .iter()
            .all(|(id, result)| id.ends_with(".step_secret") && result == PASS)
    );
    assert!(
        configured[0].0.starts_with(".github/workflows/checks.yml:"),
        "{configured:?}"
    );
    assert!(
        configured[1].0.starts_with(".github/workflows/linters.yml:"),
        "{configured:?}"
    );
    assert_eq!(
        token_conditions_of(&rows, "installed"),
        [("secret.exists".to_string(), UNCHECKED.to_string())]
    );
    assert_eq!(
        token_conditions_of(&rows, "invocation"),
        [
            ("checks.yml.run.succeeded".to_string(), PASS.to_string()),
            ("linters.yml.run.succeeded".to_string(), PASS.to_string())
        ]
    );
    assert_eq!(cells(&rows, TOKEN_ITEM), [PASS, UNCHECKED, PASS]);
    assert_listed_conditions(TOKEN_ITEM, &rows, None);
    let (_, why) = condition(&rows, TOKEN_ITEM, "secret.exists").expect("condition");
    assert_eq!(
        why,
        evidence(&rows, TOKEN_ITEM)["notCheckedHere"]["installed"]
            .as_str()
            .unwrap_or("")
    );
}

/// The run of linters.yml failed and the run of checks.yml succeeded.
fn assert_a_failed_run_fails_only_its_file(files: &Files) {
    let by_file = format!(
        "case \"$4\" in linters.yml) printf '%s' '[{}]';; *) printf '%s' '[{}]';; esac",
        gh_run("completed", "failure"),
        gh_run("completed", "success")
    );
    let rows = token_rows_with_gh("doctor-gh-token-cond-run", files, &by_file);
    assert_eq!(
        not_passed_with_result(&rows, TOKEN_ITEM),
        [
            ("secret.exists".to_string(), UNCHECKED.to_string()),
            ("linters.yml.run.succeeded".to_string(), FAIL.to_string())
        ]
    );
    assert_eq!(cells(&rows, TOKEN_ITEM), [PASS, UNCHECKED, FAIL]);
}

/// One file's run cannot be observed (no finished run) and the other succeeded: not checked, with the reason of that file.
fn assert_an_unobserved_run_is_not_checked(files: &Files) {
    let one_none = format!(
        "case \"$4\" in linters.yml) printf '%s' '[]';; *) printf '%s' '[{}]';; esac",
        gh_run("completed", "success")
    );
    let rows = token_rows_with_gh("doctor-gh-token-cond-none", files, &one_none);
    let (result, why) = condition(&rows, TOKEN_ITEM, "linters.yml.run.succeeded").expect("condition");
    assert_eq!(result, UNCHECKED);
    assert!(why.contains("完了した run がまだ無い"), "{why}");
    assert_eq!(
        condition(&rows, TOKEN_ITEM, "checks.yml.run.succeeded")
            .expect("condition")
            .0,
        PASS
    );
    assert_eq!(cell(&rows, TOKEN_ITEM, "invocation"), UNCHECKED);
}

/// A job that gets no token fails only its own condition, with the form that was found as the reason; a job that doctor
/// cannot confirm next to a passing job has no condition (the cell stays pass).
fn assert_a_job_without_a_token_fails_only_itself() {
    let success = format!("printf '%s' '[{}]'", gh_run("completed", "success"));
    let secret = step_env(&[("MISE_GITHUB_TOKEN", READ_SECRET)]);
    let install = "        run: .agents/harness/bin/bootstrap install\n";
    let workflow = token_workflow(&[
        token_job(
            "good",
            "ubuntu-latest",
            &format!("      - name: install\n{secret}{install}"),
        ),
        token_job("bad", "ubuntu-latest", &format!("      - name: install\n{install}")),
        token_job(
            "unsure",
            "ubuntu-latest",
            &format!(
                "      - name: install\n{}{install}",
                step_env(&[("MISE_GITHUB_TOKEN", "plain")])
            ),
        ),
    ]);
    let rows = token_rows_with_gh(
        "doctor-gh-token-cond-jobs",
        &[(".github/workflows/probe.yml", &workflow)],
        &success,
    );
    let steps = token_conditions_of(&rows, "configured");
    assert_eq!(steps.len(), 2, "the unsure job has no condition: {steps:?}");
    assert_eq!(steps.iter().filter(|(_, result)| result == PASS).count(), 1);
    let failed: Vec<&(String, String)> = steps.iter().filter(|(_, result)| result == FAIL).collect();
    assert_eq!(failed.len(), 1, "{steps:?}");
    let (_, reason) = condition(&rows, TOKEN_ITEM, &failed[0].0).expect("condition");
    assert!(reason.contains("ubuntu-latest"), "{reason}");
    assert_eq!(cell(&rows, TOKEN_ITEM, "configured"), FAIL);
    assert_eq!(evidence(&rows, TOKEN_ITEM)["jobs"].as_array().map(Vec::len), Some(3));
}

// Passing example: the seed workflow and the derived repository's linters.yml (2 files with an installing step) make one
// condition for the step of each job, the one condition that the secret cannot be seen (not checked), and one condition for
// the latest run of each file. The document lists the same ones. Failing example: the run of one file failing makes only
// that file's condition "fail" (the other stays "pass"), and a job that gets no token makes only its own condition "fail".
#[test]
fn gh_token_conditions_are_one_per_confirmed_job_and_one_per_workflow() {
    let seed = package_file(SEED_WORKFLOW);
    let files = condition_files(&seed);
    assert_each_job_and_file_has_its_condition(&files);
    assert_a_failed_run_fails_only_its_file(&files);
    assert_an_unobserved_run_is_not_checked(&files);
    assert_a_job_without_a_token_fails_only_itself();
}

#[test]
fn gh_token_without_the_workflows_location_has_a_missing_condition_for_each_cell() {
    // With no `.github/workflows/`, each cell is "missing" by its own condition (`workflows.dir.<cell>`); with the location and
    // an installing step, the conditions are not made. Skipped and disabled rows have no conditions.
    let rows = token_rows("doctor-gh-token-cond-none", &[("README.md", "# probe\n")]);
    let got = conditions_of(&rows, TOKEN_ITEM);
    let ids: Vec<(&str, &str)> = got.iter().map(|(cell, id, _)| (cell.as_str(), id.as_str())).collect();
    assert_eq!(
        ids,
        [
            ("configured", "workflows.dir.configured"),
            ("installed", "workflows.dir.installed"),
            ("invocation", "workflows.dir.invocation")
        ]
    );
    assert!(got.iter().all(|(_, _, result)| result == MISSING), "{got:?}");
    assert_eq!(cells(&rows, TOKEN_ITEM), [MISSING, MISSING, MISSING]);
    let rows = token_rows(
        "doctor-gh-token-cond-skipped",
        &[(".github/workflows/bun-audit.yml", DERIVED_AUDIT)],
    );
    assert_eq!(state(&rows, TOKEN_ITEM), "skipped");
    assert!(conditions_of(&rows, TOKEN_ITEM).is_empty());
}

#[test]
fn gh_token_conditions_are_said_in_english_with_en() {
    // `-v` lists the conditions of GH-token in the display language: English with `en` (no Japanese sentence of them is left),
    // Japanese with `ja`.
    let scratch = Scratch::new("doctor-gh-token-cond-lang");
    let seed = package_file(SEED_WORKFLOW);
    let root = git_tree(&scratch, &[(".github/workflows/checks.yml", &seed)]);
    let run =
        |lang: &str| text(&run_isolated(&root, &["doctor", "-v", "--local"], &[(LANG_ENV, lang.to_string())]).stdout);
    let english = run("en");
    assert!(
        english.contains("the step of .github/workflows/checks.yml:"),
        "{english}"
    );
    // The seed workflow passes the job's token, so there is no secret to look for.
    assert!(
        english.contains("gets a GitHub token (the token of the job or a secret)")
            && !english.contains("exists in Actions"),
        "{english}"
    );
    assert!(
        english.contains("the latest completed run of checks.yml on the default branch succeeded"),
        "{english}"
    );
    assert!(!english.contains("のハーネスを導入するステップに"), "{english}");
    assert!(!english.contains("直近の完了した run が成功している"), "{english}");
    let japanese = run("ja");
    assert!(
        japanese.contains("checks.yml の default branch の、直近の完了した run が成功している"),
        "{japanese}"
    );
}
