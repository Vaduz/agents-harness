//! The settings of the clone group, read from `[watch]`: the branch and remote, the pull policy, the commands after a pull, and the servers.
//!
//! They are tables of strings, not predicates or closures (→ docs/package.md#watch-と-sessions-の設計, `設定`). A mistyped entry
//! **costs that entry, not the dashboard**: it is left out and one line says why (`problems`), the same rule as the tools and services sections.
//!
//! The parts: **`server`** (how a server is run and when it restarts), **`pull`** (the blocked paths, the allowed roles, and the afterPull commands), and **`fields`** (reading the fields
//! of a row, which the two share). This file holds the settings as a whole, which the rest of the clone group reads.

mod fields;
mod pull;
pub mod server;

use std::path::PathBuf;

use crate::config::{self, value::Value};
use crate::watch::core::plan::{AfterPullHook, BlockedPath, PullPolicy, ServerPolicy};

use fields::text;
use server::ServerSpec;

/// The settings of the clone group.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeSettings {
    pub pull: bool,
    pub branch: String,
    /// `<remote>/<branch>`.
    pub remote: String,
    pub blocked: Vec<BlockedPath>,
    /// The roles (`AGENT_ROLE`) whose sessions may be in the clone while it is pulled into (`[watch] pull_allow_roles`). Empty means none: any agent session refuses the pull.
    pub allow_roles: Vec<String>,
    /// Empty means package.json and the lockfile as the checkout stands when the plan is made.
    pub dependency_paths: Vec<String>,
    pub after_pull: Vec<AfterPullHook>,
    pub servers: Vec<ServerSpec>,
    /// One line for every entry that was left out, and why.
    pub problems: Vec<String>,
}

impl TreeSettings {
    /// The pull policy, with the dependency paths filled in for `lockfile` when none were written.
    pub fn policy(&self, lockfile: Option<&str>) -> PullPolicy {
        let dependency_paths = if self.dependency_paths.is_empty() {
            let mut paths = vec!["package.json".to_string()];
            paths.extend(lockfile.map(str::to_string));
            paths
        } else {
            self.dependency_paths.clone()
        };
        PullPolicy {
            blocked: self.blocked.clone(),
            dependency_paths,
        }
    }

    pub fn server_policies(&self) -> Vec<ServerPolicy> {
        self.servers.iter().map(ServerSpec::policy).collect()
    }
}
/// The settings in `values` (the `[watch]` section with the defaults filled in).
pub fn settings_of(values: &[(String, Value)]) -> TreeSettings {
    let mut problems = Vec::new();
    let branch = text(values, "PULL_BRANCH", "main");
    let remote = text(values, "PULL_REMOTE", &format!("origin/{branch}"));
    let blocked = pull::blocked_paths(values, &mut problems);
    let allow_roles = pull::allow_roles(values, &mut problems);
    let after_pull = pull::after_pull(values, &mut problems);
    let servers = server::servers(values, &mut problems);
    TreeSettings {
        pull: config::typed::flag(values, "PULL"),
        branch,
        remote,
        blocked,
        allow_roles,
        dependency_paths: config::typed::strings(values, "PULL_DEPENDENCY_PATHS"),
        after_pull,
        servers,
        problems,
    }
}

/// The directory the clone group keeps its log and pid files in: `[watch] log_dir`, relative to the root.
pub fn log_dir_of(root: &std::path::Path, values: &[(String, Value)]) -> PathBuf {
    root.join(text(values, "LOG_DIR", "log"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::values;

    #[test]
    fn the_defaults_are_off_with_main_and_origin_main_and_nothing_listed() {
        let settings = settings_of(&values(&[]));
        assert!(!settings.pull);
        assert_eq!(
            (settings.branch.as_str(), settings.remote.as_str()),
            ("main", "origin/main")
        );
        assert!(settings.blocked.is_empty() && settings.after_pull.is_empty() && settings.servers.is_empty());
        assert!(settings.problems.is_empty());
        // Failing example: an explicit remote and branch win; a blank remote falls back to `origin/<branch>`.
        let named = settings_of(&values(&[
            ("PULL", Value::Bool(true)),
            ("PULL_BRANCH", Value::str("release")),
            ("PULL_REMOTE", Value::str("upstream/release")),
        ]));
        assert!(named.pull);
        assert_eq!(
            (named.branch.as_str(), named.remote.as_str()),
            ("release", "upstream/release")
        );
        let blank = settings_of(&values(&[
            ("PULL_BRANCH", Value::str("release")),
            ("PULL_REMOTE", Value::str("  ")),
        ]));
        assert_eq!(blank.remote, "origin/release");
    }

    #[test]
    fn the_policy_fills_in_the_dependency_paths_only_when_none_were_written() {
        let settings = settings_of(&values(&[(
            "PULL_BLOCKED",
            Value::strs(&["data/db.sqlite3 = the database came from the remote"]),
        )]));
        let policy = settings.policy(Some("bun.lock"));
        assert_eq!(policy.dependency_paths, ["package.json", "bun.lock"]);
        assert_eq!(policy.blocked[0].prefix, "data/db.sqlite3");
        assert_eq!(policy.blocked[0].reason, "the database came from the remote");
        assert_eq!(settings.policy(None).dependency_paths, ["package.json"]);
        let written = settings_of(&values(&[("PULL_DEPENDENCY_PATHS", Value::strs(&["Cargo.lock"]))]));
        assert_eq!(written.policy(Some("bun.lock")).dependency_paths, ["Cargo.lock"]);
    }
}
