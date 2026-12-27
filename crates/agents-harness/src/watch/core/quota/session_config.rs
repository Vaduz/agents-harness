//! **What the quota-session settings say**, read into one answer per CLI. Pure.
//!
//! Both agent CLIs have a five-hour window, and a machine running both may want different things for them: open Claude's on a schedule and leave Codex alone, say. So
//! there is a switch per CLI as well as one setting for both. In `[watch]` it is flat keys (a table with a value type per key is the shape the settings can hold):
//!
//! ```text
//! quota_session = true                      # both, whenever the window is closed
//! quota_session_at = ["06:00", "11:00"]     # both, at those times (naming times is asking for the session)
//! quota_session_claude = "off"              # one CLI: "" follows the outer setting, "on", "off"
//! quota_session_codex_at = ["09:00"]        # one CLI, at its own times
//! ```
//!
//! **A key names only that CLI.** `quota_session_claude = "off"` leaves Codex on what the outer setting says, and `quota_session_claude = "on"` turns on Claude **alone**: it does
//! not turn Codex on. (A flat key has no outer object to inherit from, so the key says only what it says. With a nested object such as `{ claude: true }`, the object would itself be "on" for the CLI it does not name.)

use super::schedule::{ScheduledTime, parse_schedule_times};
use crate::msg;

/// The CLIs the watcher can open a window for, in the one order the screen and the log use.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum QuotaSessionCli {
    Claude,
    Codex,
}

impl QuotaSessionCli {
    pub const ALL: [QuotaSessionCli; 2] = [QuotaSessionCli::Claude, QuotaSessionCli::Codex];

    /// The command name, which is also the `cli` of a panel row.
    pub fn name(self) -> &'static str {
        match self {
            QuotaSessionCli::Claude => "claude",
            QuotaSessionCli::Codex => "codex",
        }
    }

    /// The backend each CLI's usage is reported under, which is how its window is found among the quota cards.
    pub fn label(self) -> &'static str {
        match self {
            QuotaSessionCli::Claude => "Claude",
            QuotaSessionCli::Codex => "Codex",
        }
    }
}

/// What one CLI's own keys say.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CliSwitch {
    /// No key of its own: the outer setting decides.
    Follow,
    Off,
    /// On, with the times of the outer setting if it lists any, and the automatic mode otherwise.
    On,
    /// On at these times (as written, not yet checked).
    At(Vec<String>),
}

impl CliSwitch {
    /// Reads the two keys of one CLI: `mode` is `""`, `"on"`, or `"off"`, and `at` its own list of times. `key` names the setting in the message.
    pub fn from_keys(mode: &str, at: &[String], key: &str) -> Result<CliSwitch, String> {
        match (mode.trim(), at.is_empty()) {
            ("", true) => Ok(CliSwitch::Follow),
            ("" | "on", false) => Ok(CliSwitch::At(at.to_vec())),
            ("on", true) => Ok(CliSwitch::On),
            ("off", true) => Ok(CliSwitch::Off),
            // Times for a CLI that is off would be ignored without a word, which is the kind of setting nobody can debug.
            ("off", false) => Err(msg!(
                "watch.quota.config.off_with_times",
                "{key}: \"off\" と時刻の一覧は一緒に書けない（時刻は無視されるので）",
                key = key
            )),
            (other, _) => Err(msg!(
                "watch.quota.config.bad_mode",
                "{key}: \"{value}\" は使えない。\"\"（外側に従う）・\"on\"・\"off\" のどれか",
                key = key,
                value = other
            )),
        }
    }
}

/// The whole setting, as `[watch]` writes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuotaSessionSwitch {
    /// `quota_session`: both CLIs, whenever the window is closed.
    pub on: bool,
    /// `quota_session_at` (or `--quota-session-at`): the times for whichever CLI does not name its own. Naming times is asking for the session, so a non-empty list
    /// is on without `on`.
    pub at: Vec<String>,
    /// Where `at` was written, for the messages (`[watch] quota_session_at` or `--quota-session-at`).
    pub at_source: String,
    pub claude: CliSwitch,
    pub codex: CliSwitch,
}

impl QuotaSessionSwitch {
    /// Everything off.
    pub fn off() -> QuotaSessionSwitch {
        QuotaSessionSwitch {
            on: false,
            at: Vec::new(),
            at_source: "[watch] quota_session_at".to_string(),
            claude: CliSwitch::Follow,
            codex: CliSwitch::Follow,
        }
    }

    fn own(&self, cli: QuotaSessionCli) -> &CliSwitch {
        match cli {
            QuotaSessionCli::Claude => &self.claude,
            QuotaSessionCli::Codex => &self.codex,
        }
    }
}

/// What one CLI ends up with: the listed times, or None for the automatic mode. A CLI with no plan gets nothing sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuotaSessionPlan {
    pub cli: QuotaSessionCli,
    pub at: Option<Vec<ScheduledTime>>,
}

/// What one CLI's setting comes to, or None when it is off. An Err names the list that is wrong.
fn quota_session_plan_for(
    switch: &QuotaSessionSwitch,
    cli: QuotaSessionCli,
) -> Result<Option<QuotaSessionPlan>, String> {
    let outer_times = || -> Result<Option<Vec<ScheduledTime>>, String> {
        if switch.at.is_empty() {
            Ok(None)
        } else {
            parse_schedule_times(&switch.at, &switch.at_source).map(Some)
        }
    };
    let outer_on = switch.on || !switch.at.is_empty();
    let at = match switch.own(cli) {
        CliSwitch::Off => return Ok(None),
        CliSwitch::Follow if !outer_on => return Ok(None),
        CliSwitch::Follow | CliSwitch::On => outer_times()?,
        CliSwitch::At(own) => Some(parse_schedule_times(
            own,
            &format!("[watch] quota_session_{}_at", cli.name()),
        )?),
    };
    Ok(Some(QuotaSessionPlan { cli, at }))
}

/// Every CLI that is on, in a fixed order so the screen and the log never reorder themselves.
pub fn quota_session_plans(switch: &QuotaSessionSwitch) -> Result<Vec<QuotaSessionPlan>, String> {
    let mut plans = Vec::new();
    for cli in QuotaSessionCli::ALL {
        plans.extend(quota_session_plan_for(switch, cli)?);
    }
    Ok(plans)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn switch(on: bool, at: &[&str], claude: CliSwitch, codex: CliSwitch) -> QuotaSessionSwitch {
        QuotaSessionSwitch {
            on,
            at: at.iter().map(std::string::ToString::to_string).collect(),
            claude,
            codex,
            ..QuotaSessionSwitch::off()
        }
    }

    fn at(times: &[&str]) -> CliSwitch {
        CliSwitch::At(times.iter().map(std::string::ToString::to_string).collect())
    }

    fn plan(cli: QuotaSessionCli, at: Option<Vec<u32>>) -> QuotaSessionPlan {
        QuotaSessionPlan { cli, at }
    }

    use CliSwitch::{Follow, Off, On};
    use QuotaSessionCli::{Claude, Codex};

    #[test]
    fn the_settings_come_to_one_plan_per_cli() {
        let cases: Vec<(&str, QuotaSessionSwitch, Vec<QuotaSessionPlan>)> = vec![
            ("nothing written: nothing at all", QuotaSessionSwitch::off(), vec![]),
            (
                "on: both CLIs, whenever the window is closed",
                switch(true, &[], Follow, Follow),
                vec![plan(Claude, None), plan(Codex, None)],
            ),
            (
                "times with no CLI named apply to both, and are the asking by themselves",
                switch(false, &["06:00", "11:00"], Follow, Follow),
                vec![plan(Claude, Some(vec![360, 660])), plan(Codex, Some(vec![360, 660]))],
            ),
            (
                "one CLI off leaves the other on what the outer setting says",
                switch(false, &["09:00"], Off, Follow),
                vec![plan(Codex, Some(vec![540]))],
            ),
            (
                "a CLI with its own times, beside one on the outer ones",
                switch(false, &["09:00"], Follow, at(&["06:00", "21:00"])),
                vec![plan(Claude, Some(vec![540])), plan(Codex, Some(vec![360, 1260]))],
            ),
            (
                "a CLI switched on with no times of its own falls back to the outer ones",
                switch(false, &["09:00"], Follow, On),
                vec![plan(Claude, Some(vec![540])), plan(Codex, Some(vec![540]))],
            ),
            (
                "one CLI on a schedule while the other has none at all",
                switch(false, &[], at(&["14:00"]), Follow),
                vec![plan(Claude, Some(vec![840]))],
            ),
            (
                // A flat key names only its own CLI, so turning Claude on does not turn Codex on.
                "one CLI on by its own key leaves the other off",
                switch(false, &[], On, Follow),
                vec![plan(Claude, None)],
            ),
            (
                "one on, one off, beside an outer on",
                switch(true, &[], On, Off),
                vec![plan(Claude, None)],
            ),
        ];
        for (name, setting, want) in cases {
            assert_eq!(quota_session_plans(&setting), Ok(want), "{name}");
        }
    }

    #[test]
    fn the_clis_keep_one_order() {
        let plans = quota_session_plans(&switch(false, &[], On, On)).unwrap();
        assert_eq!(plans.iter().map(|plan| plan.cli).collect::<Vec<_>>(), [Claude, Codex]);
    }

    #[test]
    fn a_bad_time_is_refused_naming_where_it_was_written() {
        // Failing examples: a bad time in the outer list, in one CLI's own list. The message names exactly which list.
        let outer = quota_session_plans(&switch(false, &["9:00"], Follow, Follow)).unwrap_err();
        assert!(outer.starts_with("[watch] quota_session_at:"), "{outer}");
        let own = quota_session_plans(&switch(false, &[], Follow, at(&["24:00"]))).unwrap_err();
        assert!(own.starts_with("[watch] quota_session_codex_at:"), "{own}");
        let flag = QuotaSessionSwitch {
            at_source: "--quota-session-at".to_string(),
            ..switch(false, &["noon"], Follow, Follow)
        };
        assert!(
            quota_session_plans(&flag)
                .unwrap_err()
                .starts_with("--quota-session-at:")
        );
        // A CLI that is off is not read at all, so its bad times cannot stop the others.
        assert!(quota_session_plans(&switch(false, &["09:00"], Off, Follow)).is_ok());
    }

    #[test]
    fn the_two_keys_of_one_cli_are_read_together() {
        let times = vec!["06:00".to_string()];
        let none: Vec<String> = Vec::new();
        assert_eq!(CliSwitch::from_keys("", &none, "k"), Ok(Follow));
        assert_eq!(CliSwitch::from_keys("on", &none, "k"), Ok(On));
        assert_eq!(CliSwitch::from_keys("off", &none, "k"), Ok(Off));
        assert_eq!(CliSwitch::from_keys("", &times, "k"), Ok(CliSwitch::At(times.clone())));
        assert_eq!(
            CliSwitch::from_keys("on", &times, "k"),
            Ok(CliSwitch::At(times.clone()))
        );
        // Failing examples: times beside "off" (they would be ignored without a word), and a word that is not a mode.
        assert!(CliSwitch::from_keys("off", &times, "k").unwrap_err().starts_with("k:"));
        assert!(CliSwitch::from_keys("auto", &none, "k").unwrap_err().starts_with("k:"));
        assert!(CliSwitch::from_keys("true", &none, "k").is_err());
    }
}
