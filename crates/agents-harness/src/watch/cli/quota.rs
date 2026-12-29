//! The quota section of `watch`: the settings (`[watch]` and the flags), and the reader that gives the panel its cards and the rows of how each CLI's window is opened.
//!
//! The reader **only observes** (→ `crate::watch::io::reader::ReaderSpec`): it reads the quota and works the rows out from the settings and the cards. What it never
//! does is send: opening a closed window (`claude -p`) is an action, and it belongs to `quota_session::QuotaSession`, which the screen loop calls and which also
//! carries what a send needs to remember. The rows of this reader therefore hold the mode, the next listed time, and whether the window is open, and none of the
//! state of a send (`--once` shows exactly these).

use std::path::{Path, PathBuf};
use std::time::Duration;

use super::args::Options;
use crate::clock::{now_ms, utc_offset_minutes};
use crate::config::value::Value;
use crate::config::{self, defaults};
use crate::msg;
use crate::node_checks;
use crate::pin;
use crate::watch::core::quota::session::{SessionWindow, quota_session_open, session_fetched_at, session_window_of};
use crate::watch::core::quota::session_config::{
    CliSwitch, QuotaSessionCli, QuotaSessionPlan, QuotaSessionSwitch, quota_session_plans,
};
use crate::watch::core::quota::session_mode::{ModeRowInput, quota_session_mode_row};
use crate::watch::core::section::{Section, Update};
use crate::watch::core::types::event::{Mark, WatchEvent};
use crate::watch::core::types::quota::{QuotaCard, QuotaSessionModeRow, QuotaSessionSend, QuotaSessionWindow};
use crate::watch::io::quota::cards::QuotaCards;
use crate::watch::io::quota::files;
use crate::watch::io::reader::ReaderSpec;

/// The name of the settings section.
const SECTION: &str = "watch";

/// The keys of `[watch]` that say how a window is opened. A flag counts only where none of them is written.
const SESSION_KEYS: [&str; 7] = [
    "quota_session",
    "quota_session_at",
    "quota_session_cwd",
    "quota_session_claude",
    "quota_session_claude_at",
    "quota_session_codex",
    "quota_session_codex_at",
];

/// What `[watch]` and the flags say about the quota.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuotaSettings {
    /// `quota`: whether the section is drawn. The cards are read even when this is false if a window is to be opened, because the decision needs them.
    pub quota: bool,
    /// The CLIs a window is opened for, with their times (None for the automatic mode), checked.
    pub plans: Vec<QuotaSessionPlan>,
    /// Where the message is sent from: `quota_session_cwd`, or an empty directory of this user's under the cache directory, named after the application (empty when
    /// there is no cache directory: nothing is then started). Not a repository: starting it inside one would read that repository's instructions into the context of a
    /// message whose only purpose is to exist. Not under the temp directory: Claude reads the CLAUDE.md of every parent directory, and anyone can write `/tmp`.
    pub cwd: PathBuf,
    /// True when a flag was given but `[watch]` writes a `quota_session*` key, so the flag counts for nothing.
    pub flags_ignored: bool,
}

/// The sandbox a message is sent from when `quota_session_cwd` is not written. Empty without a cache directory.
fn default_sandbox(cache_home: Option<PathBuf>, app_name: &str) -> PathBuf {
    cache_home.map_or_else(PathBuf::new, |home| {
        home.join("agents-harness").join("quota-session").join(app_name)
    })
}

/// The list of times under `key`. An item that is not a string is kept as its text, so the check says it is not a time.
fn times_of(values: &[(String, Value)], key: &str) -> Vec<String> {
    match config::typed::get(values, key) {
        Some(Value::List(items)) => items
            .iter()
            .map(|item| match item {
                Value::Str(text) => text.clone(),
                other => format!("{other:?}"),
            })
            .collect(),
        _ => Vec::new(),
    }
}

impl QuotaSettings {
    /// Reads `[watch]` and the flags. An Err is the message to print (the exit code is 2): a mistyped time stops the run now and not at nine o'clock.
    pub fn load(options: &Options, root: &Path) -> Result<QuotaSettings, String> {
        let values = config::section::values(SECTION, &defaults::defaults(SECTION));
        Self::from_values(&values, options, root, |key| {
            config::section::written_value(SECTION, key).is_some()
        })
    }

    /// `load` with the values and the answer to "is this key written" given, so a table can check it without a file.
    fn from_values(
        values: &[(String, Value)],
        options: &Options,
        root: &Path,
        written: impl Fn(&str) -> bool,
    ) -> Result<QuotaSettings, String> {
        let flag_given = options.quota_session || !options.quota_session_at.is_empty();
        let flags_ignored = flag_given && SESSION_KEYS.iter().any(|key| written(key));
        let mut switch = QuotaSessionSwitch::off();
        if flag_given && !flags_ignored {
            switch.on = options.quota_session;
            switch.at.clone_from(&options.quota_session_at);
            switch.at_source = "--quota-session-at".to_string();
        } else {
            switch.on = config::typed::flag(values, "QUOTA_SESSION");
            switch.at = times_of(values, "QUOTA_SESSION_AT");
        }
        switch.claude = CliSwitch::from_keys(
            &config::typed::text(values, "QUOTA_SESSION_CLAUDE"),
            &times_of(values, "QUOTA_SESSION_CLAUDE_AT"),
            "[watch] quota_session_claude",
        )?;
        switch.codex = CliSwitch::from_keys(
            &config::typed::text(values, "QUOTA_SESSION_CODEX"),
            &times_of(values, "QUOTA_SESSION_CODEX_AT"),
            "[watch] quota_session_codex",
        )?;
        let plans = quota_session_plans(&switch)?;
        let cwd = match config::typed::text(values, "QUOTA_SESSION_CWD").trim() {
            "" => default_sandbox(node_checks::cache_home(), &files::app_name(root)),
            given => root.join(given),
        };
        Ok(QuotaSettings {
            quota: config::typed::flag(values, "QUOTA"),
            plans,
            cwd,
            flags_ignored,
        })
    }

    /// Whether anything reads the quota: the section is on, or a window is to be opened.
    fn reads_quota(&self) -> bool {
        self.quota || !self.plans.is_empty()
    }

    /// The text for a flag that `[watch]` overrules, for stderr.
    pub fn ignored_flags_message() -> String {
        msg!(
            "watch.quota.flags_ignored",
            "--quota-session と --quota-session-at は無視する: 送信の設定は `.config/agent-harness.toml` の [watch] の quota_session 系のキーに従う"
        )
    }
}

/// What the quota cards say about one CLI's window: whether it is open and, if the quota gave a reset time, when it closes. None when there is no window to read
/// (the card is missing or could not be read): an unreadable window and a closed one look the same, and the row then says nothing rather than something wrong.
pub fn window_state(
    cards: &[QuotaCard],
    cli: QuotaSessionCli,
    now_ms: i64,
    opened: Option<crate::watch::core::quota::session::OpenedWindow>,
) -> Option<QuotaSessionWindow> {
    let SessionWindow::Present(window) = session_window_of(cards, cli.label()) else {
        return None;
    };
    let fetched_at_ms = session_fetched_at(cards, cli.label());
    let open = quota_session_open(window, now_ms, fetched_at_ms, opened);
    Some(QuotaSessionWindow {
        open,
        closes_at_ms: opened.map(|opened| opened.resets_at_ms).or(window.resets_at_ms),
    })
}

/// Whether the quota was read for the CLI and has **no five-hour window** in it, so there is nothing for a send to open. Not the same as `window_state` being None: that is
/// also what a card nobody could read gives, and an unreadable window is not a missing one.
pub fn no_session_window(cards: &[QuotaCard], cli: QuotaSessionCli) -> bool {
    session_window_of(cards, cli.label()) == SessionWindow::Absent
}

/// Whether the CLI can be run here (an executable called that is on PATH).
pub fn installed(cli: &str) -> bool {
    pin::exe::which(cli).is_some()
}

/// The rows of how each CLI's window is opened, from the settings and the cards alone. One per CLI, always: a setting that spends something is worth knowing about even
/// where it is off.
fn mode_rows(
    plans: &[QuotaSessionPlan],
    cards: &[QuotaCard],
    installed: impl Fn(&str) -> bool,
    now_ms: i64,
    offset_minutes: i32,
) -> Vec<QuotaSessionModeRow> {
    QuotaSessionCli::ALL
        .iter()
        .map(|&cli| {
            let plan = plans.iter().find(|plan| plan.cli == cli);
            quota_session_mode_row(ModeRowInput {
                cli: cli.name().to_string(),
                at: plan.and_then(|plan| plan.at.clone()),
                on: plan.is_some(),
                installed: installed(cli.name()),
                no_window: no_session_window(cards, cli),
                send: QuotaSessionSend {
                    window: window_state(cards, cli, now_ms, None),
                    ..QuotaSessionSend::default()
                },
                now_ms,
                offset_minutes,
            })
        })
        .collect()
}

/// The reader of the quota section, or None when nothing reads the quota. It reads about once a minute (the cards are kept in memory for a minute, so the network is
/// asked at most that often), and writes the watcher's own cache file only in the loop: `--once` writes nothing.
pub fn reader(options: &Options, settings: &QuotaSettings, root: &Path) -> Option<ReaderSpec> {
    if !settings.reads_quota() {
        return None;
    }
    let write_cache = !options.once;
    let plans = settings.plans.clone();
    let mut cards = QuotaCards::new(&files::app_name(root));
    let mut told = None;
    Some(ReaderSpec {
        name: "quota",
        interval: Duration::from_secs(60),
        read: Box::new(move || {
            let now = now_ms();
            let read = cards.read(now, write_cache);
            let sessions = mode_rows(&plans, &read, installed, now, utc_offset_minutes(now));
            let mut updates = vec![Update::Section(Section::Quota { cards: read, sessions })];
            updates.extend(cache_refused(cards.cache_problem(), &mut told, now));
            updates
        }),
    })
}

/// The event that says the cache directory is not used, the first time each reason is seen.
fn cache_refused(problem: Option<String>, told: &mut Option<String>, now_ms: i64) -> Option<Update> {
    if problem == *told {
        return None;
    }
    told.clone_from(&problem);
    Some(Update::Event(WatchEvent {
        at_ms: now_ms,
        mark: Mark::Warn,
        text: msg!(
            "watch.quota.cache_refused",
            "quota のキャッシュは使わず、数値はこのプロセスの中だけに持つ: {reason}",
            reason = problem?
        ),
        tone: None,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::iso;
    use crate::test_support::values;
    use crate::watch::core::quota::session::QUOTA_WINDOW_MS;
    use crate::watch::core::types::quota::{QuotaSessionMode, QuotaWindowView};

    fn options(quota_session: bool, at: &[&str]) -> Options {
        Options {
            once: true,
            json: true,
            quota_session,
            quota_session_at: at.iter().map(std::string::ToString::to_string).collect(),
            ..crate::test_support::options()
        }
    }

    fn settings(entries: &[(&str, Value)], options: &Options) -> Result<QuotaSettings, String> {
        let written: Vec<String> = entries.iter().map(|(key, _)| key.to_ascii_lowercase()).collect();
        QuotaSettings::from_values(&values(entries), options, Path::new("/work/site"), |key| {
            written.iter().any(|name| name == key)
        })
    }

    fn plan_clis(settings: &QuotaSettings) -> Vec<(&'static str, Option<Vec<u32>>)> {
        settings
            .plans
            .iter()
            .map(|plan| (plan.cli.name(), plan.at.clone()))
            .collect()
    }

    #[test]
    fn nothing_is_sent_by_default_and_the_section_is_on() {
        // The default: the quota is read and shown, and no window is opened (sending is a cost, so only the settings turn it on).
        let default = settings(&[], &options(false, &[])).unwrap();
        assert!(default.quota && default.plans.is_empty() && !default.flags_ignored);
        assert!(default.reads_quota());
        assert_eq!(default.cwd, default_sandbox(node_checks::cache_home(), "site"));
        assert_eq!(
            default_sandbox(Some(PathBuf::from("/c")), "site"),
            Path::new("/c/agents-harness/quota-session/site")
        );
        assert_eq!(default_sandbox(None, "site"), PathBuf::new());
        // Failing example: the section off and nothing to open reads nothing, so there is no reader.
        let off = settings(&[("QUOTA", Value::Bool(false))], &options(false, &[])).unwrap();
        assert!(!off.reads_quota());
        assert!(reader(&options(false, &[]), &off, Path::new("/work/site")).is_none());
        // A window to open reads the quota even with the section off: the decision needs the cards.
        let sending = settings(
            &[("QUOTA", Value::Bool(false)), ("QUOTA_SESSION", Value::Bool(true))],
            &options(false, &[]),
        )
        .unwrap();
        assert!(sending.reads_quota());
    }

    #[test]
    fn the_keys_of_the_settings_make_the_plans() {
        let both = settings(&[("QUOTA_SESSION", Value::Bool(true))], &options(false, &[])).unwrap();
        assert_eq!(plan_clis(&both), [("claude", None), ("codex", None)]);
        let timed = settings(
            &[
                ("QUOTA_SESSION_AT", Value::strs(&["09:00"])),
                ("QUOTA_SESSION_CODEX", Value::str("off")),
                ("QUOTA_SESSION_CLAUDE_AT", Value::strs(&["06:00", "21:00"])),
            ],
            &options(false, &[]),
        )
        .unwrap();
        assert_eq!(plan_clis(&timed), [("claude", Some(vec![360, 1260]))]);
        // A key names only its own CLI: Claude on by its own key leaves Codex off.
        let own = settings(&[("QUOTA_SESSION_CLAUDE", Value::str("on"))], &options(false, &[])).unwrap();
        assert_eq!(plan_clis(&own), [("claude", None)]);
        let sandbox = settings(&[("QUOTA_SESSION_CWD", Value::str("tmp/box"))], &options(false, &[])).unwrap();
        assert_eq!(sandbox.cwd, Path::new("/work/site/tmp/box"));
    }

    #[test]
    fn a_bad_setting_stops_the_run_naming_the_key() {
        // Failing examples: a bad time in each of the three lists, a word that is not a mode, times beside "off", and a number where a time belongs.
        let cases: [(&[(&str, Value)], &str); 6] = [
            (
                &[("QUOTA_SESSION_AT", Value::strs(&["9:00"]))],
                "[watch] quota_session_at:",
            ),
            (
                &[("QUOTA_SESSION_CLAUDE_AT", Value::strs(&["25:00"]))],
                "[watch] quota_session_claude_at:",
            ),
            (
                &[("QUOTA_SESSION_CODEX_AT", Value::strs(&["noon"]))],
                "[watch] quota_session_codex_at:",
            ),
            (
                &[("QUOTA_SESSION_CLAUDE", Value::str("auto"))],
                "[watch] quota_session_claude:",
            ),
            (
                &[
                    ("QUOTA_SESSION_CODEX", Value::str("off")),
                    ("QUOTA_SESSION_CODEX_AT", Value::strs(&["09:00"])),
                ],
                "[watch] quota_session_codex:",
            ),
            (
                &[("QUOTA_SESSION_AT", Value::List(vec![Value::Int(900)]))],
                "[watch] quota_session_at:",
            ),
        ];
        for (entries, says) in cases {
            let error = settings(entries, &options(false, &[])).unwrap_err();
            assert!(error.starts_with(says), "{entries:?}: {error}");
        }
    }

    #[test]
    fn a_flag_counts_only_where_the_settings_write_no_quota_session_key() {
        // Passing examples: no key written, so `--quota-session` opens both, and `--quota-session-at` names the times.
        let flag = settings(&[], &options(true, &[])).unwrap();
        assert_eq!(plan_clis(&flag), [("claude", None), ("codex", None)]);
        assert!(!flag.flags_ignored);
        let at = settings(&[], &options(false, &["09:00"])).unwrap();
        assert_eq!(
            plan_clis(&at),
            [("claude", Some(vec![540])), ("codex", Some(vec![540]))]
        );
        // Failing example: any key written means the flags are ignored and said so, even a key that turns the session off.
        let ignored = settings(&[("QUOTA_SESSION", Value::Bool(false))], &options(true, &["09:00"])).unwrap();
        assert!(ignored.flags_ignored && ignored.plans.is_empty());
        // No flag given, nothing to ignore.
        assert!(
            !settings(&[("QUOTA_SESSION", Value::Bool(false))], &options(false, &[]))
                .unwrap()
                .flags_ignored
        );
    }

    fn cards(window: Option<QuotaWindowView>, fetched_at_ms: i64) -> Vec<QuotaCard> {
        let mut card = crate::test_support::quota_card();
        card.windows = window.into_iter().collect();
        card.fetched_at_ms = Some(fetched_at_ms);
        vec![card]
    }

    fn five_hour(resets_at_ms: Option<i64>) -> QuotaWindowView {
        QuotaWindowView {
            name: "5h".to_string(),
            used_percent: 10.0,
            resets_at_ms,
        }
    }

    #[test]
    fn the_rows_carry_the_mode_the_next_time_and_whether_the_window_is_open() {
        let now = iso::parse("2026-09-16T00:02:00Z").unwrap();
        let plans = [QuotaSessionPlan {
            cli: QuotaSessionCli::Claude,
            at: Some(vec![360, 840]),
        }];
        let open = cards(Some(five_hour(Some(now + 3_600_000))), now);
        let rows = mode_rows(&plans, &open, |_| true, now, 9 * 60);
        // One row per CLI, always: Codex is off, and Claude is on its listed times with the window open until the reset the quota gave.
        assert_eq!(
            rows.iter().map(|row| row.cli.as_str()).collect::<Vec<_>>(),
            ["claude", "codex"]
        );
        assert_eq!(
            (rows[0].mode, rows[0].next_at_minutes),
            (QuotaSessionMode::Manual, Some(840))
        );
        assert_eq!(
            rows[0].send.window,
            Some(QuotaSessionWindow {
                open: true,
                closes_at_ms: Some(now + 3_600_000)
            })
        );
        assert_eq!((rows[1].mode, rows[1].send.window), (QuotaSessionMode::Off, None));
        // The state of a send is never in these rows.
        assert!(rows.iter().all(|row| !row.send.sending
            && row.send.sent_at_ms.is_none()
            && row.send.last_failure.is_none()
            && !row.send.gave_up));
        // Failing examples: a CLI that is not installed is off with the reason; a closed window reads closed; no card says nothing about the window.
        let missing = mode_rows(&plans, &open, |_| false, now, 9 * 60);
        assert_eq!(
            (missing[0].mode, missing[0].note.is_some()),
            (QuotaSessionMode::Off, true)
        );
        let shut = cards(Some(five_hour(Some(now - 60_000))), now);
        assert_eq!(
            mode_rows(&plans, &shut, |_| true, now, 0)[0]
                .send
                .window
                .map(|window| window.open),
            Some(false)
        );
        assert_eq!(mode_rows(&plans, &[], |_| true, now, 0)[0].send.window, None);
        // Codex's "nothing is running" shape: five hours ahead to the second reads as closed, with no close time.
        let not_started = cards(Some(five_hour(Some(now + QUOTA_WINDOW_MS))), now);
        assert_eq!(
            mode_rows(&plans, &not_started, |_| true, now, 0)[0]
                .send
                .window
                .map(|window| window.open),
            Some(false)
        );
    }

    #[test]
    fn a_window_this_watch_opened_reads_open_until_the_clock_says_it_ended() {
        use crate::watch::core::quota::session::OpenedWindow;
        let now = iso::parse("2026-09-16T00:02:00Z").unwrap();
        let shut = cards(Some(five_hour(Some(now - 60_000))), now);
        let opened = OpenedWindow {
            at_ms: now - 60_000,
            resets_at_ms: now - 60_000 + QUOTA_WINDOW_MS,
        };
        let state = window_state(&shut, QuotaSessionCli::Claude, now, Some(opened)).unwrap();
        assert_eq!((state.open, state.closes_at_ms), (true, Some(opened.resets_at_ms)));
    }
}
