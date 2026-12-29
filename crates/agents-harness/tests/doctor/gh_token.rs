//! GH-token
//!
//! Whether the step that installs the harness in the CI workflow gets a GitHub token (the job's own token or a secret).
//! Only the configured cell holds a decision of its own; the installed cell (whether a passed secret exists) is never
//! checked (null), and the invocation cell is the latest run of the workflow, which these cases cannot observe. The per-job decision appears in jobs of the evidence, so many of the
//! pairs are lined up as jobs of one clone, and the per-job decision is looked at. The details of the reading are in the
//! unit tests of crates/agents-harness/src/agents/doctor/gh/ (job.rs).
//!
//! GH-token

use super::support::*;
use crate::common::*;

/// The verdict of a job that doctor cannot confirm, in `evidence.jobs[].verdict` (the same word as an unchecked cell).
const UNCHECKED_JOB: &str = "—";

/// A mise-action that only places mise (install: false).
const ACTION_STEP: &str = "      - uses: jdx/mise-action@v4\n        with:\n          install: false\n";

/// A list of (job name, verdict) in the evidence's jobs.
fn token_verdicts(rows: &Rows) -> Vec<(String, String)> {
    evidence(rows, TOKEN_ITEM)["jobs"].as_array().map_or_default(|jobs| {
        jobs.iter()
            .map(|job| {
                (
                    job["job"].as_str().unwrap_or("").to_string(),
                    job["verdict"].as_str().unwrap_or("").to_string(),
                )
            })
            .collect()
    })
}

/// Maps pairs of job name and verdict to the expected list.
fn expected(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(job, verdict)| (job.to_string(), verdict.to_string()))
        .collect()
}

// Passing example: the real seed (checks.yml) and the current form of a derived repository. The configured cell is
// pass, and the installed and invocation cells are not checked (null, with the reason for not checking and guidance on
// the command to check in CI).
#[test]
fn gh_token_passes_with_seed_and_derived_workflow() {
    let seed = package_file(SEED_WORKFLOW);
    let rows = token_rows("doctor-gh-token-seed", &[(".github/workflows/checks.yml", &seed)]);
    assert_eq!(
        cells(&rows, TOKEN_ITEM),
        [PASS, UNCHECKED, UNCHECKED],
        "{}",
        evidence(&rows, TOKEN_ITEM)
    );
    let job = &evidence(&rows, TOKEN_ITEM)["jobs"][0];
    assert_eq!(job["kind"], "mise install", "{job}");
    assert_eq!(job["miseActionBefore"], true, "{job}");
    let reasons = &evidence(&rows, TOKEN_ITEM)["notCheckedHere"];
    assert!(
        reasons["installed"].is_string() && reasons["invocation"].is_string(),
        "{reasons}"
    );
    let remediation = cell(&rows, TOKEN_ITEM, "remediation");
    assert!(!remediation.contains("gh run list"), "{remediation}");
    assert!(!remediation.contains("を書く"), "{remediation}");

    let rows = token_rows(
        "doctor-gh-token-derived-linters",
        &[
            (".github/workflows/linters.yml", DERIVED_LINTERS),
            (".github/workflows/bun-audit.yml", DERIVED_AUDIT),
        ],
    );
    assert_eq!(
        cells(&rows, TOKEN_ITEM),
        [PASS, UNCHECKED, UNCHECKED],
        "{}",
        evidence(&rows, TOKEN_ITEM)
    );
    // The install step is not the `mise install uv` step but the step that launches the entry. bun-audit.yml has no
    // install step.
    let jobs = evidence(&rows, TOKEN_ITEM)["jobs"].as_array().expect("jobs").clone();
    assert_eq!(jobs.len(), 1, "{jobs:?}");
    assert_eq!(jobs[0]["step"], "install the pinned harness");
    assert_eq!(jobs[0]["kind"], "bootstrap");
}

/// Steps of pairs of a failing example and a passing example (job name, failing form, passing form). Both are placed
/// after the checkout of an ubuntu-latest job. The one failing form is a hosted runner that gets no token; jdx/mise-action
/// from v5.1.1 does not write its token out for later steps.
fn token_pairs() -> Vec<(&'static str, String, String)> {
    let secret = step_env(&[("MISE_GITHUB_TOKEN", READ_SECRET)]);
    let job_token = step_env(&[("MISE_GITHUB_TOKEN", "${{ github.token }}")]);
    let install = "        run: .agents/harness/bin/bootstrap install\n";
    let action = "      - uses: jdx/mise-action@v5\n        with:\n          install: false\n";
    vec![
        // No token in a step after a mise-action that keeps its token.
        (
            "after-action",
            format!("{action}      - name: install\n{install}"),
            format!("{action}      - name: install\n{job_token}{install}"),
        ),
        // The name appears only in a comment.
        (
            "comment-only",
            format!(
                "{action}      - name: install\n        env:\n          # MISE_GITHUB_TOKEN: ${{{{ github.token }}}}\n          MISE_USE_VERSIONS_HOST: \"false\"\n        run: |\n          # MISE_GITHUB_TOKEN を渡してから mise install\n          mise install\n"
            ),
            format!(
                "{action}      - name: install\n        env:\n          MISE_GITHUB_TOKEN: ${{{{ github.token }}}}\n          MISE_USE_VERSIONS_HOST: \"false\"\n        run: |\n          # MISE_GITHUB_TOKEN を渡してから mise install\n          mise install\n"
            ),
        ),
        // Absent from the first install step and present only in a later step.
        (
            "later-step-only",
            format!(
                "{action}      - name: first\n{install}      - name: later\n{job_token}        run: mise install\n"
            ),
            format!(
                "{action}      - name: first\n{job_token}{install}      - name: later\n        run: mise install\n"
            ),
        ),
        // No mise-action and no token, on a runner GitHub provides: the job's token, or a secret.
        (
            "hosted-without-token",
            format!("      - name: install\n{install}"),
            format!("      - name: install\n{job_token}{install}"),
        ),
        (
            "hosted-secret",
            format!("      - name: install\n{install}"),
            format!("      - name: install\n{secret}{install}"),
        ),
    ]
}

#[test]
fn gh_token_pairs() {
    let pairs = token_pairs();
    let jobs = |fixed: bool| -> Vec<String> {
        pairs
            .iter()
            .map(|(name, broken, good)| token_job(name, "ubuntu-latest", if fixed { good } else { broken }))
            .collect()
    };
    // Failing example: every job is fail.
    let broken = token_workflow(&jobs(false));
    let rows = token_rows("doctor-gh-token-broken", &[(".github/workflows/probe.yml", &broken)]);
    assert_eq!(
        cell(&rows, TOKEN_ITEM, "configured"),
        FAIL,
        "{}",
        evidence(&rows, TOKEN_ITEM)
    );
    let all = |verdict: &'static str| -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(name, _, _)| (name.to_string(), verdict.to_string()))
            .collect()
    };
    assert_eq!(token_verdicts(&rows), all(FAIL), "{}", evidence(&rows, TOKEN_ITEM));
    let remediation = cell(&rows, TOKEN_ITEM, "remediation");
    assert!(
        remediation.contains("MISE_GITHUB_TOKEN: ${{ github.token }}")
            && remediation.contains(".github/workflows/probe.yml:"),
        "{remediation}"
    );
    // The guidance asks for no secret and no PAT. What a PAT that lacks a permission gets is named only with a run that failed.
    assert!(
        !remediation.contains("secrets.") && !remediation.contains("PAT") && !remediation.contains("403"),
        "{remediation}"
    );
    // Passing example: the same jobs in the fixed form (the .yaml extension is also read). Every job is pass.
    let fixed = token_workflow(&jobs(true));
    let rows = token_rows("doctor-gh-token-fixed", &[(".github/workflows/probe.yaml", &fixed)]);
    assert_eq!(
        cells(&rows, TOKEN_ITEM),
        [PASS, UNCHECKED, UNCHECKED],
        "{}",
        evidence(&rows, TOKEN_ITEM)
    );
    assert_eq!(token_verdicts(&rows), all(PASS));
    assert_eq!(
        strings(&evidence(&rows, TOKEN_ITEM)["workflows"]),
        [".github/workflows/probe.yaml"]
    );
    // The fixed form leaves no guidance (the hint about a PAT is only with a run that failed).
    assert_eq!(cell(&rows, TOKEN_ITEM, "remediation"), "");
}

// Every form that gives the installing step the job's own token passes (each is a failing form only when the token is taken
// away, the pair being the bare job of `gh_token_pairs`), and with no secret passed there is nothing to look for in the
// entity cell, which says so.
#[test]
fn gh_token_passes_with_the_job_token() {
    let install = "        run: .agents/harness/bin/bootstrap install\n";
    let jobs = vec![
        token_job(
            "step",
            "ubuntu-latest",
            &format!(
                "      - name: install\n{}{install}",
                step_env(&[("MISE_GITHUB_TOKEN", "${{ github.token }}")])
            ),
        ),
        token_job(
            "secrets-name",
            "ubuntu-latest",
            &format!(
                "      - name: install\n{}{install}",
                step_env(&[("MISE_GITHUB_TOKEN", "${{ secrets.GITHUB_TOKEN }}")])
            ),
        ),
        token_job(
            "plain-name",
            "ubuntu-latest",
            &format!(
                "      - name: install\n{}{install}",
                step_env(&[("GITHUB_TOKEN", "${{ github.token }}")])
            ),
        ),
        token_job(
            "written-out",
            "ubuntu-latest",
            &format!("{ACTION_STEP}      - name: install\n{install}"),
        ),
        format!(
            "  job-env:\n    runs-on: ubuntu-latest\n    env:\n      MISE_GITHUB_TOKEN: ${{{{ github.token }}}}\n    steps:\n      - name: install\n{install}"
        ),
    ];
    let rows = token_rows(
        "doctor-gh-token-job-token",
        &[(".github/workflows/ci.yml", &token_workflow(&jobs))],
    );
    assert_eq!(
        token_verdicts(&rows),
        expected(&[
            ("step", PASS),
            ("secrets-name", PASS),
            ("plain-name", PASS),
            ("written-out", PASS),
            ("job-env", PASS),
        ]),
        "{}",
        evidence(&rows, TOKEN_ITEM)
    );
    assert_eq!(cells(&rows, TOKEN_ITEM), [PASS, UNCHECKED, UNCHECKED]);
    assert!(condition(&rows, TOKEN_ITEM, "secret.exists").is_none());
    assert!(
        evidence(&rows, TOKEN_ITEM)["notCheckedHere"]["installed"]
            .as_str()
            .is_some_and(|why| why.contains("secret を渡すステップが無い")),
        "{}",
        evidence(&rows, TOKEN_ITEM)
    );
}

// A form in which only one of two jobs passes the token is fail (across jobs, fail wins; a job that doctor cannot
// confirm is not counted). If both pass it, pass.
#[test]
fn gh_token_every_job_counts() {
    let secret = step_env(&[("MISE_GITHUB_TOKEN", READ_SECRET)]);
    let good = format!("{ACTION_STEP}      - name: install\n{secret}        run: mise install\n");
    let bad = "      - name: install\n        run: mise install\n".to_string();
    let one = token_workflow(&[
        token_job("lint", "ubuntu-latest", &good),
        token_job("test", "ubuntu-latest", &bad),
    ]);
    let rows = token_rows("doctor-gh-token-one-job", &[(".github/workflows/ci.yml", &one)]);
    assert_eq!(cell(&rows, TOKEN_ITEM, "configured"), FAIL);
    assert_eq!(token_verdicts(&rows), expected(&[("lint", PASS), ("test", FAIL)]));
    // The same if one is split into another workflow.
    let rows = token_rows(
        "doctor-gh-token-two-files",
        &[
            (
                ".github/workflows/a.yml",
                &token_workflow(&[token_job("lint", "ubuntu-latest", &good)]),
            ),
            (
                ".github/workflows/b.yml",
                &token_workflow(&[token_job("test", "ubuntu-latest", &bad)]),
            ),
        ],
    );
    assert_eq!(cell(&rows, TOKEN_ITEM, "configured"), FAIL);
    let both = token_workflow(&[
        token_job("lint", "ubuntu-latest", &good),
        token_job("test", "ubuntu-latest", &good),
    ]);
    let rows = token_rows("doctor-gh-token-both-jobs", &[(".github/workflows/ci.yml", &both)]);
    assert_eq!(cell(&rows, TOKEN_ITEM, "configured"), PASS);
    // A job doctor cannot confirm is not counted: with a passing job the cell is pass (the unconfirmed job is noted in the
    // remediation), and with a failing job it is fail.
    let unsure = token_workflow(&[
        token_job("lint", "ubuntu-latest", &good),
        token_job("test", "self-hosted", "      - run: mise install\n"),
    ]);
    let rows = token_rows("doctor-gh-token-unknown-job", &[(".github/workflows/ci.yml", &unsure)]);
    assert_eq!(cell(&rows, TOKEN_ITEM, "configured"), PASS);
    assert_eq!(state(&rows, TOKEN_ITEM), "implemented");
    assert_eq!(
        token_verdicts(&rows),
        expected(&[("lint", PASS), ("test", UNCHECKED_JOB)])
    );
    assert!(!cell(&rows, TOKEN_ITEM, "remediation").is_empty());
    // The note names the jobs doctor cannot read (it is not a task of checking), so T03 does not fail it: GH-token is one
    // of the items that may keep a note while implemented.
    assert_eq!(cells(&rows, "T03"), [PASS, PASS, PASS], "{}", evidence(&rows, "T03"));
    let unsure_and_bad = token_workflow(&[
        token_job("test", "self-hosted", "      - run: mise install\n"),
        token_job("lint", "ubuntu-latest", &bad),
    ]);
    let rows = token_rows(
        "doctor-gh-token-unknown-and-bad",
        &[(".github/workflows/ci.yml", &unsure_and_bad)],
    );
    assert_eq!(cell(&rows, TOKEN_ITEM, "configured"), FAIL);
    assert_eq!(state(&rows, TOKEN_ITEM), "defect");
}

// A form in which mise-action installs by itself (the install default) but there is neither github_token nor a token in
// the step's env is not confirmed, so it is not counted (not made fail): the item has no countable job and is skipped. If
// the token is passed in that step's env, pass.
#[test]
fn gh_token_action_that_installs() {
    let action = "      - uses: jdx/mise-action@v4\n";
    let broken = token_workflow(&[token_job("probe", "ubuntu-latest", action)]);
    let rows = token_rows("doctor-gh-token-action", &[(".github/workflows/ci.yml", &broken)]);
    assert_eq!(
        cells(&rows, TOKEN_ITEM),
        [UNCHECKED, UNCHECKED, UNCHECKED],
        "{}",
        evidence(&rows, TOKEN_ITEM)
    );
    assert_eq!(state(&rows, TOKEN_ITEM), "skipped");
    assert_eq!(evidence(&rows, TOKEN_ITEM)["jobs"][0]["kind"], "jdx/mise-action");
    // The item is skipped, so it has no next step; the form that is not confirmed is named in the reason of the job.
    assert_eq!(cell(&rows, TOKEN_ITEM, "remediation"), "");
    assert_eq!(evidence(&rows, TOKEN_ITEM)["jobs"][0]["verdict"], UNCHECKED_JOB);
    assert!(
        evidence(&rows, TOKEN_ITEM)["jobs"][0]["reason"]
            .as_str()
            .is_some_and(|why| !why.is_empty()),
        "{}",
        evidence(&rows, TOKEN_ITEM)
    );
    let fixed = token_workflow(&[token_job(
        "probe",
        "ubuntu-latest",
        &format!("{action}{}", step_env(&[("MISE_GITHUB_TOKEN", READ_SECRET)])),
    )]);
    let rows = token_rows("doctor-gh-token-action-fixed", &[(".github/workflows/ci.yml", &fixed)]);
    assert_eq!(
        cell(&rows, TOKEN_ITEM, "configured"),
        PASS,
        "{}",
        evidence(&rows, TOKEN_ITEM)
    );
}

/// A case of the table: the job, the mise-action step, the env of the installing step, the verdict, and whether the reason
/// says "writes out".
type VersionCase = (&'static str, String, String, &'static str, bool);

/// The mise-action step that only places mise (install: false), and `with` is added under its with.
fn mise_action_step(uses: &str, with: &str) -> String {
    format!("      - uses: {uses}\n        with:\n          install: false\n{with}")
}

/// The pairs of the v4 form and the v5 form, and where the default changes: the version of the action decides.
fn action_version_cases() -> Vec<VersionCase> {
    let action = mise_action_step;
    let plain = step_env(&[("GITHUB_TOKEN", READ_SECRET)]);
    vec![
        // Form A (v4) and form B (v5): the same step env, different verdicts.
        (
            "v4-github-token",
            action("jdx/mise-action@v4", ""),
            plain.clone(),
            PASS,
            true,
        ),
        (
            "v5-github-token",
            action("jdx/mise-action@v5", ""),
            plain.clone(),
            UNCHECKED_JOB,
            false,
        ),
        // Without a token variable: v4 writes the job's token out (pass); v5 does not, so the step has no token (fail).
        ("v4-bare", action("jdx/mise-action@v4", ""), String::new(), PASS, true),
        ("v5-bare", action("jdx/mise-action@v5", ""), String::new(), FAIL, false),
        // Where the default changes (v5.1.0 writes out, v5.1.1 does not), and a floating tag.
        (
            "v5-0-1",
            action("jdx/mise-action@v5.0.1", ""),
            plain.clone(),
            PASS,
            true,
        ),
        (
            "v5-1-0",
            action("jdx/mise-action@v5.1.0", ""),
            plain.clone(),
            PASS,
            true,
        ),
        (
            "v5-1-1",
            action("jdx/mise-action@v5.1.1", ""),
            plain.clone(),
            UNCHECKED_JOB,
            false,
        ),
        (
            "v5-2-2",
            action("jdx/mise-action@v5.2.2", ""),
            plain.clone(),
            UNCHECKED_JOB,
            false,
        ),
        (
            "v5-1",
            action("jdx/mise-action@v5.1", ""),
            plain.clone(),
            UNCHECKED_JOB,
            false,
        ),
    ]
}

/// persist_github_token decides before the version, and the input is ignored before v5.1.1.
fn persist_github_token_cases() -> Vec<VersionCase> {
    let action = mise_action_step;
    let plain = step_env(&[("GITHUB_TOKEN", READ_SECRET)]);
    vec![
        // persist_github_token decides before the version.
        (
            "v5-persist-true",
            action("jdx/mise-action@v5", "          persist_github_token: true\n"),
            plain.clone(),
            PASS,
            true,
        ),
        (
            "v5-persist-false",
            action("jdx/mise-action@v5", "          persist_github_token: false\n"),
            plain.clone(),
            UNCHECKED_JOB,
            false,
        ),
        // The input was added in v5.1.1, so before that it is ignored and the token is written out.
        (
            "v4-persist-false",
            action("jdx/mise-action@v4", "          persist_github_token: false\n"),
            plain.clone(),
            PASS,
            true,
        ),
        (
            "v5-0-1-persist-false",
            action("jdx/mise-action@v5.0.1", "          persist_github_token: false\n"),
            plain.clone(),
            PASS,
            true,
        ),
        (
            "v5-1-0-persist-false",
            action("jdx/mise-action@v5.1.0", "          persist_github_token: false\n"),
            plain.clone(),
            PASS,
            true,
        ),
        (
            "v5-1-1-persist-false",
            action("jdx/mise-action@v5.1.1", "          persist_github_token: false\n"),
            plain.clone(),
            UNCHECKED_JOB,
            false,
        ),
        (
            "v4-persist-secret",
            action(
                "jdx/mise-action@v4",
                &format!("          persist_github_token: {READ_SECRET}\n"),
            ),
            String::new(),
            PASS,
            true,
        ),
        (
            "sha-persist-true",
            action(
                "jdx/mise-action@0123456789abcdef0123456789abcdef01234567",
                "          persist_github_token: true\n",
            ),
            String::new(),
            PASS,
            true,
        ),
        (
            "v5-persist-secret",
            action(
                "jdx/mise-action@v5",
                &format!("          persist_github_token: {READ_SECRET}\n"),
            ),
            String::new(),
            UNCHECKED_JOB,
            false,
        ),
    ]
}

/// The versions that cannot be read, the workflow's own token, and the original form.
fn unreadable_own_and_original_cases() -> Vec<VersionCase> {
    let action = mise_action_step;
    let secret = step_env(&[("MISE_GITHUB_TOKEN", READ_SECRET)]);
    let own = step_env(&[("GITHUB_TOKEN", "${{ secrets.GITHUB_TOKEN }}")]);
    vec![
        // A version that cannot be read: a commit SHA and a major version that is not known yet.
        (
            "sha",
            action("jdx/mise-action@0123456789abcdef0123456789abcdef01234567", ""),
            String::new(),
            UNCHECKED_JOB,
            false,
        ),
        (
            "v6",
            action("jdx/mise-action@v6", ""),
            String::new(),
            UNCHECKED_JOB,
            false,
        ),
        // The job's own token passes in any version.
        ("v5-own-token", action("jdx/mise-action@v5", ""), own, PASS, false),
        // The original form passes in both.
        (
            "v4-original",
            action("jdx/mise-action@v4", ""),
            secret.clone(),
            PASS,
            false,
        ),
        ("v5-original", action("jdx/mise-action@v5", ""), secret, PASS, false),
    ]
}

// jdx/mise-action writes the workflow's own token out to later steps up to v5.1.0 and, from v5.1.1, only with
// persist_github_token (the Release v5.1.1). A form that depends on that is judged by the version of the action and by
// persist_github_token, in pairs of the v4 form and the v5 form: v4 or v5.1.0 or earlier, and persist_github_token: true, are
// pass with "writes out"; v5.1.1 or later, without a token variable, is fail on a runner GitHub provides, and with a secret in
// GITHUB_TOKEN is not counted (not measured in CI); a version that cannot be read (a commit SHA) is not counted. The
// original form (a secret in MISE_GITHUB_TOKEN in the installing step) is pass in both.
#[test]
fn gh_token_mise_action_versions() {
    let install = "        run: .agents/harness/bin/bootstrap install\n";
    let cases: Vec<VersionCase> = [
        action_version_cases(),
        persist_github_token_cases(),
        unreadable_own_and_original_cases(),
    ]
    .concat();
    let jobs: Vec<String> = cases
        .iter()
        .map(|(name, step, env, ..)| {
            token_job(
                name,
                "ubuntu-latest",
                &format!("{step}      - name: install\n{env}{install}"),
            )
        })
        .collect();
    let rows = token_rows(
        "doctor-gh-token-versions",
        &[(".github/workflows/probe.yml", &token_workflow(&jobs))],
    );
    let found = evidence(&rows, TOKEN_ITEM)["jobs"].as_array().expect("jobs").clone();
    assert_eq!(found.len(), cases.len(), "{}", evidence(&rows, TOKEN_ITEM));
    for (job, (name, _, _, verdict, writes)) in found.iter().zip(&cases) {
        let reason = job["reason"].as_str().unwrap_or("");
        assert_eq!(job["job"], *name, "{job}");
        assert_eq!(job["verdict"], *verdict, "{name}: {job}");
        // Only a form that writes the token out says "writes out".
        assert_eq!(reason.contains("書き出す"), *writes, "{name}: {reason}");
    }
    // The evidence says what was read from the action.
    let export = |name: &str| {
        found
            .iter()
            .find(|job| job["job"] == name)
            .map(|job| job["miseActionExportsToken"].clone())
    };
    assert_eq!(export("v4-bare"), Some("writes".into()));
    assert_eq!(export("v5-bare"), Some("keeps".into()));
    assert_eq!(export("sha"), Some("undecided".into()));
}

// Forms that doctor cannot confirm are not counted, and an item with no countable job is skipped: the token is only in a job's or workflow's env; only in mise-action's
// with.github_token; a secret in GITHUB_TOKEN without mise-action; a value that is not a secrets. reference; a runner
// that is not one GitHub provides; an unreadable form. Even for a form where the token is written as literal text, that
// text is not shown in the output.
#[test]
fn gh_token_unknown_forms() {
    let literal = "ghp_probeLiteralToken123";
    let install = "      - name: install\n        run: .agents/harness/bin/bootstrap install\n";
    let job_env = format!(
        "  job-env:\n    runs-on: ubuntu-latest\n    env:\n      MISE_GITHUB_TOKEN: {READ_SECRET}\n    steps:\n{ACTION_STEP}{install}"
    );
    let jobs = vec![
        job_env,
        token_job(
            "action-input",
            "ubuntu-latest",
            &format!(
                "      - uses: jdx/mise-action@v4\n        with:\n          install: false\n          github_token: {READ_SECRET}\n{install}"
            ),
        ),
        token_job(
            "plain-github-token",
            "ubuntu-latest",
            &format!(
                "      - name: install\n{}        run: mise install\n",
                step_env(&[("GITHUB_TOKEN", READ_SECRET)])
            ),
        ),
        token_job(
            "literal",
            "ubuntu-latest",
            &format!(
                "{ACTION_STEP}      - name: install\n{}        run: mise install\n",
                step_env(&[("MISE_GITHUB_TOKEN", literal)])
            ),
        ),
        token_job("self-hosted", "[self-hosted, linux]", install),
        token_job("matrix", "${{ matrix.os }}", install),
        token_job(
            "flow",
            "ubuntu-latest",
            &format!("      - uses: jdx/mise-action@v4\n        with: {{ install: false }}\n{install}"),
        ),
    ];
    let outer = format!(
        "name: outer\non:\n  push:\nenv:\n  MISE_GITHUB_TOKEN: {READ_SECRET}\njobs:\n{}",
        token_job("workflow-env", "ubuntu-latest", &format!("{ACTION_STEP}{install}"))
    );
    let scratch = Scratch::new("doctor-gh-token-unknown");
    let root = git_tree(
        &scratch,
        &[
            (".github/workflows/probe.yml", &token_workflow(&jobs)),
            (".github/workflows/outer.yml", &outer),
        ],
    );
    let done = run_isolated(&root, &["doctor", "--json"], &[]);
    let rows = rows_of(&done);
    assert_eq!(
        cells(&rows, TOKEN_ITEM),
        [UNCHECKED, UNCHECKED, UNCHECKED],
        "{}",
        evidence(&rows, TOKEN_ITEM)
    );
    assert_eq!(state(&rows, TOKEN_ITEM), "skipped");
    assert!(
        evidence(&rows, TOKEN_ITEM)["reason"]
            .as_str()
            .is_some_and(|reason| !reason.is_empty())
    );
    assert_eq!(
        token_verdicts(&rows),
        expected(&[
            ("workflow-env", UNCHECKED_JOB),
            ("job-env", UNCHECKED_JOB),
            ("action-input", UNCHECKED_JOB),
            ("plain-github-token", UNCHECKED_JOB),
            ("literal", UNCHECKED_JOB),
            ("self-hosted", UNCHECKED_JOB),
            ("matrix", UNCHECKED_JOB),
            ("flow", UNCHECKED_JOB),
        ]),
        "{}",
        evidence(&rows, TOKEN_ITEM)
    );
    // The secret's name may be shown, but a token as literal text is shown nowhere in the output (the same for the
    // output for people).
    assert!(!text(&done.stdout).contains(literal) && !text(&done.stderr).contains(literal));
    let human = run_isolated(&root, &["doctor"], &[]);
    assert!(!text(&human.stdout).contains(literal) && !text(&human.stderr).contains(literal));
    // The item is skipped, so it has no next step; what doctor could not read is in the reason of each job.
    assert_eq!(cell(&rows, TOKEN_ITEM, "remediation"), "");
    let flow = evidence(&rows, TOKEN_ITEM)["jobs"]
        .as_array()
        .and_then(|jobs| jobs.iter().find(|job| job["job"] == "flow"))
        .expect("flow job");
    assert!(
        flow["reason"]
            .as_str()
            .is_some_and(|why| why.contains("読めない書き方")),
        "{flow}"
    );
}

// Out of the scope: the harness repository (skipped); [github] workflows = false (disabled); no .github/workflows/
// (missing: the place that the item reads is not set up); no workflow has an install step (skipped). Each is checked with a
// workflow that would be fail under the other conditions.
#[test]
fn gh_token_out_of_scope() {
    let broken = token_workflow(&[token_job("probe", "ubuntu-latest", "      - run: mise install\n")]);
    let files = [(".github/workflows/ci.yml", broken.as_str())];
    let rows = token_rows("doctor-gh-token-derived", &files);
    assert_eq!(cell(&rows, TOKEN_ITEM, "configured"), FAIL);
    let harness = Scratch::new("doctor-gh-token-harness");
    let rows = doctor(&harness_tree(&harness, &files));
    assert_eq!(cells(&rows, TOKEN_ITEM), [UNCHECKED, UNCHECKED, UNCHECKED]);
    assert_eq!(state(&rows, TOKEN_ITEM), "skipped");
    let rows = templated_rows("doctor-gh-token-off", &files, |body| {
        uncomment(&body, "workflows = true", "workflows = false")
    });
    assert_eq!(
        cells(&rows, TOKEN_ITEM),
        [UNCHECKED, UNCHECKED, UNCHECKED],
        "{}",
        evidence(&rows, TOKEN_ITEM)
    );
    assert_eq!(state(&rows, TOKEN_ITEM), "disabled");
    let rows = token_rows("doctor-gh-token-no-dir", &[("README.md", "probe\n")]);
    assert_eq!(cells(&rows, TOKEN_ITEM), [MISSING, MISSING, MISSING]);
    assert_eq!(state(&rows, TOKEN_ITEM), "missing");
    // A workflow with only forms that are not picked up (harness via a shim, mise exec, mise run, mise install naming a
    // tool, a composite action).
    let unpicked = token_workflow(&[token_job(
        "probe",
        "ubuntu-latest",
        &format!(
            "{ACTION_STEP}      - run: mise install uv\n      - run: mise exec -- harness check\n      - run: mise run lint\n      - run: harness doctor\n      - uses: ./.github/actions/setup\n"
        ),
    )]);
    let rows = token_rows(
        "doctor-gh-token-no-install",
        &[(".github/workflows/ci.yml", unpicked.as_str())],
    );
    assert_eq!(cells(&rows, TOKEN_ITEM), [UNCHECKED, UNCHECKED, UNCHECKED]);
    assert_eq!(state(&rows, TOKEN_ITEM), "skipped");
    assert_eq!(
        strings(&evidence(&rows, TOKEN_ITEM)["workflows"]),
        [".github/workflows/ci.yml"]
    );
}
