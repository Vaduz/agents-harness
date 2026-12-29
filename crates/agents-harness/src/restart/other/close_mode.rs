//! What `--closed` does to the pane of the Worker whose task has ended, as the settings say it: `worker_on_close` in `[harness]` (`auto`, `clear`, `restart` or `none`), and, when that is not written, the key before it,
//! `restart_worker_on_close` (true is `restart`, false is `none`). Pure: the caller passes the values as they are written in the repository's TOML
//! (→ docs/decisions/restart.md#担当が終わった-worker-のペインは-clear-で会話を替え建て直しは遅れたバージョンのときに限る).

use crate::msg;

/// What is done to the Worker's pane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Restart the pane when the session's CLI is behind the installed version (the same judgment as the watcher's automatic restart), and send `/clear` when it is not or cannot be judged.
    Auto,
    /// Send `/clear` to the idle session.
    Clear,
    /// Start the pane again in the same way as `--new`.
    Restart,
    /// Do nothing.
    None,
}

impl Mode {
    /// The word written in the settings.
    pub fn word(self) -> &'static str {
        match self {
            Mode::Auto => "auto",
            Mode::Clear => "clear",
            Mode::Restart => "restart",
            Mode::None => "none",
        }
    }
}

/// Which key decided the mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// `worker_on_close` is written.
    Written,
    /// Only the earlier key `restart_worker_on_close` is written, and it is read as the mode.
    EarlierKey(bool),
    /// Neither is written: the default of `worker_on_close`.
    Default,
}

/// The mode the settings give. `new` and `old` are `worker_on_close` and `restart_worker_on_close` as written (None when not written, whatever their type otherwise). The key `worker_on_close` wins when both are
/// written. The error is the reason when a written value is not one the key takes (a string other than the three words, a value of another type).
pub fn resolve(new: Option<&toml::Value>, old: Option<&toml::Value>) -> Result<(Mode, Source), String> {
    if let Some(value) = new {
        let mode = match value.as_str() {
            Some("auto") => Mode::Auto,
            Some("clear") => Mode::Clear,
            Some("restart") => Mode::Restart,
            Some("none") => Mode::None,
            _ => {
                return Err(msg!(
                    "restart.close_mode_value",
                    "[harness] の worker_on_close は auto・clear・restart・none のどれかにする（{value}）",
                    value = value
                ));
            }
        };
        return Ok((mode, Source::Written));
    }
    if let Some(value) = old {
        return match value.as_bool() {
            Some(true) => Ok((Mode::Restart, Source::EarlierKey(true))),
            Some(false) => Ok((Mode::None, Source::EarlierKey(false))),
            None => Err(msg!(
                "restart.close_earlier_value",
                "[harness] の restart_worker_on_close は true か false にする（{value}）",
                value = value
            )),
        };
    }
    Ok((Mode::Auto, Source::Default))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(value: &str) -> toml::Value {
        toml::Value::String(value.to_string())
    }

    // (worker_on_close, restart_worker_on_close, the mode and its source) — nothing written is the default `auto`.
    type Row<'a> = (Option<&'a toml::Value>, Option<&'a toml::Value>, (Mode, Source));

    #[test]
    fn the_mode_follows_the_new_key_then_the_earlier_one_then_the_default() {
        let yes = toml::Value::Boolean(true);
        let no = toml::Value::Boolean(false);
        let (auto, clear, restart, none) = (text("auto"), text("clear"), text("restart"), text("none"));
        let rows: Vec<Row> = vec![
            (None, None, (Mode::Auto, Source::Default)),
            (Some(&auto), None, (Mode::Auto, Source::Written)),
            (Some(&clear), None, (Mode::Clear, Source::Written)),
            (Some(&restart), None, (Mode::Restart, Source::Written)),
            (Some(&none), None, (Mode::None, Source::Written)),
            // Only the earlier key: true is `restart`, false is `none`.
            (None, Some(&yes), (Mode::Restart, Source::EarlierKey(true))),
            (None, Some(&no), (Mode::None, Source::EarlierKey(false))),
            // Both: the new key wins, whatever the earlier key says.
            (Some(&clear), Some(&no), (Mode::Clear, Source::Written)),
            (Some(&none), Some(&yes), (Mode::None, Source::Written)),
            (Some(&auto), Some(&no), (Mode::Auto, Source::Written)),
        ];
        for (new, old, want) in rows {
            assert_eq!(resolve(new, old), Ok(want), "{new:?} {old:?}");
        }
    }

    #[test]
    fn a_written_value_the_key_does_not_take_stops_with_the_key_named() {
        // Failing examples: a word that is not one of the three, another type, and a string for the earlier key (a Bool key). A wrong value is not read as the default.
        for bad in [
            text("yes"),
            text(""),
            toml::Value::Boolean(true),
            toml::Value::Integer(1),
        ] {
            let problem = resolve(Some(&bad), None).unwrap_err();
            assert!(problem.contains("worker_on_close"), "{bad:?}: {problem}");
        }
        let problem = resolve(None, Some(&text("yes"))).unwrap_err();
        assert!(problem.contains("restart_worker_on_close"), "{problem}");
        // Passing example next to them: a wrong earlier key does not matter when the new key is written (the new key wins and is read alone).
        assert_eq!(
            resolve(Some(&text("none")), Some(&text("yes"))),
            Ok((Mode::None, Source::Written))
        );
    }
}
