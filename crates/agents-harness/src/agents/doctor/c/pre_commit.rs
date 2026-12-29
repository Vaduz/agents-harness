//! The settings and plan of the checks before commit, read by C12, C13, and C30.

use crate::agents::doctor::common::root;
use crate::agents::doctor::common::settings::section;
use crate::agents::doctor::common::spawn::run;
use crate::agents::doctor::row::{Origin, Row, disabled};
use crate::config::typed;
use crate::config::value::Value;
use crate::msg;
use crate::pin;
use crate::pyjson::value::Json as J;

/// What building the check plan came to: the exit code, the plan, and whether it did not end in time (the exit code and
/// the plan mean nothing then).
pub(super) struct PlanRun {
    pub(super) code: i32,
    pub(super) plan: Option<J>,
    pub(super) timed_out: bool,
}

/// Has this executable build the check plan (`check <args> --plan --json`) and reads it.
///
/// The `pre-commit` and `--harness` modes narrow the plan to the `docs_only` steps when only documents are staged. To keep
/// the result of the check independent of the index, the plan of a derived repository's steps is built with `all`, which
/// does not narrow it.
pub(super) fn plan_of(args: &[&str]) -> PlanRun {
    let exe = pin::exe::current_exe().map_or_default(|path| path.to_string_lossy().into_owned());
    let mut argv = vec![exe.as_str(), "check"];
    argv.extend_from_slice(args);
    argv.extend(["--plan", "--json"]);
    let out = run(&argv, root());
    PlanRun {
        code: out.code,
        plan: crate::pyjson::load::loads(&out.stdout).ok(),
        timed_out: out.timed_out,
    }
}

/// The settings of the check before commit in `[git]`: whether it is enabled, the steps, and the provider.
pub(super) struct PreCommitSettings {
    pub(super) enabled: bool,
    pub(super) steps: Vec<Value>,
    pub(super) provider: String,
}

/// Reads the settings of the check before commit in `[git]`.
pub(super) fn pre_commit_settings() -> PreCommitSettings {
    let git = section("git");
    let steps = match typed::get(&git, "PRE_COMMIT_STEPS") {
        Some(Value::List(items)) => items.clone(),
        _ => Vec::new(),
    };
    PreCommitSettings {
        enabled: typed::truthy(&git, "PRE_COMMIT_ENABLED"),
        steps,
        provider: typed::python_text(&git, "PRE_COMMIT_PROVIDER"),
    }
}

/// The commands of the steps that are table rows (`cmd`); a row without a text `cmd` has none.
pub(super) fn step_commands(steps: &[Value]) -> Vec<String> {
    steps
        .iter()
        .filter_map(|step| match step {
            Value::Table(pairs) => pairs
                .iter()
                .find(|(key, _)| key == "cmd")
                .and_then(|(_, cmd)| match cmd {
                    Value::Str(text) => Some(text.clone()),
                    _ => None,
                }),
            _ => None,
        })
        .collect()
}

/// The row of an item (C12, C13) for the case where `[git.pre_commit] enabled = false` turns the checks before commit off
/// (`disabled`, with the reason in evidence).
pub(super) fn disabled_row(id: &str, origin: Origin) -> Vec<Row> {
    vec![disabled(
        id,
        &msg!(
            "doctor.pre_commit_disabled",
            "[git.pre_commit] enabled = false（設定で無効）"
        ),
        None,
        origin,
    )]
}

/// The note put in evidence when `[git.pre_commit] steps` is empty.
pub(super) fn steps_empty_note() -> String {
    msg!("doctor.steps_empty", "[git.pre_commit] steps が空（未設定）")
}

/// The ids of steps (table rows only).
pub(super) fn step_ids(steps: &[Value]) -> Vec<J> {
    steps
        .iter()
        .filter_map(|step| match step {
            Value::Table(pairs) => Some(pairs.iter().find(|(key, _)| key == "id").map_or(J::Null, |(_, value)| {
                crate::agents::doctor::common::settings::value_json(value)
            })),
            _ => None,
        })
        .collect()
}
