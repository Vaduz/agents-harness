//! The phases and the commands the settings write for them (`[[phase.<name>]]`), checked (→ docs/decisions/phases.md#決まった時点フェーズに回すコマンドを設定に書き確認なしで回す).
//!
//! A row that is not valid is reported by the phase and its position and is left out; the valid rows around it stay. Nothing here runs a command or reads a file.

use crate::config::audit::PHASE_KEYS;
use crate::msg;

/// The default of `timeout_seconds`.
pub const TIMEOUT_DEFAULT: u64 = 600;

/// The longest `timeout_seconds` a phase other than `session_start` may name.
pub const TIMEOUT_MAX: u64 = 3600;

/// The default and the longest `timeout_seconds` of `session_start`: the session waits for it, inside the 600 seconds the SessionStart hook has, next to the work the hook already does.
pub const START_TIMEOUT_DEFAULT: u64 = 60;
pub const START_TIMEOUT_MAX: u64 = 300;

/// A moment at which the harness runs the commands the settings name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// `harness workers add`, after the clone is prepared and before the pane is opened.
    WorkerAdd,
    /// `harness workers remove`, after the pane is closed.
    WorkerRemove,
    /// `harness tasks accept`, after the acceptance is recorded.
    TaskAccept,
    /// The start of a Claude session, in the SessionStart hook.
    SessionStart,
}

impl Phase {
    /// Every phase, in the order `phases list` shows them.
    pub const ALL: [Phase; 4] = [
        Phase::WorkerAdd,
        Phase::WorkerRemove,
        Phase::TaskAccept,
        Phase::SessionStart,
    ];

    /// The name as the settings write it (`phase.<name>`).
    pub fn name(self) -> &'static str {
        match self {
            Phase::WorkerAdd => "worker_add",
            Phase::WorkerRemove => "worker_remove",
            Phase::TaskAccept => "task_accept",
            Phase::SessionStart => "session_start",
        }
    }

    /// The phase of that name.
    pub fn named(name: &str) -> Option<Phase> {
        Phase::ALL.into_iter().find(|phase| phase.name() == name)
    }

    /// The default `timeout_seconds`.
    pub fn timeout_default(self) -> u64 {
        match self {
            Phase::SessionStart => START_TIMEOUT_DEFAULT,
            _ => TIMEOUT_DEFAULT,
        }
    }

    /// The longest `timeout_seconds`.
    pub fn timeout_max(self) -> u64 {
        match self {
            Phase::SessionStart => START_TIMEOUT_MAX,
            _ => TIMEOUT_MAX,
        }
    }

    /// Whether a row may say `required = true`: not at the start of a session, which has nothing to stop.
    pub fn allows_required(self) -> bool {
        self != Phase::SessionStart
    }
}

/// One valid command of a phase.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// What the messages call it.
    pub label: String,
    pub command: String,
    pub args: Vec<String>,
    pub timeout_seconds: u64,
    /// Whether a failure stops the operation the phase belongs to.
    pub required: bool,
}

/// What the settings say: the valid rows of each phase (in the order of `Phase::ALL`), and the problems (each starts with the phase and the position of the row).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    pub rows: Vec<(Phase, Vec<Row>)>,
    pub problems: Vec<String>,
}

impl Settings {
    /// The rows of a phase.
    pub fn of(&self, phase: Phase) -> &[Row] {
        self.rows
            .iter()
            .find(|(known, _)| *known == phase)
            .map_or(&[], |(_, rows)| rows.as_slice())
    }

    /// Whether no phase has a row.
    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.rows.iter().all(|(_, rows)| rows.is_empty())
    }
}

fn text_of(value: &toml::Value, key: &str) -> Result<String, String> {
    match value.as_str() {
        Some(text) if !text.trim().is_empty() => Ok(text.trim().to_string()),
        Some(_) => Err(msg!("phases.empty_key", "{key} が空", key = key)),
        None => Err(msg!("phases.not_string", "{key} は文字列で書く", key = key)),
    }
}

fn args_of(value: &toml::Value) -> Result<Vec<String>, String> {
    let wrong = || msg!("phases.args_form", "args は文字列の並びで書く");
    value
        .as_array()
        .ok_or_else(wrong)?
        .iter()
        .map(|item| item.as_str().map(str::to_string).ok_or_else(wrong))
        .collect()
}

fn timeout_of(phase: Phase, value: Option<&toml::Value>) -> Result<u64, String> {
    let Some(value) = value else {
        return Ok(phase.timeout_default());
    };
    let max = phase.timeout_max();
    value
        .as_integer()
        .and_then(|seconds| u64::try_from(seconds).ok())
        .filter(|seconds| (1..=max).contains(seconds))
        .ok_or_else(|| {
            msg!(
                "phases.timeout_form",
                "timeout_seconds は 1 から {max} までの整数で書く",
                max = max
            )
        })
}

fn required_of(phase: Phase, value: Option<&toml::Value>) -> Result<bool, String> {
    let Some(value) = value else {
        return Ok(false);
    };
    let flag = value
        .as_bool()
        .ok_or_else(|| msg!("phases.required_form", "required は true か false で書く"))?;
    if flag && !phase.allows_required() {
        return Err(msg!(
            "phases.required_start",
            "{phase} は止める元の操作が無いので、required = true は書けない",
            phase = phase.name()
        ));
    }
    Ok(flag)
}

fn row_of(phase: Phase, row: &toml::Table) -> Result<Row, String> {
    if let Some(unknown) = row.keys().find(|key| !PHASE_KEYS.contains(&key.as_str())) {
        return Err(msg!("phases.unknown_key", "知らないキー {key}", key = unknown));
    }
    let command = match row.get("command") {
        Some(value) => text_of(value, "command")?,
        None => return Err(msg!("phases.no_command", "command が無い")),
    };
    Ok(Row {
        label: match row.get("label") {
            Some(value) => text_of(value, "label")?,
            None => command.clone(),
        },
        args: row.get("args").map_or_else(|| Ok(Vec::new()), args_of)?,
        timeout_seconds: timeout_of(phase, row.get("timeout_seconds"))?,
        required: required_of(phase, row.get("required"))?,
        command,
    })
}

fn rows_of(phase: Phase, value: &toml::Value, problems: &mut Vec<String>) -> Vec<Row> {
    let Some(items) = value.as_array() else {
        problems.push(msg!(
            "phases.not_rows",
            "{phase}: 表の配列（[[phase.{phase}]]）で書く",
            phase = phase.name()
        ));
        return Vec::new();
    };
    let mut rows = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let read = item
            .as_table()
            .ok_or_else(|| msg!("phases.not_a_table", "表（[[…]]）で書く"))
            .and_then(|table| row_of(phase, table));
        match read {
            Ok(row) => rows.push(row),
            Err(why) => problems.push(msg!(
                "phases.bad_row",
                "{phase} の {number} 番目を除いた: {why}",
                phase = phase.name(),
                number = index + 1,
                why = why
            )),
        }
    }
    rows
}

/// Reads the `[phase]` table of the settings as written. A name that is not a phase is a problem (a misspelled phase would otherwise run nothing and say nothing).
pub fn parse(section: &toml::Table) -> Settings {
    let mut problems = Vec::new();
    for name in section.keys() {
        if Phase::named(name).is_none() {
            problems.push(msg!(
                "phases.unknown_phase",
                "知らないフェーズ {name}（書けるのは {known}）",
                name = name,
                known = Phase::ALL
                    .iter()
                    .map(|phase| phase.name())
                    .collect::<Vec<_>>()
                    .join(&msg!("phases.list_separator", "・"))
            ));
        }
    }
    let rows = Phase::ALL
        .into_iter()
        .map(|phase| {
            let rows = section
                .get(phase.name())
                .map_or_else(Vec::new, |value| rows_of(phase, value, &mut problems));
            (phase, rows)
        })
        .collect();
    Settings { rows, problems }
}

#[cfg(test)]
mod tests;
