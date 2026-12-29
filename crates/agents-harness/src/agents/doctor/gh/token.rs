//! GH-token: whether the step that installs the harness in CI passes a token that can read the Release.

use crate::agents::doctor::conditions::words::{Arg, Label, Phrase};
use std::path::Path;

use super::super::common::cell::reason_as_given;
use super::super::common::settings::section;
use super::super::common::{is_harness, root};
use super::super::conditions::conds::{Conds, Outcome};
use super::super::conditions::decl::{CellOf, Decl, Exc, Per, Reach};
use super::super::row::{FAIL, NOT_CHECKED, PASS, Row, Scope, UNCHECKED, Verdict};
use super::super::words::list;
use super::job::{TokenJob, gh_token_jobs};
use super::latest_run::{LatestRun, latest_run};
use super::why::TokenWhy;
use crate::config::typed;
use crate::i18n::{self, Lang};
use crate::pyjson::value::Json as J;
use crate::{here, msg, msg_in};

/// The location of GitHub Actions workflows.
const WORKFLOWS_REL: &str = ".github/workflows";

fn no_dir_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.gh_token.cond.no_dir",
        "{path} が無い",
        path = WORKFLOWS_REL
    )
}

fn secret_unseen_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.gh_token.cond.secret_unseen",
        "Actions の secret があるかと、その値は、このマシンからは確認できない"
    )
}

/// All 3 cells are `missing` when the location of the workflows is absent, by this one condition for each cell; it is not made
/// in a clone that has the location.
static WORKFLOWS_DIR: Decl = Decl {
    id: "workflows.dir",
    cell: CellOf::All3,
    per: Per::One,
    text: |lang, _| msg_in!(lang, "doctor.gh_token.cond.dir", "{path} がある", path = WORKFLOWS_REL),
    exceptions: &[Exc {
        name: "no_dir",
        outcome: Outcome::Missing,
        arg: Arg::None,
        reason: no_dir_reason,
    }],
    reach: Reach::Branch,
};

/// One for each job whose form doctor can confirm; `arg` is `<workflow file>:<line of the installing step>`, which no other job
/// has. The failing form (`TokenWhy::text`) is the reason. A job that doctor cannot read or confirm has no condition (it is not
/// counted in the settings column; the remediation names it).
static STEP_SECRET: Decl = Decl {
    id: "step_secret",
    cell: CellOf::One("configured"),
    per: Per::Runtime(Label::Job),
    text: |lang, job| {
        msg_in!(
            lang,
            "doctor.gh_token.cond.step_secret",
            "{job} のハーネスを導入するステップに、GitHub の token（job の token か secret）が渡る",
            job = job
        )
    },
    exceptions: &[],
    reach: Reach::Always,
};

static SECRET_EXISTS: Decl = Decl {
    id: "secret.exists",
    cell: CellOf::One("installed"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.gh_token.cond.secret_exists",
            "ハーネスを導入するステップに渡す secret が Actions にある"
        )
    },
    exceptions: &[Exc {
        name: "unseen",
        outcome: Outcome::NotChecked,
        arg: Arg::None,
        reason: secret_unseen_reason,
    }],
    reach: Reach::When(Phrase::SecretPassed),
};

static LATEST_RUN_OF: Decl = Decl {
    id: "run.succeeded",
    cell: CellOf::One("invocation"),
    per: Per::Runtime(Label::Workflow),
    text: |lang, file| {
        msg_in!(
            lang,
            "doctor.gh_token.cond.run",
            "{workflow} の default branch の、直近の完了した run が成功している",
            workflow = file
        )
    },
    exceptions: &[Exc {
        name: "not_observed",
        outcome: Outcome::NotChecked,
        arg: Arg::Reason,
        reason: reason_as_given,
    }],
    reach: Reach::Always,
};

/// The declarations of GH-token, in the order they are shown.
pub static TOKEN_DECLS: &[&Decl] = &[&WORKFLOWS_DIR, &STEP_SECRET, &SECRET_EXISTS, &LATEST_RUN_OF];

/// GH-token: whether the step of a CI workflow that installs the harness gets a GitHub token (the job's own token or a
/// secret). Without one the queries count against the limit of the runner's IP, which hosted runners share
/// (how it is passed and why: src/agents_harness/docs/configuration.md#github-と-node-の節).
///
/// - The installing step is the first step of each job, from the top, that may install (`install_kind`): (a) a `run:`
///   that launches bootstrap (including the entry point of the previous version), (b) a `run:` with `mise install`
///   without arguments (flags only are allowed) or a `mise install` that names the harness's tool, (c)
///   `uses: jdx/mise-action@...` where `with.install` is not false (`with.install_args` is read as in (b)). A bare `harness`
///   through a shim, `mise exec`, `mise run`, composite actions, and reusable workflows are not picked up.
/// - YAML has no parser and is read by indentation (`yaml_lines`). A form that cannot be read is not confirmed.
/// - A fail in the settings column is only for a confirmed failure form (`TokenWhy::verdict`). A job whose form doctor
///   cannot read or confirm is not counted in the settings column and is noted in the remediation; when no job is left
///   that doctor can read, the item is `skipped`. The entity (whether a secret that a job passes exists) cannot be seen
///   locally, so it is never checked (the reasons are under `NOT_CHECKED`); the behavior is the latest run of each workflow.
/// - Only the name of the secret goes to evidence and remediation; the value is never shown.
///
/// The stages, in order: `skipped` when the repository is the harness's, `disabled` when workflows are off
/// (`token_skip_reason`), `missing` when the directory is absent, `skipped` when no job installs or no job is in a form
/// doctor can read (reading: `workflow_files`, `read_token_jobs`); the verdict of the settings column
/// (`configured_of`); the places to fix (`token_places`); the CI check commands (`run_commands`); the guidance
/// (`token_next_steps`); the reasons not checked (`token_not_checked`).
pub fn check_gh_token() -> Vec<Row> {
    const ID: &str = "GH-token";
    let origin = || here!("check_gh_token");
    let out = |scope: Scope, reason: String, extra: Option<J>| {
        vec![if scope == Scope::Disabled {
            super::super::row::disabled(ID, &reason, extra, origin())
        } else {
            super::super::row::skipped(ID, &reason, extra, origin())
        }]
    };
    if let Some((scope, reason)) = token_skip_reason() {
        return out(scope, reason, None);
    }
    let Some(files) = workflow_files(root()) else {
        let mut evidence = J::obj();
        evidence.set(
            "note",
            msg!("doctor.gh_token.no_dir", "{path} が無い", path = WORKFLOWS_REL),
        );
        let mut conds = Conds::new(TOKEN_DECLS);
        conds.put_exc(&WORKFLOWS_DIR, "", "no_dir", "");
        return vec![
            super::super::row::not_set_up(
                ID,
                evidence,
                msg!(
                    "doctor.gh_token.place_workflows",
                    "CI でハーネスを導入する workflow を {path} に追加すると、この項目を点検できる",
                    path = WORKFLOWS_REL
                ),
                origin(),
            )
            .judged(conds),
        ];
    };
    let found = read_token_jobs(root(), &files);
    let mut evidence = J::obj();
    evidence.set("workflows", files);
    if found.is_empty() {
        return out(
            Scope::Skipped,
            msg!(
                "doctor.gh_token.no_install",
                "どの workflow にも、ハーネスを導入するステップが無い（導入するステップと判定するのは、bootstrap を実行する run、引数が無いかフラグだけかハーネスを指定した mise install の run、ハーネスをインストールする jdx/mise-action）"
            ),
            Some(evidence),
        );
    }
    let jobs = found.iter().map(|(rel, job)| job.to_json(rel)).collect();
    evidence.set("jobs", J::Array(jobs));
    if found.iter().all(|(_, job)| job.why.verdict() == UNCHECKED) {
        return out(
            Scope::Skipped,
            msg!(
                "doctor.gh_token.no_readable_step",
                "ハーネスを導入するステップはあるが、doctor が判定できる書き方のステップが 1 つも無い（読めない書き方か、確認していない書き方だけ）。ステップごとの理由は、harness doctor --json の GH-token の evidence.jobs の reason にある"
            ),
            Some(evidence),
        );
    }
    let places = token_places(&found);
    let files = run_files(&found);
    let runs: Vec<Result<LatestRun, String>> = files.iter().map(|file| latest_run(file)).collect();
    let (_, why) = runs_cell(&runs);
    evidence.set(
        "latestRuns",
        J::Array(
            runs.iter()
                .filter_map(|run| run.as_ref().ok())
                .map(LatestRun::to_json)
                .collect(),
        ),
    );
    let mut next = token_next_steps(&places);
    next.extend(runs.iter().filter_map(|run| token_run_failure(run.as_ref().ok())));
    evidence.set(NOT_CHECKED, token_not_checked(passes_secret(&found), why));
    vec![
        Row::new(ID, origin())
            .judged(token_conds(&found, &files, &runs))
            .evidence(evidence)
            .remediation(super::super::words::sentences(&next)),
    ]
}

/// Whether an installing step passes a secret, whose existence is then something to check.
fn passes_secret(found: &[(String, TokenJob)]) -> bool {
    found.iter().any(|(_, job)| matches!(job.why, TokenWhy::StepSecret(_)))
}

/// The conditions of the main row: one for each job doctor can confirm (pass for a token, fail for a failing form), the one
/// condition that a passed secret is not seen from here, and one for the latest run of each workflow file in `files` (`runs` in the
/// same order): a run that did not succeed fails, one that could not be observed is not checked with its reason.
fn token_conds(found: &[(String, TokenJob)], files: &[String], runs: &[Result<LatestRun, String>]) -> Conds {
    let mut conds = Conds::new(TOKEN_DECLS);
    for (rel, job) in found {
        let outcome = match job.why.verdict() {
            PASS => Outcome::Pass,
            FAIL => Outcome::Fail,
            _ => continue,
        };
        let reason = if outcome == Outcome::Fail {
            job.why.text()
        } else {
            String::new()
        };
        conds.put(&STEP_SECRET, &format!("{rel}:{}", job.line), outcome, reason);
    }
    if passes_secret(found) {
        conds.put_exc(&SECRET_EXISTS, "", "unseen", "");
    }
    for (file, run) in files.iter().zip(runs) {
        match run {
            Ok(seen) if seen.succeeded() => {
                conds.check(&LATEST_RUN_OF, file, true);
            }
            Ok(seen) => conds.put(
                &LATEST_RUN_OF,
                file,
                Outcome::Fail,
                format!("{}・{}", seen.conclusion, seen.url),
            ),
            Err(why) => conds.put_exc(&LATEST_RUN_OF, file, "not_observed", why),
        }
    }
    conds
}

/// The invocation cell from the latest runs of the workflows that install the harness (one per file), and the reason when
/// it is not checked: a run that did not succeed fails; all runs succeeding passes; a run that could not be observed leaves
/// the cell unchecked with its reason (unless another run failed).
fn runs_cell(runs: &[Result<LatestRun, String>]) -> (Verdict, Option<String>) {
    if runs.iter().any(|run| run.as_ref().is_ok_and(|seen| !seen.succeeded())) {
        return (FAIL, None);
    }
    match runs.iter().find_map(|run| run.as_ref().err()) {
        Some(why) => (UNCHECKED, Some(why.clone())),
        None if runs.is_empty() => (UNCHECKED, None),
        None => (PASS, None),
    }
}

/// The sentence for a run that did not succeed, with what to look at when the cause is the token (None when the run
/// succeeded or was not observed).
fn token_run_failure(seen: Option<&LatestRun>) -> Option<String> {
    seen.filter(|seen| !seen.succeeded()).map(|seen| {
        msg!(
            "doctor.gh_token.run_failed",
            "{workflow} の {branch} の直近の run が成功しなかった（{conclusion}・{url}）。run の log で原因を確認する。token の無いステップでも、jdx/mise-action が前の run でインストールしたツールを cache から復元した run は成功するので、cache が復元されなかった run で失敗していないかを確認する。PAT の secret を渡していて、401 `Bad credentials`（期限切れか取り消し）か 403 `Resource not accessible by personal access token` で失敗したなら、job の token に替える",
            workflow = seen.workflow,
            branch = seen.branch,
            conclusion = seen.conclusion,
            url = seen.url
        )
    })
}

/// The reason GH-token is out of the scope before any workflow is read: the repository is the harness's own (`Skipped`),
/// or workflows are turned off in the settings (`Disabled`). None if neither holds.
fn token_skip_reason() -> Option<(Scope, String)> {
    if is_harness() {
        return Some((
            Scope::Skipped,
            msg!(
                "doctor.gh_token.harness",
                "ハーネスのリポジトリ（CI は、ハーネスをインストールせずにビルドして実行する）"
            ),
        ));
    }
    if !typed::truthy(&section("github"), "WORKFLOWS") {
        return Some((
            Scope::Disabled,
            msg!("doctor.gh_token.disabled", "[github] workflows = false（設定で無効）"),
        ));
    }
    None
}

/// The result of each job of the given workflow files (relative paths), each paired with the file's path. A file that
/// cannot be read becomes one job whose reason is `FileUnreadable`.
fn read_token_jobs(root: &Path, files: &[String]) -> Vec<(String, TokenJob)> {
    let mut found: Vec<(String, TokenJob)> = Vec::new();
    for rel in files {
        match std::fs::read_to_string(root.join(rel)) {
            Ok(body) => found.extend(gh_token_jobs(&body).into_iter().map(|job| (rel.clone(), job))),
            Err(err) => found.push((
                rel.clone(),
                TokenJob::new(String::new(), 0, TokenWhy::FileUnreadable(err.to_string())),
            )),
        }
    }
    found
}

/// The verdict of the settings column: fail if any job fails, otherwise pass. A job whose form doctor cannot read or
/// confirm is not counted (the caller has already returned `skipped` when no job is left). The row takes its value from the
/// conditions (`token_conds`); this is what a test compares them with.
#[cfg(test)]
fn configured_of(found: &[(String, TokenJob)]) -> Verdict {
    if found.iter().any(|(_, job)| job.why.verdict() == FAIL) {
        FAIL
    } else {
        PASS
    }
}

/// The places of the jobs, in three lists: where the token is to be put (a job that fails), where the form is to be
/// rewritten (a form or file that cannot be read), and the jobs that doctor cannot confirm and leaves out of the settings
/// column (every job that is not counted, so a form that cannot be read is in both of the last two). Each place is
/// `file:line (job …)`. A job that passes is in none.
struct Places {
    token: Vec<String>,
    form: Vec<String>,
    unconfirmed: Vec<String>,
}

/// See `Places`.
fn token_places(found: &[(String, TokenJob)]) -> Places {
    let mut places = Places {
        token: Vec::new(),
        form: Vec::new(),
        unconfirmed: Vec::new(),
    };
    for (rel, job) in found {
        let place = msg!(
            "doctor.gh_token.place",
            "{at}（job {job}）",
            at = format!("{rel}:{}", job.line),
            job = job.job.as_str()
        );
        match job.why {
            _ if job.why.verdict() == PASS => {}
            TokenWhy::Unreadable(..) | TokenWhy::FileUnreadable(_) => {
                places.form.push(place.clone());
                places.unconfirmed.push(place);
            }
            _ if job.why.verdict() == UNCHECKED => places.unconfirmed.push(place),
            _ => places.token.push(place),
        }
    }
    places
}

/// The workflow files that have a job that installs the harness, as base names (in order of first appearance), whose
/// latest run is asked of GitHub.
fn run_files(found: &[(String, TokenJob)]) -> Vec<String> {
    let mut run_files: Vec<String> = Vec::new();
    for (rel, _) in found {
        let name = rel.rsplit('/').next().unwrap_or(rel).to_string();
        if !run_files.contains(&name) {
            run_files.push(name);
        }
    }
    run_files
}

/// The guidance: where to put the token (only if there is such a place), how to rewrite an unreadable form (only if
/// there is such a place), and the jobs that doctor cannot confirm and does not count (only if there are any).
fn token_next_steps(places: &Places) -> Vec<String> {
    let (token_places, form_places) = (&places.token, &places.form);
    let mut next = Vec::new();
    if !token_places.is_empty() {
        next.push(msg!(
            "doctor.gh_token.fix",
            "ハーネスを導入するステップの env に MISE_GITHUB_TOKEN: ${{{{ github.token }}}} を書く: {places}",
            places = list(token_places)
        ));
    }
    if !form_places.is_empty() {
        next.push(msg!(
            "doctor.gh_token.fix_form",
            "doctor が読めない書き方か、読めないファイルがある。harness doctor --json の GH-token の evidence.jobs の reason を確認して、ファイルを読めるようにするか、その書き方をやめてブロック形式の単純な YAML にする: {places}",
            places = list(form_places)
        ));
    }
    if !places.unconfirmed.is_empty() {
        next.push(msg!(
            "doctor.gh_token.unconfirmed",
            "doctor が読めないか、確認していない書き方のステップは、「設定」に数えていない。読める YAML で、ステップの env に MISE_GITHUB_TOKEN: ${{{{ github.token }}}} を書くと、doctor が確認できる: {places}",
            places = list(&places.unconfirmed)
        ));
    }
    next
}

/// The `NOT_CHECKED` reasons of the row: the entity (whether a passed secret exists) cannot be seen locally, or there is no
/// secret to look for, and the behavior (the latest run) has the reason that it could not be observed (`why`, when it was not).
fn token_not_checked(secret: bool, why: Option<String>) -> J {
    let mut reasons = J::obj();
    reasons.set(
        "installed",
        if secret {
            secret_unseen_reason(i18n::language::current(), "")
        } else {
            msg!(
                "doctor.gh_token.no_secret",
                "secret を渡すステップが無いので、確認するものが無い"
            )
        },
    );
    if let Some(why) = why {
        reasons.set("invocation", why);
    }
    reasons
}

/// The `.yml` and `.yaml` files directly under `.github/workflows/` (relative to the repository root, in name order).
/// None if the location is absent.
fn workflow_files(root: &Path) -> Option<Vec<String>> {
    let entries = std::fs::read_dir(root.join(WORKFLOWS_REL)).ok()?;
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_file())
        .filter_map(|entry| entry.file_name().to_str().map(str::to_string))
        .filter(|name| name.ends_with(".yml") || name.ends_with(".yaml"))
        .collect();
    names.sort();
    Some(
        names
            .into_iter()
            .map(|name| format!("{WORKFLOWS_REL}/{name}"))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::super::why::Place;
    use super::*;

    /// A job at the given line with the given reason, found in `rel`.
    fn found_job(rel: &str, line: usize, why: TokenWhy) -> (String, TokenJob) {
        (rel.to_string(), TokenJob::new("probe".to_string(), line, why))
    }

    // The settings column: fail wins, and a job that doctor cannot confirm is not counted (it neither fails nor passes the
    // cell), so a pass in the same file is not undone by it and a fail is not hidden by it. A pair on the same jobs.
    #[test]
    fn gh_token_configured_of() {
        let pass = || found_job("a.yml", 1, TokenWhy::StepSecret("READ".to_string()));
        let unconfirmed = || found_job("a.yml", 2, TokenWhy::ActionInstallsItself);
        let fail = || found_job("a.yml", 3, TokenWhy::HostedWithoutToken("ubuntu-latest".to_string()));
        assert_eq!(configured_of(&[pass(), pass()]), PASS);
        assert_eq!(configured_of(&[pass(), unconfirmed(), pass()]), PASS);
        assert_eq!(configured_of(&[unconfirmed(), fail()]), FAIL);
        assert_eq!(configured_of(&[fail(), unconfirmed(), pass()]), FAIL);
        assert_eq!(unconfirmed().1.why.verdict(), UNCHECKED);
    }

    // A job that passes is in no list. A failing job goes to the token list. A form or file that cannot be read goes to
    // the form list and the unconfirmed list; any other job that doctor cannot confirm goes only to the unconfirmed list.
    // Each place has the file, the line and the job.
    #[test]
    fn gh_token_places_split() {
        let found = [
            found_job("a.yml", 5, TokenWhy::StepSecret("READ".to_string())),
            found_job("a.yml", 9, TokenWhy::HostedWithoutToken("ubuntu-latest".to_string())),
            found_job("a.yml", 10, TokenWhy::AfterMiseAction),
            found_job("a.yml", 11, TokenWhy::OwnToken(Place::Step, "MISE_GITHUB_TOKEN")),
            found_job("b.yml", 12, TokenWhy::Unreadable("flow", 12)),
            found_job("c.yml", 0, TokenWhy::FileUnreadable("denied".to_string())),
            found_job("c.yml", 20, TokenWhy::ActionInstallsItself),
        ];
        let places = token_places(&found);
        assert_eq!(places.token.len(), 1);
        assert!(places.token[0].contains("a.yml:9") && places.token[0].contains("probe"));
        assert_eq!(places.form.len(), 2);
        assert!(places.form[0].contains("b.yml:12"));
        assert!(places.form[1].contains("c.yml:0"));
        assert_eq!(places.unconfirmed.len(), 3);
        assert!(places.unconfirmed[2].contains("c.yml:20"));
        let places = token_places(&found[..1]);
        assert!(places.token.is_empty() && places.form.is_empty() && places.unconfirmed.is_empty());
    }

    // One workflow name per file, in the order the files first appear, with only the file name (not the directory).
    #[test]
    fn gh_token_run_files() {
        let found = [
            found_job(".github/workflows/ci.yml", 1, TokenWhy::AfterMiseAction),
            found_job(".github/workflows/release.yaml", 1, TokenWhy::AfterMiseAction),
            found_job(".github/workflows/ci.yml", 30, TokenWhy::AfterMiseAction),
        ];
        assert_eq!(
            run_files(&found),
            crate::test_support::strings(&["ci.yml", "release.yaml"])
        );
        assert!(run_files(&[]).is_empty());
    }

    // The guidance has the token step, the form step and the note of the jobs that are not counted only when there is a
    // place for them, and nothing otherwise (no task of looking at CI is handed to the user).
    #[test]
    fn gh_token_next_steps() {
        let none = Places {
            token: Vec::new(),
            form: Vec::new(),
            unconfirmed: Vec::new(),
        };
        assert!(token_next_steps(&none).is_empty());
        let places = crate::test_support::strings(&["a.yml:9（job probe）"]);
        let some = |token: bool, form: bool, unconfirmed: bool| Places {
            token: if token { places.clone() } else { Vec::new() },
            form: if form { places.clone() } else { Vec::new() },
            unconfirmed: if unconfirmed { places.clone() } else { Vec::new() },
        };
        let all = token_next_steps(&some(true, true, true));
        assert_eq!(all.len(), 3);
        assert!(all[0].contains("MISE_GITHUB_TOKEN") && all[0].contains("a.yml:9"));
        assert!(all[1].contains("a.yml:9"));
        assert!(all[2].contains("a.yml:9"));
        assert_eq!(token_next_steps(&some(true, false, false)).len(), 1);
        assert_eq!(token_next_steps(&some(false, true, false)).len(), 1);
        assert_eq!(token_next_steps(&some(false, false, true)).len(), 1);
    }

    // The invocation cell from the latest runs: a run that did not succeed fails even when another run could not be
    // observed; all runs succeeding passes; a run that could not be observed leaves it unchecked with the reason.
    #[test]
    fn gh_token_runs_cell() {
        let run = |conclusion: &str| {
            Ok(LatestRun {
                workflow: "ci.yml".to_string(),
                conclusion: conclusion.to_string(),
                url: "u".to_string(),
                created_at: String::new(),
                branch: "main".to_string(),
            })
        };
        assert_eq!(runs_cell(&[run("success"), run("success")]), (PASS, None));
        assert_eq!(runs_cell(&[run("success"), run("failure")]), (FAIL, None));
        assert_eq!(runs_cell(&[run("failure"), Err("no gh".to_string())]), (FAIL, None));
        assert_eq!(
            runs_cell(&[run("success"), Err("no gh".to_string())]),
            (UNCHECKED, Some("no gh".to_string()))
        );
    }

    // The cells follow the conditions and agree with the functions that decided them before (`configured_of`, `runs_cell`):
    // for each mix of jobs and of runs, the settings cell, the installed cell (never checked) and the invocation cell are the
    // same; a job that doctor cannot confirm has no condition; one condition for each job that is counted and one for each file.
    #[test]
    fn gh_token_conditions_agree_with_the_cells() {
        let pass = |line| found_job("a.yml", line, TokenWhy::StepSecret("READ".to_string()));
        let unconfirmed = |line| found_job("b.yml", line, TokenWhy::ActionInstallsItself);
        let fail = |line| found_job("b.yml", line, TokenWhy::AfterMiseAction);
        let run = |conclusion: &str| {
            Ok(LatestRun {
                workflow: "x.yml".to_string(),
                conclusion: conclusion.to_string(),
                url: "u".to_string(),
                created_at: String::new(),
                branch: "main".to_string(),
            })
        };
        let files = ["a.yml".to_string(), "b.yml".to_string()];
        for found in [
            vec![pass(1), pass(2)],
            vec![pass(1), unconfirmed(2)],
            vec![unconfirmed(1), fail(2)],
            vec![pass(1), fail(2), unconfirmed(3)],
        ] {
            for runs in [
                vec![run("success"), run("success")],
                vec![run("success"), run("failure")],
                vec![run("failure"), Err("no gh".to_string())],
                vec![run("success"), Err("no gh".to_string())],
            ] {
                let conds = token_conds(&found, &files, &runs);
                assert_eq!(conds.verdict("configured"), configured_of(&found));
                assert_eq!(conds.verdict("installed"), UNCHECKED);
                assert_eq!(conds.verdict("invocation"), runs_cell(&runs).0);
                let list = conds.into_vec();
                let counted = found.iter().filter(|(_, job)| job.why.verdict() != UNCHECKED).count();
                assert_eq!(list.iter().filter(|c| c.cell == "configured").count(), counted);
                assert_eq!(list.iter().filter(|c| c.cell == "invocation").count(), files.len());
                assert!(crate::agents::doctor::conditions::conds::duplicated_ids(&list).is_empty());
            }
        }
    }

    // A file that cannot be read becomes one job with `FileUnreadable` (line 0); a workflow with no job that installs adds
    // nothing.
    #[test]
    fn gh_token_read_token_jobs() {
        let missing = read_token_jobs(Path::new("/nonexistent-root-for-test"), &["w.yml".to_string()]);
        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].0, "w.yml");
        assert_eq!(missing[0].1.line, 0);
        assert!(matches!(missing[0].1.why, TokenWhy::FileUnreadable(_)));
        assert!(read_token_jobs(Path::new("/nonexistent-root-for-test"), &[]).is_empty());
    }
}
