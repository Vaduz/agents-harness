//! GH: whether Dependabot alerts and Dependabot security updates are enabled for the repository on GitHub.
//!
//! The vulnerabilities of the dependencies are watched by these two settings of the repository (they read every language
//! that the dependency graph reads), so the harness neither delivers an audit workflow nor a `.github/dependabot.yml`
//! (→ docs/decisions/doctor.md#gh-はリポジトリの-dependabot-alerts-と-security-updates-が有効かを-github-の-api-で見る).
//! doctor only reads the settings with `gh api` and never writes them: enabling is the user's work, and the remediation
//! gives how.
//!
//! The stages, in order: the observation (`observe`: the guards, the repository, the permission, the two settings), the
//! judgment (`judge`), and the row (`check_gh`).

use crate::agents::doctor::conditions::words::Arg;
use std::path::Path;

use super::super::common::cell::{reason_as_given, timeout_reason};
use super::super::common::root;
use super::super::conditions::conds::Outcome;
use super::super::conditions::decl::{CellOf, Decl, Exc, Per, Reach, fixed_pass};
use super::super::row::{NOT_CHECKED, Row};
use super::latest_run::local_only;
use crate::agents::doctor::common::draft::Draft;
use crate::i18n::Lang;
use crate::{here, msg, msg_in, pin};

/// The seconds that one `gh` call may take.
const GH_TIMEOUT: u64 = 20;

/// What was read from GitHub: the repository (`<owner>/<name>`) and the two settings.
#[derive(Debug, PartialEq, Eq)]
pub struct Observed {
    pub repo: String,
    pub alerts: bool,
    pub fixes: bool,
}

/// One answer of `gh` (whether it succeeded, what it printed, and what it printed as the error).
#[derive(Debug, Clone)]
pub struct Answer {
    pub ok: bool,
    pub out: String,
    pub err: String,
}

fn both_off_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.gh.cond.both_off",
        "Dependabot alerts も security updates も無効なので、まだ使っていない"
    )
}

fn off_reason(lang: Lang, _: &str) -> String {
    msg_in!(lang, "doctor.gh.off", "GitHub 側で無効")
}

const OFF: Exc = Exc {
    name: "off",
    outcome: Outcome::Missing,
    arg: Arg::None,
    reason: off_reason,
};

const BOTH_OFF: Exc = Exc {
    name: "both_off",
    outcome: Outcome::Missing,
    arg: Arg::None,
    reason: both_off_reason,
};

const NOT_OBSERVED: Exc = Exc {
    name: "not_observed",
    outcome: Outcome::NotChecked,
    arg: Arg::Reason,
    reason: reason_as_given,
};

static CONFIGURED: Decl = fixed_pass("configured.fixed", "configured", &[BOTH_OFF]);

static ALERTS: Decl = Decl {
    id: "alerts.enabled",
    cell: CellOf::One("installed"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.gh.cond.alerts",
            "リポジトリの Dependabot alerts が有効（GitHub の API で読む）"
        )
    },
    exceptions: &[BOTH_OFF, OFF, NOT_OBSERVED],
    reach: Reach::Always,
};

static FIXES: Decl = Decl {
    id: "fixes.enabled",
    cell: CellOf::One("installed"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.gh.cond.fixes",
            "リポジトリの Dependabot security updates が有効（GitHub の API で読む）"
        )
    },
    exceptions: &[BOTH_OFF, OFF, NOT_OBSERVED],
    reach: Reach::Always,
};

pub static GH_DECLS: &[&Decl] = &[&CONFIGURED, &ALERTS, &FIXES];

/// Runs `gh` with `args` in the clone. Err(the reason) when it cannot be run or does not end in time.
fn ask(gh: &Path, args: &[&str]) -> Result<Answer, String> {
    match crate::process::timed::run_with_env(
        gh,
        args,
        root(),
        GH_TIMEOUT,
        &crate::process::gh::env(&[("GH_PROMPT_DISABLED", "1")]),
    ) {
        Ok(done) => Ok(Answer {
            ok: done.success(),
            out: done.stdout,
            err: done.stderr,
        }),
        Err(_) => Err(timeout_reason(GH_TIMEOUT)),
    }
}

/// The first line of what `gh` printed as the error, cut to 200 characters.
fn first_line(answer: &Answer) -> String {
    answer
        .err
        .trim()
        .lines()
        .next()
        .unwrap_or("")
        .chars()
        .take(200)
        .collect()
}

/// Reads `gh repo view --json nameWithOwner,viewerPermission`: the repository, and whether the viewer can administer it. Err(the
/// reason) when the answer is a failure, cannot be read, or the viewer is not an administrator (the two settings can be read
/// only by an administrator, and without it an API answers 404 for a repository that has them enabled).
pub fn repository(answer: &Answer) -> Result<String, String> {
    if !answer.ok {
        return Err(msg!(
            "doctor.gh.repo_failed",
            "gh repo view が失敗した（gh にログインしていない、ネットワークに接続できない、GitHub のリポジトリでない、などが原因）: {why}",
            why = first_line(answer)
        ));
    }
    let value: serde_json::Value = serde_json::from_str(&answer.out).unwrap_or_default();
    let text = |key: &str| value.get(key).and_then(serde_json::Value::as_str).unwrap_or("");
    let (repo, permission) = (text("nameWithOwner"), text("viewerPermission"));
    if repo.is_empty() {
        return Err(msg!(
            "doctor.gh.repo_unreadable",
            "gh repo view の出力からリポジトリの名前を読み取れない"
        ));
    }
    if permission != "ADMIN" {
        return Err(msg!(
            "doctor.gh.not_admin",
            "{repo} の管理者の権限が無い（{permission}）ので、2 つの設定を読めない",
            repo = repo,
            permission = if permission.is_empty() { "?" } else { permission }
        ));
    }
    Ok(repo.to_string())
}

/// Whether Dependabot alerts are enabled, from the answer of `gh api repos/<repo>/vulnerability-alerts` (204 when enabled, 404
/// when disabled). Err(the reason) for any other failure.
pub fn alerts_enabled(answer: &Answer) -> Result<bool, String> {
    if answer.ok {
        Ok(true)
    } else if answer.err.contains("HTTP 404") {
        Ok(false)
    } else {
        Err(unreadable("vulnerability-alerts", answer))
    }
}

/// Whether security updates are enabled, from the answer of `gh api repos/<repo>/automated-security-fixes` (200 with
/// `{"enabled": <bool>}`; 404 is read as disabled). Err(the reason) for any other failure or an answer that cannot be read.
pub fn fixes_enabled(answer: &Answer) -> Result<bool, String> {
    if answer.ok {
        let value: serde_json::Value = serde_json::from_str(&answer.out).unwrap_or_default();
        value
            .get("enabled")
            .and_then(serde_json::Value::as_bool)
            .ok_or_else(|| unreadable("automated-security-fixes", answer))
    } else if answer.err.contains("HTTP 404") {
        Ok(false)
    } else {
        Err(unreadable("automated-security-fixes", answer))
    }
}

fn unreadable(endpoint: &str, answer: &Answer) -> String {
    msg!(
        "doctor.gh.api_failed",
        "gh api で {endpoint} を読み取れない: {why}",
        endpoint = endpoint,
        why = first_line(answer)
    )
}

/// Reads the repository and the two settings from GitHub. Err(the reason) when it cannot be observed: `--local` (the checks
/// before commit do not wait for the network), inside a GitHub Actions run (the token of a run cannot read the settings), no
/// `gh`, no login, no network, not an administrator, or no answer in time.
fn observe() -> Result<Observed, String> {
    if local_only() {
        return Err(msg!(
            "doctor.gh.local",
            "--local を指定したので、GitHub にリクエストしていない（commit 前のチェックはネットワークを待たない）"
        ));
    }
    if std::env::var("GITHUB_ACTIONS").is_ok_and(|value| value == "true") {
        return Err(msg!(
            "doctor.gh.in_actions",
            "GitHub Actions の run の中では読み取らない（run の token には、リポジトリの Dependabot の設定を読み取る権限が無い）"
        ));
    }
    let Some(gh) = pin::exe::which("gh") else {
        return Err(msg!(
            "doctor.gh.no_gh",
            "gh が PATH に無いので、GitHub にリクエストできない"
        ));
    };
    let repo = repository(&ask(
        &gh,
        &["repo", "view", "--json", "nameWithOwner,viewerPermission"],
    )?)?;
    let alerts = alerts_enabled(&ask(&gh, &["api", &format!("repos/{repo}/vulnerability-alerts")])?)?;
    let fixes = fixes_enabled(&ask(&gh, &["api", &format!("repos/{repo}/automated-security-fixes")])?)?;
    Ok(Observed { repo, alerts, fixes })
}

/// The steps that turn the settings on, for the settings that are off. The settings screen is the same for both; the API
/// form is for a person who prefers the command line. Security updates need alerts, so alerts come first.
fn enable_steps(seen: &Observed) -> Vec<String> {
    let mut steps = Vec::new();
    if !seen.alerts {
        steps.push(msg!(
            "doctor.gh.enable_alerts",
            "Dependabot alerts を有効にする（GitHub の {repo} の Settings → Advanced Security → Dependabot alerts で設定するか、gh api -X PUT repos/{repo}/vulnerability-alerts を実行する）",
            repo = seen.repo
        ));
    }
    if !seen.fixes {
        steps.push(msg!(
            "doctor.gh.enable_fixes",
            "Dependabot security updates を有効にする（GitHub の {repo} の Settings → Advanced Security → Dependabot security updates で設定するか、gh api -X PUT repos/{repo}/automated-security-fixes を実行する）",
            repo = seen.repo
        ));
    }
    steps
}

/// Puts the judgment into `draft`: an observation that failed makes both settings "not checked" (with the reason); both settings
/// off make every condition `missing`; one setting off is `missing` for it only (so the item is `partial`); both on pass.
fn judge(draft: &mut Draft, seen: &Result<Observed, String>) {
    draft.evidence.entry(NOT_CHECKED).set(
        "invocation",
        msg!(
            "doctor.gh.no_invocation",
            "この項目は「動作」を確認しない（GitHub の設定を API で読み取るだけで、実行して確認するものが無い）"
        ),
    );
    match seen {
        Err(why) => {
            draft.conds.check(&CONFIGURED, "", true);
            draft.put_not_checked(&ALERTS, "", "not_observed", why);
            draft.put_not_checked(&FIXES, "", "not_observed", why);
        }
        Ok(seen) => {
            draft
                .evidence
                .set("repository", seen.repo.as_str())
                .set("dependabotAlerts", seen.alerts)
                .set("dependabotSecurityUpdates", seen.fixes);
            if !seen.alerts && !seen.fixes {
                for decl in [&CONFIGURED, &ALERTS, &FIXES] {
                    draft.conds.put_exc(decl, "", "both_off", "");
                }
                return;
            }
            draft.conds.check(&CONFIGURED, "", true);
            for (decl, on) in [(&ALERTS, seen.alerts), (&FIXES, seen.fixes)] {
                if on {
                    draft.conds.check(decl, "", true);
                } else {
                    draft.conds.put_exc(decl, "", "off", "");
                }
            }
        }
    }
}

/// GH: Dependabot alerts and security updates of the repository (read-only; never enabled by doctor).
pub fn check_gh() -> Vec<Row> {
    let mut draft = Draft::new(GH_DECLS);
    let seen = observe();
    judge(&mut draft, &seen);
    let steps = seen.as_ref().map_or_default(enable_steps);
    vec![
        draft
            .row("GH", here!("check_gh"))
            .remediation(super::super::words::notes(&steps)),
    ]
}
