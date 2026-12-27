//! A stage: what one is, and how the stages of a derived repository are read from the settings.

use crate::config::{self, value::Value};
use crate::{msg, pytext};

/// One stage.
#[derive(Clone)]
pub(super) struct Step {
    pub(super) id: String,
    pub(super) cmd: String,
    pub(super) lane: String,
    pub(super) docs_only: bool,
    /// Whether to pass the environment that git gave the hook as it is (a stage of the derived repository itself). If
    /// false, `GIT_*` is dropped (a stage of the harness itself).
    pub(super) git_env: bool,
}

/// Python's `repr()` (of a configuration value. A table is in dict form, and a sequence in list form). Put in the line
/// that reports a broken step.
fn py_repr(value: &Value) -> String {
    match value {
        Value::Str(text) => pytext::py_repr_str(text),
        Value::List(items) => format!("[{}]", items.iter().map(py_repr).collect::<Vec<_>>().join(", ")),
        Value::Table(entries) => format!(
            "{{{}}}",
            entries
                .iter()
                .map(|(key, item)| format!("{}: {}", pytext::py_repr_str(key), py_repr(item)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        other => other.python_str(),
    }
}

/// Reads the stages from the settings. Ones with a broken form are dropped, and the reason is output to stderr.
pub(super) fn from_settings(values: &[(String, Value)]) -> Vec<Step> {
    let raw = match config::typed::get(values, "PRE_COMMIT_STEPS") {
        Some(Value::List(items)) => items.clone(),
        _ => Vec::new(),
    };
    let mut out = Vec::new();
    for item in raw {
        let field = |key: &str| match &item {
            Value::Table(entries) => entries
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value.clone()),
            _ => None,
        };
        let id = field("id").filter(Value::truthy);
        let cmd = field("cmd").filter(Value::truthy);
        let (Some(id), Some(cmd)) = (id, cmd) else {
            eprintln!(
                "{}",
                msg!(
                    "check.bad_step",
                    "step の形が違う（id と cmd が要る）: {step}",
                    step = py_repr(&item)
                )
            );
            continue;
        };
        let lane = field("lane")
            .filter(Value::truthy)
            .map_or_else(|| "default".to_string(), |lane| lane.python_str());
        out.push(Step {
            id: id.python_str(),
            cmd: cmd.python_str(),
            lane,
            docs_only: field("docs_only").is_some_and(|value| value.truthy()),
            git_env: false,
        });
    }
    out
}
