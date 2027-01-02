//! Running the commands of one phase for an operation (→ docs/decisions/phases.md#失敗は警告して続けrequired-の行だけが元の操作を止める).
//!
//! The operation (`workers add`, `workers remove`, `tasks accept`, the start of a session) calls `execute` at its moment and goes on according to the answer. `execute` never fails the operation by itself: a problem
//! with the settings, a clone with a running session, a lock that is taken, and a command that fails are said in one line each, and the answer is `Go` -- except a failed row that says `required`, which is `Stop`.

use std::path::{Path, PathBuf};

use crate::msg;
use crate::phases::core::guard::{Seen, guard_of, judge};
use crate::phases::core::plan::{Context, TAIL_LINES, stops, tail};
use crate::phases::core::spec::{Row, Settings};
use crate::phases::io::run::Ran;
use crate::pyshlex;

/// What the operation does next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    Go,
    /// A row that says `required` failed: the operation does not go on.
    Stop,
}

/// How serious a line is: `Info` goes to standard output, `Warn` to standard error. `ByHand` is not printed: it follows the
/// warning of a row that failed and holds its command line, for a caller that tells an agent what to run by hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Info,
    Warn,
    ByHand,
}

/// What `execute` needs from outside, so a table can give it values.
pub trait World {
    fn settings(&self, root: &Path) -> Result<Settings, String>;
    fn sessions(&self, clone: &Path) -> Vec<Seen>;
    /// Takes the lock of the clone; false when another phase holds it.
    fn lock(&mut self, context: &Context) -> bool;
    fn run(&mut self, context: &Context, row: &Row) -> Ran;
    /// Keeps the full output and says where.
    fn keep(&mut self, context: &Context, row: &Row, ran: &Ran) -> Option<PathBuf>;
}

fn show(say: &mut dyn FnMut(Level, String), level: Level, text: String) {
    say(level, text);
}

/// The line that says what a row would run (`--check`, and `harness phases list`).
pub fn row_line(row: &Row) -> String {
    let command = std::iter::once(row.command.as_str())
        .chain(row.args.iter().map(String::as_str))
        .collect::<Vec<_>>()
        .join(" ");
    msg!(
        "phases.row_line",
        "{label}: {command}（タイムアウト {seconds} 秒。{required}）",
        label = row.label,
        command = command,
        seconds = row.timeout_seconds,
        required = if row.required {
            msg!("phases.row_required", "失敗したら元の操作を止める")
        } else {
            msg!("phases.row_optional", "失敗しても元の操作は続ける")
        }
    )
}

/// Runs the commands of `context.phase` for the operation. `checking` (`--check`) says what would run and runs nothing.
pub fn execute(context: &Context, checking: bool, world: &mut dyn World, say: &mut dyn FnMut(Level, String)) -> Flow {
    let phase = context.phase.name();
    let settings = match world.settings(&context.settings_root) {
        Ok(settings) => settings,
        Err(why) => {
            show(
                say,
                Level::Warn,
                msg!(
                    "phases.unreadable",
                    "フェーズ {phase}: 設定を読めないので、何も実行しない（{why}）",
                    phase = phase,
                    why = why
                ),
            );
            return Flow::Go;
        }
    };
    if !settings.problems.is_empty() {
        for problem in &settings.problems {
            show(
                say,
                Level::Warn,
                msg!("phases.problem", "フェーズの設定: {problem}", problem = problem),
            );
        }
        show(
            say,
            Level::Warn,
            msg!(
                "phases.refused",
                "設定に誤りがあるので、フェーズ {phase} は何も実行しない。harness phases list --check で誤りを確認する",
                phase = phase
            ),
        );
        return Flow::Go;
    }
    let rows = settings.of(context.phase);
    if rows.is_empty() {
        return Flow::Go;
    }
    if checking {
        show(
            say,
            Level::Info,
            msg!(
                "phases.check_head",
                "フェーズ {phase} が実行するもの（--check なので実行しない。{clone} で）:",
                phase = phase,
                clone = context.clone.display()
            ),
        );
        for row in rows {
            show(say, Level::Info, format!("  {}", row_line(row)));
        }
        return Flow::Go;
    }
    if let Err(why) = judge(guard_of(context.phase), &world.sessions(&context.clone)) {
        show(
            say,
            Level::Warn,
            msg!(
                "phases.not_run",
                "フェーズ {phase}: 実行しない（{why}）",
                phase = phase,
                why = why
            ),
        );
        return Flow::Go;
    }
    if !world.lock(context) {
        show(
            say,
            Level::Warn,
            msg!(
                "phases.locked",
                "フェーズ {phase}: 実行しない（この clone で、別のフェーズが実行中）",
                phase = phase
            ),
        );
        return Flow::Go;
    }
    run_rows(context, rows, world, say)
}

fn run_rows(context: &Context, rows: &[Row], world: &mut dyn World, say: &mut dyn FnMut(Level, String)) -> Flow {
    let phase = context.phase.name();
    let mut left = context.budget_seconds;
    for row in rows {
        // Something waits for the commands as a whole: a command gets what is left of the budget at most, and when nothing is left, the rest do not start.
        let mut limited = row.clone();
        if let Some(seconds) = left {
            if seconds == 0 {
                show(
                    say,
                    Level::Warn,
                    msg!(
                        "phases.budget_spent",
                        "フェーズ {phase}: 待つ時間を使い切ったので、{label} と、後の行は実行しない",
                        phase = phase,
                        label = row.label
                    ),
                );
                return Flow::Go;
            }
            limited.timeout_seconds = row.timeout_seconds.min(seconds);
        }
        let row = &limited;
        show(
            say,
            Level::Info,
            msg!(
                "phases.begin",
                "フェーズ {phase}: {label} ...",
                phase = phase,
                label = row.label
            ),
        );
        let ran = world.run(context, row);
        left = left.map(|seconds| seconds.saturating_sub(ran.elapsed.as_secs().max(1)));
        let kept = world.keep(context, row, &ran);
        if ran.ended.ok() {
            show(
                say,
                Level::Info,
                msg!(
                    "phases.done",
                    "フェーズ {phase}: {label} が終わった（{seconds} 秒）",
                    phase = phase,
                    label = row.label,
                    seconds = ran.elapsed.as_secs()
                ),
            );
            continue;
        }
        show(say, Level::Warn, failure_text(phase, row, &ran, kept.as_deref()));
        let words: Vec<&str> = std::iter::once(&row.command)
            .chain(&row.args)
            .map(String::as_str)
            .collect();
        show(say, Level::ByHand, pyshlex::join(&words));
        if stops(row.required, &ran.ended) {
            show(
                say,
                Level::Warn,
                msg!(
                    "phases.stopped",
                    "フェーズ {phase}: required の行 {label} が失敗したので、後の行を実行せず、元の操作も止める",
                    phase = phase,
                    label = row.label
                ),
            );
            return Flow::Stop;
        }
    }
    Flow::Go
}

fn failure_text(phase: &str, row: &Row, ran: &Ran, kept: Option<&Path>) -> String {
    let mut text = msg!(
        "phases.failed",
        "フェーズ {phase}: {label} が失敗した: {how}",
        phase = phase,
        label = row.label,
        how = ran.ended.text()
    );
    let shown = tail(&ran.output, TAIL_LINES);
    if !shown.is_empty() {
        text.push('\n');
        text.push_str(&shown);
    }
    if let Some(path) = kept {
        text.push('\n');
        text.push_str(&msg!("phases.full_output", "出力の全文: {path}", path = path.display()));
    }
    text
}

#[cfg(test)]
mod tests;
