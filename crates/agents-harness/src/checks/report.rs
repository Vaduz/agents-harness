//! What is printed at the end: the results (text or `--json`), the note for when there is no stage to run, and the answer of
//! `--plan`.

use super::plan::Idle;
use super::progress::Sink;
use super::row::Row;
use super::steps::Step;
use crate::msg;
use crate::pyjson::{self, value::Json};
use crate::pytext;

/// The form the results and the answer of `--plan` are printed in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Format {
    /// Lines for people.
    Text,
    /// JSON (`--json`).
    Json,
}

/// The key of `--plan --json` that holds the lanes (a lane name to the array of step ids). Doctor's C13 reads the plan by
/// this key, so the writer and the reader share the one name.
pub(crate) const LANES_KEY: &str = "lanes";

fn pretty(value: &Json) -> String {
    pyjson::dump::dumps_with(value, Some(2), false)
}

/// The answer of `--plan` (without `--json`, in the form of Python's dict repr).
pub(super) fn plan_text(mode: &str, lanes: &[(String, Vec<Step>)], fixed: &[&str], format: Format) -> String {
    if format == Format::Json {
        let lanes_json = Json::Object(
            lanes
                .iter()
                .map(|(name, steps)| {
                    (
                        name.clone(),
                        Json::strings(&steps.iter().map(|step| step.id.clone()).collect::<Vec<_>>()),
                    )
                })
                .collect(),
        );
        return pretty(&Json::object(vec![
            ("mode", Json::str(mode)),
            (
                "fixed",
                Json::strings(&fixed.iter().map(|id| (*id).to_string()).collect::<Vec<_>>()),
            ),
            (LANES_KEY, lanes_json),
        ]));
    }
    let list = |items: &[String]| {
        format!(
            "[{}]",
            items
                .iter()
                .map(|item| pytext::py_repr_str(item))
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    let lanes_text = lanes
        .iter()
        .map(|(name, steps)| {
            format!(
                "{}: {}",
                pytext::py_repr_str(name),
                list(&steps.iter().map(|step| step.id.clone()).collect::<Vec<_>>())
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "{{'mode': {}, 'fixed': {}, 'lanes': {{{lanes_text}}}}}",
        pytext::py_repr_str(mode),
        list(&fixed.iter().map(|id| (*id).to_string()).collect::<Vec<_>>())
    )
}

/// One line for when there is no step to run.
pub(super) fn no_steps(why: Idle) -> String {
    match why {
        Idle::NarrowedAway => msg!(
            "check.no_steps_docs_only",
            "commit するのが文書だけで、docs_only = true のステップが無いので、固定のステップ以外は実行していない"
        ),
        Idle::NoSteps => msg!(
            "check.no_steps",
            "[git.pre_commit] steps が空なので、固定のステップ以外は実行していない。コマンドでチェックするには、.config/agent-harness.toml の [git.pre_commit] steps に追加する"
        ),
    }
}

/// Prints the results. With `--json`, the results go to standard output as JSON and the note for empty steps (`idle`) goes
/// to standard error. Otherwise, the lines come first (unless the end lines of the progress, which `sink` says, already
/// showed them), then the note for empty steps, then the notice lines of the stages that passed, then the output of the
/// failed stages.
/// Returns the stages that failed (those not started by failFast are not counted).
pub(super) fn report(results: &[Row], idle: Option<Idle>, format: Format, sink: Sink) -> Vec<&Row> {
    let failed: Vec<&Row> = results.iter().filter(|row| row.failed()).collect();
    let empty = idle.map(no_steps);
    match format {
        Format::Json => {
            println!("{}", pretty(&Json::Array(results.iter().map(Row::json).collect())));
            if let Some(empty) = empty {
                eprintln!("{empty}");
            }
        }
        Format::Text => {
            if !sink.lists_results() {
                for row in results {
                    println!("{}", row.line());
                }
            }
            if let Some(empty) = empty {
                println!("{empty}");
            }
            for line in results.iter().flat_map(Row::notices) {
                println!("{line}");
            }
            for row in &failed {
                println!("\n--- {} ({}) ---\n{}", row.id, row.cmd, row.output.trim());
            }
        }
    }
    failed
}
