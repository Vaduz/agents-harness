//! The progress shown while the stages run: where the lines go, the plan lines, the start line, and the live region of a
//! terminal.

use super::live;
use super::plan::at_once;
use super::report::Format;
use super::row::Row;
use super::steps::Step;
use super::wiring::WIRING_LANE;
use crate::msg;

/// Where the progress lines (the plan, the start and the end of each stage) go. One line is one write, so the lines of
/// lanes that run at the same time do not mix (→ docs/decisions/checks.md#commit-前の検査は回している間の進行を標準出力に出す).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Sink {
    /// Standard output (the default). The end lines are the lines of the result.
    Stdout,
    /// Standard error. With `--json`, standard output keeps only the JSON of the results.
    Stderr,
    /// Nothing (`-q`).
    Off,
}

impl Sink {
    pub(super) fn of(format: Format, quiet: bool) -> Self {
        match (quiet, format) {
            (true, _) => Self::Off,
            (false, Format::Json) => Self::Stderr,
            (false, Format::Text) => Self::Stdout,
        }
    }

    fn line(self, text: &str) {
        match self {
            Self::Stdout => println!("{text}"),
            Self::Stderr => eprintln!("{text}"),
            Self::Off => {}
        }
    }

    /// Whether the end lines already showed the lines of the result (so the result is not listed again at the end).
    pub(super) fn lists_results(self) -> bool {
        self == Self::Stdout
    }
}

/// The progress as the stages see it: the lines go to the `Sink`, except on a terminal, where the live region (`live`) shows
/// which stage is running in each lane and the end lines stay above it (→
/// docs/decisions/checks.md#commit-前の検査は回している間の進行を標準出力に出す).
pub(super) struct Progress {
    pub(super) sink: Sink,
    screen: Option<live::Screen>,
}

impl Progress {
    /// The screen is used only when the progress goes to standard output and the region fits the terminal.
    pub(super) fn new(sink: Sink, lanes: &[(String, Vec<Step>)], size: Option<(usize, usize)>) -> Self {
        let screen = (sink == Sink::Stdout)
            .then(|| live::region_width(size, lanes.len()))
            .flatten()
            .map(|width| {
                let totals: Vec<(String, usize)> =
                    lanes.iter().map(|(name, steps)| (name.clone(), steps.len())).collect();
                live::Screen::new(&totals, width)
            });
        Self { sink, screen }
    }

    /// Whether the live region is in use.
    pub(super) fn has_screen(&self) -> bool {
        self.screen.is_some()
    }

    pub(super) fn line(&self, text: &str) {
        match &self.screen {
            Some(screen) => screen.fixed(text),
            None => self.sink.line(text),
        }
    }

    pub(super) fn started(&self, lane: &str, id: &str) {
        match &self.screen {
            Some(screen) => screen.started(lane, id),
            None => self.sink.line(&start_line(lane, id)),
        }
    }

    pub(super) fn finished(&self, row: &Row) {
        let line = row.line();
        match &self.screen {
            Some(screen) => screen.ended(&row.lane, &row.id, row.outcome, &line),
            None => self.sink.line(&line),
        }
    }

    pub(super) fn tick(&self) {
        if let Some(screen) = &self.screen {
            screen.tick();
        }
    }

    /// Erases the live region (when the stages are over).
    pub(super) fn end(&self) {
        if let Some(screen) = &self.screen {
            screen.end();
        }
    }
}

/// The line that says a stage started.
fn start_line(lane: &str, id: &str) -> String {
    format!("▶ {lane}/{id}")
}

/// The lines of the plan: one line for the mode and the number of lanes, then one line per lane (the wiring stage that the
/// runner holds itself comes first) with its stages in the order they run.
pub(super) fn plan_lines(mode: &str, lanes: &[(String, Vec<Step>)], fixed: &[&str], parallel: usize) -> Vec<String> {
    let mut out = vec![msg!(
        "check.plan.head",
        "実行計画: {mode}（レーン {count} 本、並行して実行するのは {parallel} 本まで）",
        mode = mode,
        count = lanes.len(),
        parallel = at_once(parallel, lanes.len())
    )];
    out.push(format!("  {WIRING_LANE}: {}", fixed.join(" → ")));
    for (name, steps) in lanes {
        let ids: Vec<&str> = steps.iter().map(|step| step.id.as_str()).collect();
        out.push(format!("  {name}: {}", ids.join(" → ")));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(id: &str, lane: &str) -> Step {
        Step {
            id: id.to_string(),
            cmd: format!("run {id}"),
            lane: lane.to_string(),
            docs_only: false,
            git_env: false,
        }
    }

    #[test]
    fn progress_goes_to_standard_error_with_json_and_nowhere_with_q() {
        assert_eq!(Sink::of(Format::Text, false), Sink::Stdout);
        assert_eq!(Sink::of(Format::Json, false), Sink::Stderr);
        assert_eq!(Sink::of(Format::Text, true), Sink::Off);
        assert_eq!(Sink::of(Format::Json, true), Sink::Off);
    }

    #[test]
    fn only_progress_on_standard_output_stands_for_the_lines_of_the_result() {
        assert!(Sink::Stdout.lists_results());
        assert!(!Sink::Stderr.lists_results());
        assert!(!Sink::Off.lists_results());
    }

    #[test]
    fn start_line_names_the_lane_and_the_stage() {
        assert_eq!(start_line("rust", "rust-lib"), "▶ rust/rust-lib");
    }

    #[test]
    fn plan_lines_list_the_wiring_stage_then_each_lane_in_the_order_the_stages_run() {
        let lanes = vec![
            ("one".to_string(), vec![step("first", "one"), step("second", "one")]),
            ("two".to_string(), vec![step("other", "two")]),
        ];
        assert_eq!(
            plan_lines("pre-commit", &lanes, &["wiring-json"], 2),
            vec![
                "実行計画: pre-commit（レーン 2 本、並行して実行するのは 2 本まで）".to_string(),
                "  fixed: wiring-json".to_string(),
                "  one: first → second".to_string(),
                "  two: other".to_string(),
            ]
        );
    }

    #[test]
    fn plan_lines_never_say_more_lanes_at_a_time_than_there_are_lanes() {
        let lanes = vec![("one".to_string(), vec![step("first", "one")])];
        assert_eq!(
            plan_lines("all", &lanes, &["wiring-json"], 8)[0],
            "実行計画: all（レーン 1 本、並行して実行するのは 1 本まで）"
        );
        assert_eq!(
            plan_lines("all", &[], &["wiring-json"], 0)[0],
            "実行計画: all（レーン 0 本、並行して実行するのは 1 本まで）"
        );
    }
}
