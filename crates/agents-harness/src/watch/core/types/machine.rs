//! The sections about what the machine runs on and talks to: the state of an external service, the ssh-agent, and the versions of the installed CLIs.

use serde_json::{Value, json};

named_enum! {
    /// The state of a service as a status page says it.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum ServiceIndicator {
        None => "none",
        Minor => "minor",
        Major => "major",
        Critical => "critical",
        Maintenance => "maintenance",
        Unknown => "unknown",
    }
}

/// An external service's state (from a statuspage summary).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceCard {
    pub name: String,
    /// The human-readable page, which is what `open` opens, not the summary JSON.
    pub page_url: String,
    pub indicator: ServiceIndicator,
    pub description: String,
    /// Components that are not operational.
    pub degraded: Vec<String>,
    pub error: Option<String>,
}

impl ServiceCard {
    pub fn to_json(&self) -> Value {
        json!({
            "name": self.name,
            "pageUrl": self.page_url,
            "indicator": self.indicator.as_str(),
            "description": self.description,
            "degraded": self.degraded,
            "error": self.error,
        })
    }
}

named_enum! {
    /// Whether an ssh-agent holds keys.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum SshState {
        Loaded => "loaded",
        Empty => "empty",
        NoAgent => "no-agent",
        Unknown => "unknown",
    }
}

/// Whether an ssh-agent holds keys. The row survives a failed read; dropping it would hide the fact that there are no keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SshAgentCard {
    pub state: SshState,
    /// Number of keys loaded (only above zero in the `Loaded` state).
    pub keys: u32,
    /// Why it could not be read, or the agent's own message. None on success.
    pub error: Option<String>,
}

impl SshAgentCard {
    pub fn to_json(&self) -> Value {
        json!({ "state": self.state.as_str(), "keys": self.keys, "error": self.error })
    }
}

/// One CLI's version. The row survives a failed read, for the same reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolVersionRow {
    /// The name shown, which is the command that is run.
    pub name: String,
    /// The installed version (`2.1.236`), or None when unreadable.
    pub version: Option<String>,
    pub error: Option<String>,
    /// The newest version upstream, or None when that could not be fetched.
    pub latest: Option<String>,
    /// Why upstream could not be reached. `latest` may still hold the previous value.
    pub latest_error: Option<String>,
}

impl ToolVersionRow {
    pub fn to_json(&self) -> Value {
        json!({
            "name": self.name,
            "version": self.version,
            "error": self.error,
            "latest": self.latest,
            "latestError": self.latest_error,
        })
    }
}
