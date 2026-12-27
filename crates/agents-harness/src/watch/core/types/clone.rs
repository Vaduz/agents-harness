//! The clone group: what the remote has that HEAD does not, the repository, the last pull, the dev servers, and the tail of their access logs. Every part is empty while the group is off (the default).

use serde_json::{Value, json};

/// One commit that arrived, with only what gets displayed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IncomingCommit {
    pub sha: String,
    pub subject: String,
    pub author: String,
    pub at_ms: i64,
}

impl IncomingCommit {
    pub fn to_json(&self) -> Value {
        json!({ "sha": self.sha, "subject": self.subject, "author": self.author, "atMs": self.at_ms })
    }
}

/// Everything that came in from the remote. The `total_*` counts are separate so the view can say how many were left out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IncomingView {
    pub now_ms: i64,
    pub from_sha: String,
    pub to_sha: String,
    /// What is shown, after the cap.
    pub commits: Vec<IncomingCommit>,
    pub total_commits: u32,
    pub files: Vec<String>,
    pub total_files: u32,
    pub insertions: u32,
    pub deletions: u32,
    /// One line saying what will happen because of this.
    pub plan: String,
}

impl IncomingView {
    pub fn to_json(&self) -> Value {
        json!({
            "nowMs": self.now_ms,
            "fromSha": self.from_sha,
            "toSha": self.to_sha,
            "commits": self.commits.iter().map(IncomingCommit::to_json).collect::<Vec<_>>(),
            "totalCommits": self.total_commits,
            "files": self.files,
            "totalFiles": self.total_files,
            "insertions": self.insertions,
            "deletions": self.deletions,
            "plan": self.plan,
        })
    }
}

/// One row in an access pane. A None `method` means the line did not parse and is shown as it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccessRow {
    /// When the row was seen (epoch ms). None for rows that were already in the file before watching started.
    pub at_ms: Option<i64>,
    pub method: Option<String>,
    /// The path, or the unparsed line itself.
    pub target: String,
    pub status: Option<u16>,
    /// Duration in milliseconds, or None when it could not be read.
    pub ms: Option<u64>,
}

impl AccessRow {
    pub fn to_json(&self) -> Value {
        json!({
            "atMs": self.at_ms,
            "method": self.method,
            "target": self.target,
            "status": self.status,
            "ms": self.ms,
        })
    }
}

/// One access-log pane. `file` is the log being read, shown in the heading.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccessPane {
    pub file: Option<String>,
    pub rows: Vec<AccessRow>,
}

impl AccessPane {
    pub fn to_json(&self) -> Value {
        json!({ "file": self.file, "rows": self.rows.iter().map(AccessRow::to_json).collect::<Vec<_>>() })
    }
}

named_enum! {
    /// The state of a dev server.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum ServerState {
        Up => "up",
        Down => "down",
        Busy => "busy",
    }
}

/// One server's row, with only the columns the watcher needs (the clone group).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WatchServerRow {
    pub server: String,
    pub state: ServerState,
    /// None when the URL cannot be read.
    pub url: Option<String>,
    pub mode: Option<String>,
    pub owner: Option<String>,
    pub uptime_seconds: Option<u64>,
    /// Files this server's stdout collects in, which the access pane reads.
    pub log_files: Vec<String>,
}

impl WatchServerRow {
    pub fn to_json(&self) -> Value {
        json!({
            "server": self.server,
            "state": self.state.as_str(),
            "url": self.url,
            "mode": self.mode,
            "owner": self.owner,
            "uptimeSeconds": self.uptime_seconds,
            "logFiles": self.log_files,
        })
    }
}

/// The repository a watch with the clone group on looks after.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepoView {
    pub root: String,
    pub branch: String,
    pub head: String,
    /// The `<remote>/<branch>` that `behind` is counted against.
    pub remote: String,
    pub behind: u32,
}

impl RepoView {
    pub fn to_json(&self) -> Value {
        json!({ "root": self.root, "branch": self.branch, "head": self.head, "remote": self.remote, "behind": self.behind })
    }
}

/// When the last pull happened and how many commits it brought.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LastPull {
    pub at_ms: i64,
    pub commits: u32,
}
