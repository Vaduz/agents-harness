//! The TypeScript measurer: the bundled checker `src/agents_harness/code/check-size.ts` (run with bun) reads the files with the `typescript`
//! package of the clone and prints the findings as the JSON of `finding`.
//!
//! How the checker counts is in `src/agents_harness/code/sizeMeasure.ts` (→
//! docs/decisions/languages.md#typescript-の大きさは同梱の検査器が構文木から測る). **Every item needs the checker**, so a machine
//! without bun or without `typescript` gets one line saying that nothing was measured and a pass; unlike Rust, the size of a
//! file cannot be judged without it. A checker that fails, or prints what is not the JSON, stops the check.

use super::finding::{self, Finding};
use super::measure::{Context, Outcome};
use crate::{msg, node_checks};

/// The name the checker is launched under (it names the refusals, such as a missing bun) and its place in the package.
pub(super) const NAME: &str = "size";
pub(super) const TARGET: &str = "code/check-size.ts";

/// The extensions of the files the checker reads (the table says the same; this decides whether to run it at all).
fn has_sources(context: &Context) -> bool {
    context
        .tracked
        .iter()
        .any(|rel| context.extensions.iter().any(|extension| rel.ends_with(extension)))
}

/// The flags for the checker: the limits of the two function items (the file size needs none, every counted file is given),
/// then `[size.typescript] args`.
fn flags(context: &Context) -> Vec<String> {
    let mut flags = Vec::new();
    if let Some(limit) = context.limits.function_lines {
        flags.extend(["--function-lines".to_string(), limit.to_string()]);
    }
    if let Some(limit) = context.limits.arguments {
        flags.extend(["--arguments".to_string(), limit.to_string()]);
    }
    flags.extend(context.args.iter().cloned());
    flags
}

/// The outcome of a checker that could not give findings: a missing tool (exit code 127) is one line and a pass; anything
/// else stops the check, with the lines after the first as the detail.
fn refused(message: &str, code: i32) -> Outcome {
    if code == 127 {
        return Outcome {
            notes: vec![format!(
                "— {}",
                msg!(
                    "size.typescript.not_measured",
                    "typescript: 測っていない（{why}）",
                    why = message
                )
            )],
            ..Outcome::default()
        };
    }
    let mut lines = message.lines();
    let head = lines.next().unwrap_or("");
    let mut notes = vec![format!(
        "✗ {}",
        msg!("size.typescript.failed", "typescript: {why}", why = head)
    )];
    notes.extend(lines.map(str::to_string));
    Outcome {
        notes,
        failed: true,
        ..Outcome::default()
    }
}

/// The findings of a checker's output, or the outcome that stops the check when it is not the JSON of `finding`.
fn read(output: &str) -> Result<Vec<Finding>, Outcome> {
    finding::parse(output).map_err(|err| Outcome {
        notes: vec![format!(
            "✗ {}",
            msg!(
                "size.typescript.bad_output",
                "typescript: チェッカーの出力を読めない: {err}",
                err = err
            )
        )],
        failed: true,
        ..Outcome::default()
    })
}

/// The outcome of what running the checker gave: its output, or the refusal.
fn outcome_of(run: Result<String, (String, i32)>) -> Outcome {
    match run {
        Ok(output) => match read(&output) {
            Ok(findings) => Outcome {
                findings,
                ..Outcome::default()
            },
            Err(stopped) => stopped,
        },
        Err((message, code)) => refused(&message, code),
    }
}

pub(super) fn measure(context: &Context) -> Outcome {
    if !has_sources(context) {
        return Outcome::default();
    }
    outcome_of(node_checks::capture::capture(
        NAME,
        TARGET,
        context.root,
        &flags(context),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::languages::size::Limits;
    use std::path::Path;

    fn context(tracked: &[String], limits: Limits, args: Vec<String>) -> Context<'_> {
        Context {
            root: Path::new("/nonexistent"),
            tracked,
            extensions: &[".ts", ".tsx"],
            limits,
            args,
        }
    }

    const LIMITS: Limits = Limits {
        file_lines: Some(300),
        function_lines: Some(100),
        arguments: Some(7),
    };

    /// Passing example: the limits of the two function items and the added arguments are given, in that order. Failing
    /// example: an item that is not judged gives no flag, and the file limit is never a flag.
    #[test]
    fn the_flags_are_the_function_limits_then_the_added_arguments() {
        let tracked = Vec::new();
        let added = vec!["--roots".to_string(), "src".to_string()];
        assert_eq!(
            flags(&context(&tracked, LIMITS, added.clone())),
            ["--function-lines", "100", "--arguments", "7", "--roots", "src"]
        );
        let only_files = Limits {
            function_lines: None,
            arguments: None,
            ..LIMITS
        };
        assert!(flags(&context(&tracked, only_files, Vec::new())).is_empty());
    }

    /// Passing example: a clone with no TypeScript file is not measured (the checker is not even started). Failing example:
    /// one `.ts` file makes the checker run, which shows as the refusal of the missing root instead of nothing.
    #[test]
    fn a_clone_without_sources_is_not_measured() {
        let none = vec!["README.md".to_string(), "a.rs".to_string()];
        let outcome = measure(&context(&none, LIMITS, Vec::new()));
        assert!(outcome.findings.is_empty() && outcome.notes.is_empty() && !outcome.failed);
        let some = vec!["src/a.ts".to_string()];
        let outcome = measure(&context(&some, LIMITS, Vec::new()));
        assert!(!outcome.notes.is_empty());
    }

    /// Passing example: a missing tool (127) is one line with the leading `— `, and a pass. Failing example: any other exit
    /// code stops, and the detail follows the first line.
    #[test]
    fn a_missing_tool_passes_and_a_failure_stops() {
        let missing = refused("size は bun が要る", 127);
        assert!(!missing.failed);
        assert_eq!(missing.notes.len(), 1);
        assert!(missing.notes[0].starts_with("— typescript: "), "{:?}", missing.notes);
        let failed = refused("検査器が落ちた\n  at x\n  at y", 1);
        assert!(failed.failed);
        assert_eq!(failed.notes.len(), 3);
        assert!(failed.notes[0].starts_with("✗ typescript: "), "{:?}", failed.notes);
        assert_eq!(failed.notes[2], "  at y");
    }

    /// Passing example: an output that is the JSON gives its findings and no note, and the refusal of a missing tool gives
    /// a note and no finding. Failing example: the output that is not the JSON stops, with no finding.
    #[test]
    fn the_outcome_follows_what_the_run_gave() {
        let json = r#"[{"path":"a.ts","kind":"file_lines","name":"","line":1,"value":3}]"#;
        let ok = outcome_of(Ok(json.to_string()));
        assert_eq!((ok.findings.len(), ok.notes.len(), ok.failed), (1, 0, false));
        let missing = outcome_of(Err(("no bun".to_string(), 127)));
        assert_eq!(
            (missing.findings.len(), missing.notes.len(), missing.failed),
            (0, 1, false)
        );
        let bad = outcome_of(Ok("oops".to_string()));
        assert_eq!((bad.findings.len(), bad.failed), (0, true));
    }

    /// Passing example: the JSON of `finding` is read. Failing example: text that is not the JSON stops the check.
    #[test]
    fn output_that_is_not_the_json_stops_the_check() {
        let json = r#"[{"path":"a.ts","kind":"file_lines","name":"","line":1,"value":3}]"#;
        assert_eq!(read(json).map(|found| found.len()).ok(), Some(1));
        let stopped = read("error: bun").expect_err("stops");
        assert!(stopped.failed);
        assert!(stopped.notes[0].starts_with("✗ typescript: "), "{:?}", stopped.notes);
    }
}
