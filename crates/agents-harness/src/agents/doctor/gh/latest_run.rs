//! The latest run of a workflow on GitHub, which depends on the network and on the user's `gh`. GH-token reads it, and
//! `doctor --local` switches it off (`set_local_only`; alerts.rs, which reads the Dependabot settings of the repository
//! with `gh api`, follows the same switch through `local_only`).

use crate::agents::doctor::common::cell::timeout_reason;
use crate::agents::doctor::common::root;
use crate::msg;
use crate::pin;
use crate::pyjson::value::Json as J;

/// Whether doctor was asked not to observe anything that depends on the network (`doctor --local`). The checks before
/// commit pass it, so that a commit never waits for the network and never stops on the result of a run that the commit
/// itself would fix.
static LOCAL_ONLY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Sets `--local` (called once by `doctor::run::run`).
///
/// Whether `--local` is on (what `set_local_only` set).
pub fn local_only() -> bool {
    LOCAL_ONLY.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn set_local_only(on: bool) {
    LOCAL_ONLY.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// The latest finished run of a workflow on the default branch.
pub struct LatestRun {
    pub workflow: String,
    pub conclusion: String,
    pub url: String,
    pub created_at: String,
    pub branch: String,
}

impl LatestRun {
    /// Whether the run succeeded.
    pub fn succeeded(&self) -> bool {
        self.conclusion == "success"
    }

    /// The observation as evidence.
    pub fn to_json(&self) -> J {
        let mut seen = J::obj();
        seen.set("workflow", self.workflow.as_str())
            .set("branch", self.branch.as_str())
            .set("conclusion", self.conclusion.as_str())
            .set("createdAt", self.created_at.as_str())
            .set("url", self.url.as_str());
        seen
    }
}

/// How long `gh run list` may take (seconds). Offline, `gh` answers with an error quickly; this is for a connection that
/// hangs.
const GH_TIMEOUT: u64 = 20;

/// The conclusions that say nothing about whether the code is sound (a run that was cancelled or skipped), so the run
/// before it is looked at instead.
const NEUTRAL_CONCLUSIONS: [&str; 4] = ["cancelled", "skipped", "neutral", "stale"];

/// The default branch of the clone as the remote names it (`origin/HEAD`), `main` if it is not recorded.
fn default_branch() -> String {
    crate::process::git::git(&["symbolic-ref", "--short", "refs/remotes/origin/HEAD"], root(), 10)
        .filter(crate::process::Done::success)
        .map(|done| done.stdout.trim().trim_start_matches("origin/").to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "main".to_string())
}

/// The latest finished run of the workflow file `file` (the base name, without the directory) on the default branch, asked
/// of GitHub through `gh run list`. `Err(reason)` when it cannot be observed: asked not to (`--local`), inside a GitHub
/// Actions run (the run would read the result of the run before it, and a failed run would then fail every run after it),
/// `gh` is absent or has no login, there is no network, the repository is not on GitHub, or the workflow has no finished
/// run yet.
pub fn latest_run(file: &str) -> Result<LatestRun, String> {
    if LOCAL_ONLY.load(std::sync::atomic::Ordering::Relaxed) {
        return Err(msg!(
            "doctor.run.local",
            "--local を指定したので、GitHub にリクエストしていない（commit 前のチェックはネットワークを待たない）"
        ));
    }
    if std::env::var("GITHUB_ACTIONS").is_ok_and(|value| value == "true") {
        return Err(msg!(
            "doctor.run.in_actions",
            "GitHub Actions の run の中では、前の run の結果を読み取らない（読み取ると、失敗した run より後の run がすべて失敗する）"
        ));
    }
    let Some(gh) = pin::exe::which("gh") else {
        return Err(msg!(
            "doctor.run.no_gh",
            "gh が PATH に無いので、GitHub にリクエストできない"
        ));
    };
    let branch = default_branch();
    let args = [
        "run",
        "list",
        "--workflow",
        file,
        "--branch",
        branch.as_str(),
        "--limit",
        "10",
        "--json",
        "status,conclusion,url,createdAt,headBranch",
    ];
    let done = match crate::process::timed::run_with_env(
        &gh,
        &args,
        root(),
        GH_TIMEOUT,
        &crate::process::gh::env(&[("GH_PROMPT_DISABLED", "1")]),
    ) {
        Ok(done) if done.success() => done,
        failed => {
            let why = match failed {
                Ok(done) => done
                    .stderr
                    .trim()
                    .lines()
                    .next()
                    .unwrap_or("")
                    .chars()
                    .take(200)
                    .collect(),
                Err(_) => timeout_reason(GH_TIMEOUT),
            };
            return Err(msg!(
                "doctor.run.gh_failed",
                "gh run list が失敗した（gh にログインしていない、ネットワークに接続できない、GitHub のリポジトリでない、などが原因）: {why}",
                why = why
            ));
        }
    };
    let runs: Vec<serde_json::Value> = serde_json::from_str(&done.stdout).unwrap_or_default();
    let text = |run: &serde_json::Value, key: &str| run.get(key).and_then(|v| v.as_str()).unwrap_or("").to_string();
    runs.iter()
        .find(|run| {
            text(run, "status") == "completed" && !NEUTRAL_CONCLUSIONS.contains(&text(run, "conclusion").as_str())
        })
        .map(|run| LatestRun {
            workflow: file.to_string(),
            conclusion: text(run, "conclusion"),
            url: text(run, "url"),
            created_at: text(run, "createdAt"),
            branch: text(run, "headBranch"),
        })
        .ok_or_else(|| {
            msg!(
                "doctor.run.none",
                "{file} の {branch} には、完了した run がまだ無い",
                file = file,
                branch = branch
            )
        })
}
