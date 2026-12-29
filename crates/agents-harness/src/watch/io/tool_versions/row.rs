//! One CLI's row: its installed version, read with `<command> --version`, put next to the newest release.
//!
//! The CLIs are read on one thread each, and inside a CLI the installed version and the latest release are read side by side, so the slowest read decides how long a
//! pass takes. A read that fails becomes part of the row; the row is never dropped.

use std::path::Path;
use std::thread;

use super::latest::{failure, fetch_latest};
use super::store::fresh_release;
use super::{ToolSpec, ToolVersions};
use crate::msg;
use crate::process::{self, Failure as ProcessFailure};
use crate::watch::core::tools::parse_tool_version;
use crate::watch::core::types::machine::ToolVersionRow;
use crate::watch::io::releases_cache::{self, Release};

/// The limit on `<command> --version` (seconds).
const VERSION_TIMEOUT_SECONDS: u64 = 10;

/// What `<command> --version` gave: the version, or why there is none.
pub fn read_installed(command: &str) -> Result<String, String> {
    let cwd = std::env::current_dir().unwrap_or_else(|_| Path::new(".").to_path_buf());
    match process::timed::run(Path::new(command), &["--version"], &cwd, VERSION_TIMEOUT_SECONDS) {
        Ok(done) => {
            parse_tool_version(&done.stdout).ok_or_else(|| msg!("watch.tools.no_version", "出力にバージョンが無い"))
        }
        Err(ProcessFailure::Spawn(error)) => Err(error.to_string()),
        Err(ProcessFailure::Timeout) => Err(msg!(
            "watch.tools.version_timeout",
            "{seconds} 秒で終わらなかった",
            seconds = VERSION_TIMEOUT_SECONDS
        )),
    }
}

/// The row for a CLI whose reading thread failed unexpectedly: the row stays, with the reason.
fn broken_row(command: &str) -> ToolVersionRow {
    ToolVersionRow {
        name: command.to_string(),
        version: None,
        error: Some(msg!("watch.tools.read_failed", "読み取りに失敗した")),
        latest: None,
        latest_error: None,
    }
}

/// What asking needs, the same for every CLI of one read.
pub(super) struct Ask<'a> {
    pub(super) api: &'a str,
    pub(super) now_ms: i64,
    pub(super) user_agent: &'a str,
    /// Sent as `Authorization` when there is one.
    pub(super) token: Option<&'a str>,
    /// A back-off is in force: nothing is asked.
    pub(super) blocked: bool,
}

/// What one CLI's read gave.
pub(super) struct ReadOne {
    pub(super) row: ToolVersionRow,
    /// When asking is allowed again, if GitHub said so in this read.
    pub(super) blocked_until_ms: Option<i64>,
    /// Whether a request went out.
    pub(super) asked: bool,
    /// The version GitHub answered with in this read (what is worth storing).
    pub(super) fetched: Option<String>,
}

impl ReadOne {
    fn broken(command: &str) -> ReadOne {
        ReadOne {
            row: broken_row(command),
            blocked_until_ms: None,
            asked: false,
            fetched: None,
        }
    }
}

/// One row. `before` is the last result in this process and `known` what the disk holds, either of which a failed `latest` is carried over from;
/// `fresh` is the stored answer that is young enough to use without asking.
fn read_one(
    tool: &ToolSpec,
    before: Option<&ToolVersionRow>,
    known: Option<&Release>,
    fresh: Option<&Release>,
    ask: &Ask,
) -> ReadOne {
    let (installed, latest) = thread::scope(|scope| {
        let latest = scope.spawn(|| match fresh {
            Some(release) => Ok((release.latest.clone(), false)),
            None if ask.blocked => Err(failure(msg!(
                "watch.tools.backing_off",
                "GitHub のレート制限中（再試行まで待機中）"
            ))),
            None => {
                fetch_latest(ask.api, &tool.repo, ask.now_ms, ask.user_agent, ask.token).map(|latest| (latest, true))
            }
        });
        let installed = read_installed(&tool.command);
        (installed, latest.join().unwrap_or_else(|_| Err(failure(String::new()))))
    });
    let (version, error) = match installed {
        Ok(version) => (Some(version), None),
        Err(reason) => (None, Some(reason)),
    };
    match latest {
        Ok((latest, asked)) => ReadOne {
            row: ToolVersionRow {
                name: tool.command.clone(),
                version,
                error,
                latest: Some(latest.clone()),
                latest_error: None,
            },
            blocked_until_ms: None,
            asked,
            fetched: asked.then_some(latest),
        },
        Err(failure) => ReadOne {
            row: ToolVersionRow {
                name: tool.command.clone(),
                version,
                error,
                latest: before
                    .and_then(|row| row.latest.clone())
                    .or_else(|| known.map(|release| release.latest.clone())),
                latest_error: Some(failure.reason),
            },
            blocked_until_ms: failure.blocked_until_ms,
            asked: !ask.blocked,
            fetched: None,
        },
    }
}

impl ToolVersions {
    /// One thread per CLI: each waits on its own `--version` and request, and the slowest decides how long this takes.
    pub(super) fn read_all(&self, stored: &releases_cache::ReleaseCache, ask: &Ask) -> Vec<ReadOne> {
        let previous: Vec<ToolVersionRow> = self.cache.as_ref().map_or_default(|cache| cache.rows.clone());
        thread::scope(|scope| {
            let handles: Vec<_> = self
                .tools
                .iter()
                .map(|tool| {
                    let before = previous.iter().find(|row| row.name == tool.command);
                    let known = stored.releases.get(&tool.repo);
                    let young = fresh_release(stored, &tool.repo, ask.now_ms, self.ttl_ms);
                    scope.spawn(move || read_one(tool, before, known, young, ask))
                })
                .collect();
            handles
                .into_iter()
                .zip(&self.tools)
                .map(|(handle, tool)| handle.join().unwrap_or_else(|_| ReadOne::broken(&tool.command)))
                .collect()
        })
    }
}
