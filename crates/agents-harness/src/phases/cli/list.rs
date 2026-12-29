//! `harness phases list`: what each phase runs, from the settings committed at HEAD of the Organizer's clone (→ docs/decisions/phases.md#phases-list-は回すものを出し-check-は設定の誤りだけを見る).
//!
//! It reads and runs nothing. `--check` looks only for mistakes in the settings and ends with 1 when there are any.

use serde_json::{Value, json};

use super::execute::row_line;
use crate::clone_place::here;
use crate::msg;
use crate::phases::core::guard::guard_of;
use crate::phases::core::spec::{Phase, Settings};
use crate::phases::io::read::read_committed;
use crate::worker_clone::Place;

fn phase_value(settings: &Settings, phase: Phase) -> Value {
    json!({
        "phase": phase.name(),
        "guard": guard_of(phase).name(),
        "timeoutDefault": phase.timeout_default(),
        "rows": settings.of(phase).iter().map(|row| json!({
            "label": row.label,
            "command": row.command,
            "args": row.args,
            "timeoutSeconds": row.timeout_seconds,
            "required": row.required,
        })).collect::<Vec<_>>(),
    })
}

fn lines(settings: &Settings, changed: Option<String>) -> Vec<String> {
    let mut out = Vec::new();
    for phase in Phase::ALL {
        out.push(format!("{}: {}", phase.name(), guard_of(phase).text()));
        let rows = settings.of(phase);
        if rows.is_empty() {
            out.push(msg!("phases.list_none", "  コマンドは無い（何も実行しない）"));
        }
        out.extend(rows.iter().map(|row| format!("  - {}", row_line(row))));
    }
    for problem in &settings.problems {
        out.push(msg!("phases.list_problem", "設定の誤り: {problem}", problem = problem));
    }
    if let Some(changed) = changed {
        out.push(msg!(
            "phases.list_changed",
            "{changed}。実行するのは HEAD に commit した設定で、ここに表示したのもそれ",
            changed = changed
        ));
    }
    out
}

/// `harness phases list`.
pub fn list(json_out: bool, check: bool) -> i32 {
    let here = here();
    if here.place == Place::Outside {
        eprintln!(
            "{}",
            msg!(
                "phases.outside",
                "この場所（{name}）は、Organizer の clone でも Worker の clone でもないので、フェーズを持つリポジトリが無い",
                name = here.name
            )
        );
        return 1;
    }
    let settings = match read_committed(&here.organizer_root) {
        Ok(settings) => settings,
        Err(why) => {
            eprintln!("{why}");
            return 1;
        }
    };
    if check {
        for problem in &settings.problems {
            eprintln!("{problem}");
        }
        if settings.problems.is_empty() {
            println!("{}", msg!("phases.check_ok", "フェーズの設定に誤りは無い。"));
        }
        return i32::from(!settings.problems.is_empty());
    }
    if json_out {
        let value = json!({
            "settingsRoot": here.organizer_root.display().to_string(),
            "phases": Phase::ALL.iter().map(|phase| phase_value(&settings, *phase)).collect::<Vec<_>>(),
            "problems": settings.problems,
        });
        println!("{}", serde_json::to_string_pretty(&value).unwrap_or_default());
        return i32::from(!settings.problems.is_empty());
    }
    let changed = crate::config::committed::config_changed(&here.organizer_root);
    for line in lines(&settings, changed) {
        println!("{line}");
    }
    i32::from(!settings.problems.is_empty())
}

#[cfg(test)]
mod tests;
