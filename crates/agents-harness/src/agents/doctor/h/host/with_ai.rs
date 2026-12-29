//! How `--with-ai` is run: the flag, which items were asked for, the refusal in CI, the one-at-a-time lock, the count of launches,
//! and the row of an item that is not run.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::agents::doctor::row::{Origin, Row, skipped};
use crate::msg;
use crate::pyjson::value::Json as J;

/// The flag that lets the H items start the host agents.
pub const FLAG: &str = "--with-ai";

/// The ids of the H items. `--with-ai=<id>,…` accepts only these.
const IDS: [&str; 4] = ["H01", "H02", "H03", "H04"];

/// Which H items were asked for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// No `--with-ai`: no host is started.
    #[default]
    Off,
    /// `--with-ai`: all the H items.
    All,
    /// `--with-ai=<id>,…`: only the listed items.
    Only(Vec<String>),
}

impl Mode {
    /// Whether the item is to be run.
    pub fn wants(&self, id: &str) -> bool {
        match self {
            Mode::Off => false,
            Mode::All => true,
            Mode::Only(ids) => ids.iter().any(|wanted| wanted == id),
        }
    }

    /// Whether any item is to be run.
    pub fn on(&self) -> bool {
        *self != Mode::Off
    }
}

/// Reads `--with-ai` and `--with-ai=<id>,…` from the arguments of doctor. `Err` is the message for a value that names no
/// item. A bare `--with-ai` together with a list means all the items.
pub fn parse(args: &[String]) -> Result<Mode, String> {
    let mut mode = Mode::Off;
    for arg in args {
        let listed = if arg == FLAG {
            mode = Mode::All;
            continue;
        } else if let Some(list) = arg.strip_prefix(&format!("{FLAG}=")) {
            list
        } else {
            continue;
        };
        let ids: Vec<String> = listed
            .split(',')
            .map(|id| id.trim().to_string())
            .filter(|id| !id.is_empty())
            .collect();
        let unknown: Vec<&String> = ids.iter().filter(|id| !IDS.contains(&id.as_str())).collect();
        if ids.is_empty() || !unknown.is_empty() {
            return Err(msg!(
                "doctor.h.unknown_ids",
                "{flag} の値は、項目の id をコンマで区切って指定する（{ids}）: {given}",
                flag = FLAG,
                ids = IDS.join(&msg!("doctor.list_separator", "・")),
                given = if listed.is_empty() {
                    msg!("doctor.h.empty_value", "（空）")
                } else {
                    listed.to_string()
                }
            ));
        }
        mode = match mode {
            Mode::All => Mode::All,
            Mode::Only(mut known) => {
                known.extend(ids);
                Mode::Only(known)
            }
            Mode::Off => Mode::Only(ids),
        };
    }
    Ok(mode)
}

static MODE: Mutex<Mode> = Mutex::new(Mode::Off);
static LAUNCHES: AtomicUsize = AtomicUsize::new(0);
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// Records what `doctor` was asked for, and zeroes the count of launches. Called once by `run`.
pub fn set_mode(mode: Mode) {
    *MODE.lock().unwrap_or_else(PoisonError::into_inner) = mode;
    LAUNCHES.store(0, Ordering::SeqCst);
}

/// What `doctor` was asked for.
pub fn mode() -> Mode {
    MODE.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// How many times a host agent was started (the logins read by `auth status` and `login status` do not count: they do not
/// call AI).
pub fn launches() -> usize {
    LAUNCHES.load(Ordering::SeqCst)
}

/// The lock that makes the H items start hosts one at a time. `collect` runs the items in parallel, and three or four hosts
/// started at once would meet the quota and the rate limit at the same time.
pub fn one_at_a_time() -> MutexGuard<'static, ()> {
    ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Counts one launch of a host agent. Called by `launch`.
pub(super) fn count_launch() {
    LAUNCHES.fetch_add(1, Ordering::SeqCst);
}

/// The row of an item that is not run: `skipped`, with the reason that names the flag. The evidence key `needsFlag` marks it for
/// the summary line that counts the items `--with-ai` runs.
pub fn not_run_row(id: &str, origin: Origin) -> Row {
    let reason = match mode() {
        Mode::Only(ids) => msg!(
            "doctor.h.not_listed",
            "{flag}={ids} に指定していない",
            flag = FLAG,
            ids = ids.join(",")
        ),
        _ => msg!(
            "doctor.h.needs_flag",
            "{flag} を付けたときだけ実行する（ホストのエージェントを起動し、AI を呼ぶ）",
            flag = FLAG
        ),
    };
    let mut extra = J::obj();
    extra.set("needsFlag", FLAG);
    skipped(id, &reason, Some(extra), origin)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|arg| (*arg).to_string()).collect()
    }

    // A flag absent, bare, and with a list; and a list that names no item (an empty value, a name that is not an item).
    #[test]
    fn the_flag_is_read_bare_and_with_a_list_and_a_list_must_name_items() {
        assert_eq!(parse(&args(&["--json", "-v"])), Ok(Mode::Off));
        assert_eq!(parse(&args(&["--with-ai"])), Ok(Mode::All));
        assert_eq!(
            parse(&args(&["--with-ai=H01,H03"])),
            Ok(Mode::Only(vec!["H01".to_string(), "H03".to_string()]))
        );
        assert_eq!(parse(&args(&["--with-ai=H01", "--with-ai"])), Ok(Mode::All));
        assert_eq!(parse(&args(&["--with-ai", "--with-ai=H01"])), Ok(Mode::All));
        for bad in ["--with-ai=", "--with-ai=H09", "--with-ai=H01,C01"] {
            assert!(parse(&args(&[bad])).is_err(), "{bad}");
        }
    }

    // Which items a mode runs: none when off, all when bare, the listed ones when listed.
    #[test]
    fn a_mode_runs_the_items_it_names() {
        assert!(!Mode::Off.wants("H01") && !Mode::Off.on());
        assert!(Mode::All.wants("H04") && Mode::All.on());
        let only = Mode::Only(vec!["H02".to_string()]);
        assert!(only.wants("H02") && !only.wants("H01") && only.on());
    }
}
