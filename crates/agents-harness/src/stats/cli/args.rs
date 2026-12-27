//! The arguments of `harness stats`.

use crate::msg;
use crate::period::{self, Conflict, Period};
use crate::stats::core::table::Sections;

/// How many days are shown when no span is given.
pub const DEFAULT_DAYS: u32 = 7;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    pub period: Period,
    /// The whole machine, not only the repository the command is typed in.
    pub all: bool,
    /// Where to write the page.
    pub html: Option<String>,
    pub sections: Sections,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    Help,
    Run(Options),
}

fn need_value(flag: &str) -> String {
    msg!("stats.need_value", "{flag} には値が要る", flag = flag)
}

/// `YYYY-MM-DD` that is a date of the calendar.
fn date(flag: &str, text: &str) -> Result<String, String> {
    period::date(text).ok_or_else(|| {
        msg!(
            "stats.bad_date",
            "{flag} は YYYY-MM-DD の日付で書く（{value} は読めない）",
            flag = flag,
            value = text
        )
    })
}

pub fn read_request(args: &[String]) -> Result<Request, String> {
    let mut days: Option<u32> = None;
    let mut since: Option<String> = None;
    let mut until: Option<String> = None;
    let mut all = false;
    let mut html = None;
    let mut only: Vec<String> = Vec::new();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        let mut value = |flag: &str| iter.next().cloned().ok_or_else(|| need_value(flag));
        match arg.as_str() {
            "-h" | "--help" => return Ok(Request::Help),
            "--all" => all = true,
            "--days" => {
                let text = value("--days")?;
                days = Some(period::days(&text).ok_or_else(|| {
                    msg!(
                        "stats.bad_days",
                        "--days は 1 以上 3650 以下の整数（{value} は読めない）",
                        value = text
                    )
                })?);
            }
            "--since" => since = Some(date("--since", &value("--since")?)?),
            "--until" => until = Some(date("--until", &value("--until")?)?),
            "--html" => html = Some(value("--html")?),
            "--only" => only.push(value("--only")?),
            other => {
                return Err(msg!(
                    "stats.unknown_arg",
                    "知らない引数: {arg}（使えるフラグは harness stats --help）",
                    arg = other
                ));
            }
        }
    }
    let period = match period::from_flags(days, since, until) {
        Ok(period) => period.unwrap_or(Period::Days(DEFAULT_DAYS)),
        Err(Conflict::DaysAndDates) => {
            return Err(msg!(
                "stats.days_and_dates",
                "--days と --since・--until は一緒に使えない"
            ));
        }
        Err(Conflict::UntilAlone) => return Err(msg!("stats.until_alone", "--until は --since と一緒に使う")),
        Err(Conflict::UntilBeforeSince) => {
            return Err(msg!(
                "stats.until_before_since",
                "--until は --since と同じか、それより後の日付にする"
            ));
        }
    };
    let sections = if only.is_empty() {
        Sections::ALL
    } else {
        let mut sections = Sections {
            issues: false,
            sessions: false,
            waiting: false,
            quota: false,
        };
        for name in &only {
            match name.as_str() {
                "issues" => sections.issues = true,
                "sessions" => sections.sessions = true,
                "waiting" => sections.waiting = true,
                "quota" => sections.quota = true,
                other => {
                    return Err(msg!(
                        "stats.bad_only",
                        "--only は issues・sessions・waiting・quota のどれか（{value} は知らない）",
                        value = other
                    ));
                }
            }
        }
        sections
    };
    Ok(Request::Run(Options {
        period,
        all,
        html,
        sections,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(args: &[&str]) -> Result<Request, String> {
        read_request(&args.iter().map(std::string::ToString::to_string).collect::<Vec<_>>())
    }

    fn options(args: &[&str]) -> Options {
        match read(args).unwrap() {
            Request::Run(options) => options,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn with_no_argument_it_is_the_last_seven_days_of_this_repository_with_every_total() {
        let options = options(&[]);
        assert_eq!(options.period, Period::Days(7));
        assert!(!options.all && options.html.is_none());
        assert_eq!(options.sections, Sections::ALL);
    }

    #[test]
    fn the_span_is_the_last_days_or_a_pair_of_dates_and_not_both() {
        assert_eq!(options(&["--days", "30"]).period, Period::Days(30));
        assert_eq!(
            options(&["--since", "2026-11-01", "--until", "2026-11-03"]).period,
            Period::Dates {
                since: "2026-11-01".into(),
                until: Some("2026-11-03".into())
            }
        );
        assert_eq!(
            options(&["--since", "2026-11-01"]).period,
            Period::Dates {
                since: "2026-11-01".into(),
                until: None
            }
        );
        for bad in [
            &["--days", "3", "--since", "2026-11-01"][..],
            &["--until", "2026-11-01"],
            &["--since", "2026-11-02", "--until", "2026-11-01"],
            &["--days", "0"],
            &["--days", "x"],
            &["--since", "2026-13-01"],
            &["--since", "yesterday"],
        ] {
            assert!(read(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn only_picks_totals_and_may_be_given_several_times() {
        let one = options(&["--only", "waiting"]).sections;
        assert_eq!(
            (one.issues, one.sessions, one.waiting, one.quota),
            (false, false, true, false)
        );
        let two = options(&["--only", "issues", "--only", "quota"]).sections;
        assert_eq!(
            (two.issues, two.sessions, two.waiting, two.quota),
            (true, false, false, true)
        );
        assert!(read(&["--only", "tokens"]).is_err());
    }

    #[test]
    fn all_and_html_and_help_and_what_is_not_known() {
        assert!(options(&["--all"]).all);
        assert_eq!(options(&["--html", "/tmp/x.html"]).html.as_deref(), Some("/tmp/x.html"));
        assert_eq!(read(&["--help"]), Ok(Request::Help));
        assert_eq!(read(&["-h"]), Ok(Request::Help));
        assert!(read(&["--html"]).unwrap_err().contains("--html"));
        assert!(read(&["--wat"]).unwrap_err().contains("--wat"));
    }
}
