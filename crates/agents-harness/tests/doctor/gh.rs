//! GH Dependabot alerts and security updates of the repository on GitHub, and the helpers that fake `gh` (also used by GH-token).

use std::fs;
use std::path::Path;

use super::support::*;
use crate::common;
use crate::common::*;

/// Runs `doctor --json` (with `extra` arguments and environment) in `root` with a fake `gh` that prints `answer` as the
/// answer of `gh run list`, or fails when `answer` is None. Only shell builtins are used: the PATH of this test has no
/// other tool.
fn doctor_with_gh(scratch: &Scratch, root: &Path, answer: Option<&str>, args: &[&str], env: &[(&str, &str)]) -> Rows {
    let body = match answer {
        Some(json) => format!("printf '%s' '{json}'"),
        None => "echo 'gh: To get started with GitHub CLI, please run: gh auth login' >&2\nexit 4".to_string(),
    };
    doctor_with_gh_script(scratch, root, &body, args, env)
}

// The invocation cell of GH-token is the latest finished run of the workflow on GitHub (`gh run list`). Failing
// examples: the latest finished run failed (a run that is still running, or was cancelled, is skipped over). Passing
// examples: it succeeded. Not checked, with the reason and no guidance: no `gh` login, no finished run yet, `--local` (the
// checks before commit), and inside a GitHub Actions run (where the result of the run before would fail every run after
// a failed one).
#[test]
fn gh_token_invocation_is_the_latest_run() {
    let list = |runs: &[String]| format!("[{}]", runs.join(","));
    let seed = package_file(SEED_WORKFLOW);
    {
        let (label, id, tree) = (
            "token",
            TOKEN_ITEM,
            vec![(".github/workflows/harness-checks.yml", seed)],
        );
        let files: Vec<(&str, &str)> = tree.iter().map(|(path, body)| (*path, body.as_str())).collect();
        let run_case = |case: &str, answer: Option<&str>, args: &[&str], env: &[(&str, &str)]| {
            let scratch = Scratch::new(&format!("doctor-gh-run-{label}-{case}"));
            let root = git_tree(&scratch, &files);
            doctor_with_gh(&scratch, &root, answer, args, env)
        };
        let success = list(&[gh_run("completed", "success")]);
        let rows = run_case("success", Some(&success), &[], &[]);
        assert_eq!(cell(&rows, id, "invocation"), PASS, "{id}: {}", evidence(&rows, id));
        assert_eq!(state(&rows, id), "implemented");
        assert!(cell(&rows, id, "remediation").is_empty(), "{id}");
        assert!(evidence(&rows, id).to_string().contains("example.invalid"), "{id}");
        // A run that is still running and a cancelled one are skipped over to the latest one that finished.
        let skipped_over = list(&[
            gh_run("in_progress", ""),
            gh_run("completed", "cancelled"),
            gh_run("completed", "success"),
        ]);
        assert_eq!(
            cell(&run_case("skipped", Some(&skipped_over), &[], &[]), id, "invocation"),
            PASS,
            "{id}"
        );
        let failed = list(&[
            gh_run("in_progress", ""),
            gh_run("completed", "failure"),
            gh_run("completed", "success"),
        ]);
        let rows = run_case("failed", Some(&failed), &[], &[]);
        assert_eq!(cell(&rows, id, "invocation"), FAIL, "{id}: {}", evidence(&rows, id));
        assert_eq!(state(&rows, id), "defect");
        assert!(cell(&rows, id, "remediation").contains("completed-failure"), "{id}");
        // Not checked, with a reason and nothing for the user to do.
        let not_checked = |rows: &Rows, reason: &str| {
            assert_eq!(cell(rows, id, "invocation"), UNCHECKED, "{id}: {}", evidence(rows, id));
            let why = evidence(rows, id)["notCheckedHere"]["invocation"]
                .as_str()
                .unwrap_or("")
                .to_string();
            assert!(why.contains(reason), "{id}: {why}");
            assert_eq!(state(rows, id), "implemented", "{id}");
            assert!(!cell(rows, id, "remediation").contains("gh run list"), "{id}");
        };
        not_checked(&run_case("no-login", None, &[], &[]), "gh run list が答えなかった");
        not_checked(&run_case("none-yet", Some("[]"), &[], &[]), "終わった run がまだ無い");
        not_checked(&run_case("local", Some(&failed), &["--local"], &[]), "--local");
        not_checked(
            &run_case("in-actions", Some(&failed), &[], &[("GITHUB_ACTIONS", "true")]),
            "GitHub Actions の run の中",
        );
    }
}

/// A fake `gh` for the GH item: `repo view` answers `repo`, and `gh api repos/o/r/<endpoint>` answers `alerts` and `fixes`
/// (the exit code and the text on the two streams). Only shell builtins are used.
fn fake_settings(repo: &str, alerts: (u8, &str, &str), fixes: (u8, &str, &str)) -> String {
    let answer =
        |(code, out, err): (u8, &str, &str)| format!("printf '%s' '{out}'\nprintf '%s\\n' '{err}' >&2\nexit {code}");
    format!(
        "case \"$1\" in\nrepo)\n  printf '%s' '{repo}'\n  ;;\napi)\n  case \"$2\" in\n  repos/o/r/vulnerability-alerts)\n{}\n  ;;\n  repos/o/r/automated-security-fixes)\n{}\n  ;;\n  esac\n  ;;\nesac\n",
        answer(alerts),
        answer(fixes)
    )
}

const ADMIN: &str = "{\"nameWithOwner\":\"o/r\",\"viewerPermission\":\"ADMIN\"}";
const ON_ALERTS: (u8, &str, &str) = (0, "", "");
const OFF_ALERTS: (u8, &str, &str) = (1, "", "gh: Vulnerability alerts are disabled. (HTTP 404)");
const ON_FIXES: (u8, &str, &str) = (0, "{\"enabled\":true,\"paused\":false}", "");
const OFF_FIXES: (u8, &str, &str) = (0, "{\"enabled\":false,\"paused\":false}", "");

/// The rows of a derived clone whose `gh` is the fake `body`.
fn gh_rows(label: &str, body: &str, args: &[&str], env: &[(&str, &str)]) -> Rows {
    let scratch = Scratch::new(label);
    let config = template(&scratch);
    let root = git_tree(&scratch, &[(CONFIG, config.as_str())]);
    let rows = doctor_with_gh_script(&scratch, &root, body, args, env);
    assert_t03_passes(&rows);
    rows
}

// GH reads the two settings of the repository on GitHub and never writes them. Passing example: both enabled is
// `implemented` with every cell pass, no guidance, and the repository in the evidence. Failing examples: one disabled makes
// only its own condition `missing` and the item `partial` (the guidance names how to enable it, in a screen and in
// `gh api -X PUT`); both disabled makes every condition `missing` and the item `missing`.
#[test]
fn gh_reads_the_two_settings_of_the_repository() {
    let rows = gh_rows("doctor-gh-on", &fake_settings(ADMIN, ON_ALERTS, ON_FIXES), &[], &[]);
    assert_eq!(cells(&rows, "GH"), [PASS, PASS, UNCHECKED]);
    assert_eq!(state(&rows, "GH"), "implemented");
    assert_eq!(cell(&rows, "GH", "remediation"), "");
    assert_eq!(evidence(&rows, "GH")["repository"], "o/r");
    assert_eq!(evidence(&rows, "GH")["dependabotAlerts"], true);
    let ids: Vec<String> = conditions_of(&rows, "GH").into_iter().map(|(_, id, _)| id).collect();
    assert_eq!(ids, ["configured.fixed", "alerts.enabled", "fixes.enabled"]);

    let rows = gh_rows(
        "doctor-gh-alerts-off",
        &fake_settings(ADMIN, OFF_ALERTS, ON_FIXES),
        &[],
        &[],
    );
    assert_eq!(state(&rows, "GH"), "partial");
    assert_eq!(
        not_passed_with_result(&rows, "GH"),
        [("alerts.enabled".to_string(), MISSING.to_string())]
    );
    let guidance = cell(&rows, "GH", "remediation");
    assert!(
        guidance.contains("gh api -X PUT repos/o/r/vulnerability-alerts"),
        "{guidance}"
    );
    assert!(!guidance.contains("automated-security-fixes"), "{guidance}");

    let rows = gh_rows(
        "doctor-gh-fixes-off",
        &fake_settings(ADMIN, ON_ALERTS, OFF_FIXES),
        &[],
        &[],
    );
    assert_eq!(state(&rows, "GH"), "partial");
    assert_eq!(
        not_passed_with_result(&rows, "GH"),
        [("fixes.enabled".to_string(), MISSING.to_string())]
    );
    assert!(cell(&rows, "GH", "remediation").contains("gh api -X PUT repos/o/r/automated-security-fixes"));

    let rows = gh_rows(
        "doctor-gh-both-off",
        &fake_settings(ADMIN, OFF_ALERTS, OFF_FIXES),
        &[],
        &[],
    );
    assert_eq!(state(&rows, "GH"), "missing");
    assert_eq!(cells(&rows, "GH"), [MISSING, MISSING, UNCHECKED]);
    assert_eq!(not_passed_with_result(&rows, "GH").len(), 3);
    let guidance = cell(&rows, "GH", "remediation");
    assert!(
        guidance.contains("vulnerability-alerts") && guidance.contains("automated-security-fixes"),
        "{guidance}"
    );
}

/// One case of an unreadable setting: (label, the fake `gh`, the arguments, the environment, the reason that must appear).
type Unread<'a> = (&'a str, String, &'a [&'a str], &'a [(&'a str, &'a str)], &'a str);

// What doctor cannot read is "not checked" with the reason, and is neither a pass nor a defect (the item stays
// `implemented`, with no guidance): no login, `--local` (the checks before commit), inside a GitHub Actions run, no
// administrator permission (the API answers 404 for a repository that has the settings on, so a 404 is not read as disabled),
// and an answer that is neither enabled nor disabled (HTTP 500).
#[test]
fn gh_that_cannot_read_the_settings_is_not_checked_with_the_reason() {
    let ok = fake_settings(ADMIN, ON_ALERTS, ON_FIXES);
    let write = "{\"nameWithOwner\":\"o/r\",\"viewerPermission\":\"WRITE\"}";
    let broken = (1, "", "gh: Server Error (HTTP 500)");
    let cases: [Unread; 6] = [
        (
            "no-login",
            "echo 'gh: To get started with GitHub CLI, please run: gh auth login' >&2\nexit 4".to_string(),
            &[],
            &[],
            "gh repo view が答えなかった",
        ),
        ("local", ok.clone(), &["--local"], &[], "--local"),
        (
            "in-actions",
            ok.clone(),
            &[],
            &[("GITHUB_ACTIONS", "true")],
            "GitHub Actions の run の中",
        ),
        (
            "not-admin",
            fake_settings(write, OFF_ALERTS, OFF_FIXES),
            &[],
            &[],
            "管理者の権限が無い",
        ),
        (
            "server-error",
            fake_settings(ADMIN, broken, ON_FIXES),
            &[],
            &[],
            "vulnerability-alerts を読めなかった",
        ),
        (
            "unreadable-fixes",
            fake_settings(ADMIN, ON_ALERTS, (0, "not json", "")),
            &[],
            &[],
            "automated-security-fixes を読めなかった",
        ),
    ];
    for (label, body, args, env, reason) in cases {
        let rows = gh_rows(&format!("doctor-gh-unread-{label}"), &body, args, env);
        assert_eq!(
            cells(&rows, "GH"),
            [PASS, UNCHECKED, UNCHECKED],
            "{label}: {}",
            evidence(&rows, "GH")
        );
        assert_eq!(state(&rows, "GH"), "implemented", "{label}");
        let why = evidence(&rows, "GH")["notCheckedHere"]["installed"]
            .as_str()
            .unwrap_or("")
            .to_string();
        assert!(why.contains(reason), "{label}: {why}");
        assert_eq!(cell(&rows, "GH", "remediation"), "", "{label}");
    }
}

// The conditions are said in the display language: English with `en` (no Japanese sentence of them is left), Japanese with `ja`.
#[test]
fn gh_conditions_are_said_in_english_with_en() {
    let scratch = Scratch::new("doctor-gh-cond-lang");
    let config = template(&scratch);
    let root = git_tree(&scratch, &[(CONFIG, config.as_str())]);
    let bin = scratch.path.join("fakegh");
    fs::create_dir_all(&bin).expect("directory for the fake gh");
    common::fake_bin(&bin, "gh", &fake_settings(ADMIN, OFF_ALERTS, ON_FIXES));
    let path = format!("{}:{}", bin.display(), common::bare_path(&root));
    let run = |lang: &str| {
        text(
            &run_isolated(
                &root,
                &["doctor", "-v"],
                &[("PATH", path.clone()), (LANG_ENV, lang.to_string())],
            )
            .stdout,
        )
    };
    let english = run("en");
    assert!(
        english.contains("✓ Dependabot security updates of the repository are enabled"),
        "{english}"
    );
    assert!(
        english.contains("Dependabot alerts of the repository are enabled"),
        "{english}"
    );
    assert!(!english.contains("リポジトリの Dependabot"), "{english}");
    let japanese = run("ja");
    assert!(
        japanese.contains("リポジトリの Dependabot security updates が有効"),
        "{japanese}"
    );
}
