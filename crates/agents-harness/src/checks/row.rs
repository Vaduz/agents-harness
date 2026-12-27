//! The result of a stage, and the forms it is shown in: the `--json` object, the line of the result, and the notice lines.

use super::steps::Step;
use crate::pyjson::{self, value::Json};

/// How a stage ended. A stage that was not started (failFast: an earlier stage of its lane failed) keeps the two flags of
/// its stage, which `--json` shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Outcome {
    Passed,
    Failed,
    NotStarted { docs_only: bool, git_env: bool },
}

/// The result of a stage (the order of the `--json` fields).
pub(super) struct Row {
    pub(super) id: String,
    pub(super) lane: String,
    pub(super) cmd: String,
    pub(super) outcome: Outcome,
    pub(super) exit: Option<i32>,
    pub(super) wall: f64,
    pub(super) output: String,
    /// The notice lines of the whole output (`notice_lines`), which `output` may hold only a part of.
    pub(super) notice_texts: Vec<String>,
    /// Held only by the wiring stage (what was read).
    pub(super) note: Option<String>,
}

/// The texts of the lines of the output that begin with `— ` (a stage says there what it did not do and still passed, such
/// as a tool that is missing). How many there can be is not limited.
pub(super) fn notice_lines(out: &str, err: &str) -> Vec<String> {
    format!("{out}{err}")
        .lines()
        .filter_map(|line| line.strip_prefix("— "))
        .map(|text| text.trim_end().to_string())
        .collect()
}

/// Python's `round(x, 3)`.
pub(super) fn round3(seconds: f64) -> f64 {
    (seconds * 1000.0).round() / 1000.0
}

impl Row {
    /// A stage that ran and ended with the exit code `code` (0 is a pass).
    pub(super) fn ran(step: &Step, code: i32, wall: f64, output: String) -> Self {
        let notice_texts = notice_lines(&output, "");
        Self {
            id: step.id.clone(),
            lane: step.lane.clone(),
            cmd: step.cmd.clone(),
            outcome: if code == 0 { Outcome::Passed } else { Outcome::Failed },
            exit: Some(code),
            wall,
            output,
            notice_texts,
            note: None,
        }
    }

    /// A stage that was not started.
    pub(super) fn not_started(step: &Step) -> Self {
        Self {
            id: step.id.clone(),
            lane: step.lane.clone(),
            cmd: step.cmd.clone(),
            outcome: Outcome::NotStarted {
                docs_only: step.docs_only,
                git_env: step.git_env,
            },
            exit: None,
            wall: 0.0,
            output: String::new(),
            notice_texts: Vec::new(),
            note: None,
        }
    }

    /// The same result with the notice lines read from the whole output.
    pub(super) fn with_notices(self, notice_texts: Vec<String>) -> Self {
        Self { notice_texts, ..self }
    }

    pub(super) fn with_note(self, note: String) -> Self {
        Self {
            note: Some(note),
            ..self
        }
    }

    pub(super) fn passed(&self) -> bool {
        self.outcome == Outcome::Passed
    }

    pub(super) fn is_not_started(&self) -> bool {
        matches!(self.outcome, Outcome::NotStarted { .. })
    }

    /// Whether the stage ran and failed (a stage that was not started is not counted).
    pub(super) fn failed(&self) -> bool {
        self.outcome == Outcome::Failed
    }

    pub(super) fn json(&self) -> Json {
        if let Outcome::NotStarted { docs_only, git_env } = self.outcome {
            Json::object(vec![
                ("id", Json::str(&self.id)),
                ("cmd", Json::str(&self.cmd)),
                ("lane", Json::str(&self.lane)),
                ("docs_only", Json::Bool(docs_only)),
                ("git_env", Json::Bool(git_env)),
                ("ok", Json::Bool(false)),
                ("exit", Json::Null),
                ("wall", Json::Float(0.0)),
                ("output", Json::str("")),
                ("skipped", Json::Bool(true)),
            ])
        } else {
            let mut entries = vec![
                ("id", Json::str(&self.id)),
                ("lane", Json::str(&self.lane)),
                ("cmd", Json::str(&self.cmd)),
                ("ok", Json::Bool(self.passed())),
                ("exit", self.exit.map_or(Json::Null, |code| Json::Int(i64::from(code)))),
                ("wall", Json::Float(self.wall)),
                ("output", Json::str(&self.output)),
            ];
            if let Some(note) = &self.note {
                entries.push(("note", Json::str(note)));
            }
            Json::object(entries)
        }
    }

    /// The mark at the head of a line of the result: `—` for a stage that was not started, `✓` for a pass, `✗` for a failure.
    fn mark(&self) -> &'static str {
        match self.outcome {
            Outcome::NotStarted { .. } => "—",
            Outcome::Passed => "✓",
            Outcome::Failed => "✗",
        }
    }

    /// One line of the result as text.
    pub(super) fn line(&self) -> String {
        let note = self
            .note
            .as_ref()
            .filter(|note| !note.is_empty())
            .map_or(String::new(), |note| format!("  {note}"));
        format!(
            "{} {}/{}  {}s{note}",
            self.mark(),
            self.lane,
            self.id,
            pyjson::dump::float_repr(self.wall)
        )
    }

    /// The notice lines of a stage that passed (`notice_lines`), each with the stage's lane and id in front. A failed stage or
    /// a stage that was not started has none (the output of a failed stage is printed).
    pub(super) fn notices(&self) -> Vec<String> {
        if !self.passed() {
            return Vec::new();
        }
        self.notice_texts
            .iter()
            .map(|text| format!("— {}/{}: {}", self.lane, self.id, text))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOT_STARTED: Outcome = Outcome::NotStarted {
        docs_only: false,
        git_env: false,
    };

    fn row(outcome: Outcome, note: Option<&str>) -> Row {
        Row {
            id: "lint".to_string(),
            lane: "fast".to_string(),
            cmd: "run lint".to_string(),
            outcome,
            exit: Some(i32::from(outcome == Outcome::Failed)),
            wall: 2.0,
            output: String::new(),
            notice_texts: Vec::new(),
            note: note.map(str::to_string),
        }
    }

    fn with_output(outcome: Outcome, output: &str) -> Row {
        Row {
            output: output.to_string(),
            notice_texts: notice_lines(output, ""),
            ..row(outcome, None)
        }
    }

    fn step() -> Step {
        Step {
            id: "lint".to_string(),
            cmd: "run lint".to_string(),
            lane: "fast".to_string(),
            docs_only: true,
            git_env: false,
        }
    }

    #[test]
    fn notices_are_the_dash_lines_of_a_stage_that_passed() {
        // Failing example: a passed stage whose output has `— ` lines among others shows those lines only, each with the
        // lane and the id; the line need not be the first.
        let output = "running 3 tests\n— rust: カバレッジは測っていない（x が無い）。入れる: y\n✓ ok\n— 二つ目\n";
        assert_eq!(
            with_output(Outcome::Passed, output).notices(),
            [
                "— fast/lint: rust: カバレッジは測っていない（x が無い）。入れる: y",
                "— fast/lint: 二つ目"
            ]
        );
        // Passing examples: lines that do not begin with `— ` (a marker in the middle, `· `, a hyphen), a stage with no output, a
        // failed stage (its whole output is printed elsewhere) and a stage that was not started give none.
        for output in ["a — b\n· rust: 判定しない\n- 項目\n—区切りなし\n", ""] {
            assert!(with_output(Outcome::Passed, output).notices().is_empty(), "{output:?}");
        }
        assert!(with_output(Outcome::Failed, "— 知らせ\n").notices().is_empty());
        assert!(with_output(NOT_STARTED, "— 知らせ\n").notices().is_empty());
    }

    #[test]
    fn mark_tells_a_stage_that_was_not_started_from_a_pass_and_a_failure() {
        assert_eq!(row(Outcome::Passed, None).mark(), "✓");
        assert_eq!(row(Outcome::Failed, None).mark(), "✗");
        assert_eq!(row(NOT_STARTED, None).mark(), "—");
    }

    #[test]
    fn line_adds_the_note_only_when_it_is_not_empty() {
        assert_eq!(row(Outcome::Passed, None).line(), "✓ fast/lint  2.0s");
        assert_eq!(row(Outcome::Passed, Some("")).line(), "✓ fast/lint  2.0s");
        assert_eq!(row(Outcome::Passed, Some("読んだ")).line(), "✓ fast/lint  2.0s  読んだ");
    }

    #[test]
    fn a_failed_stage_is_not_a_stage_that_was_not_started() {
        let failed = row(Outcome::Failed, None);
        let skipped = row(NOT_STARTED, None);
        assert!(failed.failed() && !failed.passed());
        assert!(!skipped.failed() && !skipped.passed());
        assert!(row(Outcome::Passed, None).passed());
    }

    #[test]
    fn a_stage_that_ran_is_a_pass_exactly_when_its_exit_code_is_zero() {
        let ran = |code| Row::ran(&step(), code, 1.5, "out".to_string());
        assert!(ran(0).passed());
        assert!(ran(1).failed());
        assert!(ran(-9).failed());
        let row = ran(3);
        assert_eq!((row.exit, row.wall, row.output.as_str()), (Some(3), 1.5, "out"));
        assert_eq!(
            (row.id.as_str(), row.lane.as_str(), row.cmd.as_str()),
            ("lint", "fast", "run lint")
        );
    }

    #[test]
    fn json_keeps_the_field_order_of_each_form() {
        let keys = |row: &Row| -> Vec<String> {
            let Json::Object(entries) = row.json() else {
                panic!("not an object");
            };
            entries.into_iter().map(|(key, _)| key).collect()
        };
        assert_eq!(
            keys(&Row::not_started(&step())),
            [
                "id",
                "cmd",
                "lane",
                "docs_only",
                "git_env",
                "ok",
                "exit",
                "wall",
                "output",
                "skipped"
            ]
        );
        let ran = Row::ran(&step(), 0, 1.0, String::new());
        assert_eq!(keys(&ran), ["id", "lane", "cmd", "ok", "exit", "wall", "output"]);
        assert_eq!(
            keys(&ran.with_note("n".to_string())),
            ["id", "lane", "cmd", "ok", "exit", "wall", "output", "note"]
        );
    }

    #[test]
    fn json_of_a_stage_that_was_not_started_carries_the_flags_of_its_stage() {
        let text = pyjson::dump::dumps_with(&Row::not_started(&step()).json(), None, false);
        assert!(text.contains("\"docs_only\": true"), "{text}");
        assert!(text.contains("\"git_env\": false"), "{text}");
        assert!(
            text.contains("\"ok\": false") && text.contains("\"exit\": null"),
            "{text}"
        );
        assert!(text.contains("\"skipped\": true"), "{text}");
    }
}
