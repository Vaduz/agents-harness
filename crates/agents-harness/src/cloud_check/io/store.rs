//! What the Organizer's side keeps on this machine: the id of the cloud session and the runs it asked for, under `<state>/agents-harness/cloud-check/<repo>/`. Never in the repository and never on GitHub
//! (→ docs/decisions/tasks.md#pr-のチェックはクラウドのセッションで実行し印と-digest-の付いた結果を読む).

use std::fs;
use std::path::PathBuf;

use serde_json::{Value, json};

use crate::message::io::dirs::{Dirs, ensure_private};
use crate::message::io::store::write_private;
use crate::msg;

/// One run that was asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub issue: String,
    pub pr: u64,
    pub nonce: String,
    pub commit: String,
    pub steps: Vec<String>,
    /// When it was asked for, in milliseconds since 1970.
    pub asked_ms: i64,
}

pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn of(dirs: &Dirs, repo: &str) -> Store {
        Store {
            dir: dirs.beside("cloud-check").join(repo),
        }
    }

    fn make(&self) -> Result<(), String> {
        if let Some(root) = self.dir.parent() {
            ensure_private(root)?;
        }
        ensure_private(&self.dir)
    }

    pub fn session(&self) -> Option<String> {
        let text = fs::read_to_string(self.dir.join("session")).ok()?;
        Some(text.trim().to_string()).filter(|id| !id.is_empty())
    }

    pub fn set_session(&self, id: &str) -> Result<(), String> {
        self.make()?;
        write_private(&self.dir.join("session"), id.as_bytes())
    }

    pub fn forget_session(&self) -> Result<(), String> {
        match fs::remove_file(self.dir.join("session")) {
            Err(err) if err.kind() != std::io::ErrorKind::NotFound => Err(msg!(
                "cloud_check.forget_failed",
                "セッションの id のファイルを消せない: {err}",
                err = err
            )),
            _ => Ok(()),
        }
    }

    fn request_file(&self, issue: &str) -> PathBuf {
        let safe: String = issue
            .chars()
            .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' })
            .collect();
        self.dir.join(format!("issue-{safe}.json"))
    }

    pub fn write(&self, request: &Request) -> Result<(), String> {
        self.make()?;
        let text = json!({
            "issue": request.issue,
            "pr": request.pr,
            "nonce": request.nonce,
            "commit": request.commit,
            "steps": request.steps,
            "asked_ms": request.asked_ms,
        })
        .to_string();
        write_private(&self.request_file(&request.issue), text.as_bytes())
    }

    /// The last run asked for on `issue`.
    pub fn read(&self, issue: &str) -> Option<Request> {
        let value: Value = serde_json::from_str(&fs::read_to_string(self.request_file(issue)).ok()?).ok()?;
        let text = |key: &str| value.get(key)?.as_str().map(str::to_string);
        Some(Request {
            issue: text("issue")?,
            pr: value.get("pr")?.as_u64()?,
            nonce: text("nonce")?,
            commit: text("commit")?,
            steps: value
                .get("steps")?
                .as_array()?
                .iter()
                .map(|step| step.as_str().map(str::to_string))
                .collect::<Option<Vec<_>>>()?,
            asked_ms: value.get("asked_ms")?.as_i64()?,
        })
    }
}
