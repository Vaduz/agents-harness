//! **When a scheduled quota session fires.** Pure.
//!
//! The automatic mode opens the five-hour window whenever it is found closed, which keeps one open around the clock. A person who works office hours does not want
//! that: a window opened at 04:00 is spent by 09:00, and the day holds a fixed number of them. A list of times (`09:00`, `14:00`) says when a window should begin
//! instead, and **turns the automatic mode off**: between the listed times a closed window stays closed.
//!
//! The current time arrives as `now_ms` and the zone as `offset_minutes`, so the times mean what the person reading the screen means by them. The firing decision
//! takes the window's state as an argument rather than the quota cards, so the same decision serves any CLI with a five-hour window.

use std::collections::BTreeMap;

use crate::iso;
use crate::msg;

/// A listed time, as minutes since midnight in the watch's clock.
pub type ScheduledTime = u32;

/// Which day each listed time last fired on, keyed by the time. The day is the watch clock's `YYYY-MM-DD`, which makes "once per listed time per day" arithmetic
/// rather than a timer, and makes it survive a watch that runs for a week.
pub type FiredTimes = BTreeMap<ScheduledTime, String>;

/// `YYYY-MM-DD` of an epoch time in the zone given as minutes east of UTC.
fn day_at(at_ms: i64, offset_minutes: i32) -> String {
    iso::format(at_ms + i64::from(offset_minutes) * 60_000)[..10].to_string()
}

/// Minutes since midnight in the zone.
pub fn minute_of_day_at(at_ms: i64, offset_minutes: i32) -> u32 {
    let local = at_ms + i64::from(offset_minutes) * 60_000;
    u32::try_from(local.rem_euclid(iso::DAY_MS) / 60_000).unwrap_or(0)
}

/// `HH:MM` of an epoch time in the zone.
pub fn hour_minute_at(at_ms: i64, offset_minutes: i32) -> String {
    format_schedule_time(minute_of_day_at(at_ms, offset_minutes))
}

/// A listed time as `HH:MM`, which is how the screen and the log say it.
pub fn format_schedule_time(minutes: ScheduledTime) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// Reads the listed times, or says what is wrong with them. `where_` names **exactly which list** (the key in the settings, or the flag), because the commonest
/// mistake is not knowing which of several the watcher actually read.
///
/// 24-hour `HH:MM` with both fields padded: `9:00` is refused rather than read as 09:00, because a setting written one way in one line and another way in the next
/// is the work of an author who is guessing at the format.
pub fn parse_schedule_times(times: &[String], where_: &str) -> Result<Vec<ScheduledTime>, String> {
    if times.is_empty() {
        return Err(msg!(
            "watch.quota.schedule.empty",
            "{where_}: 時刻が 1 つは要る（自動の mode にするなら、この指定自体を書かない）",
            where_ = where_
        ));
    }
    let mut minutes: Vec<ScheduledTime> = Vec::new();
    for raw in times {
        let Some(value) = parse_time(raw.trim()) else {
            return Err(msg!(
                "watch.quota.schedule.bad_time",
                "{where_}: \"{raw}\" は時刻ではない。24 時間制の HH:MM で書く（\"9:00\" でなく \"09:00\"）",
                where_ = where_,
                raw = raw
            ));
        };
        // Two entries for one time would fire once and leave the author believing it fired twice.
        if minutes.contains(&value) {
            return Err(msg!(
                "watch.quota.schedule.twice",
                "{where_}: \"{raw}\" が 2 回書いてある",
                where_ = where_,
                raw = raw
            ));
        }
        minutes.push(value);
    }
    minutes.sort_unstable();
    Ok(minutes)
}

/// `HH:MM` with two digits each, hour 00-23 and minute 00-59.
fn parse_time(text: &str) -> Option<ScheduledTime> {
    let bytes = text.as_bytes();
    if bytes.len() != 5 || bytes[2] != b':' || ![0, 1, 3, 4].iter().all(|&at| bytes[at].is_ascii_digit()) {
        return None;
    }
    let hour: u32 = text[..2].parse().ok()?;
    let minute: u32 = text[3..].parse().ok()?;
    (hour < 24 && minute < 60).then_some(hour * 60 + minute)
}

/// The listed times that are already behind the clock, marked as done for today.
///
/// **No catch-up.** A watch started at 15:00 must not fire this morning's three times one after another: they would open one window between them and spend three
/// messages doing it, and the person who listed 09:00 wanted a window at 09:00, not at 15:00. The times behind the clock are therefore marked as though they had fired,
/// and the next listed time is the next thing that happens.
///
/// A time counts as behind only once the clock has **moved past its minute**, so a watch started at 09:00:30 still opens the 09:00 window: the schedule asked for one
/// at 09:00 and none has been sent.
pub fn arm_schedule(times: &[ScheduledTime], now_ms: i64, offset_minutes: i32) -> FiredTimes {
    let today = day_at(now_ms, offset_minutes);
    let now = minute_of_day_at(now_ms, offset_minutes);
    times
        .iter()
        .filter(|&&time| time < now)
        .map(|&time| (time, today.clone()))
        .collect()
}

/// What one look at the clock decides. `fired` comes back updated, so the caller writes it back instead of doing the arithmetic itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScheduleAction {
    Idle,
    /// A listed time has come round and the window is closed: open it.
    Open {
        at: ScheduledTime,
        fired: FiredTimes,
    },
    /// The same, but a window is already open. Nothing is sent: a message cannot reset an open window, so sending would only spend one.
    Skip {
        at: ScheduledTime,
        fired: FiredTimes,
    },
}

/// Whether a listed time has come round, and what to do about it.
///
/// "At 09:00" means **the first look at or after 09:00 that day**, so a look that lands late still fires, exactly once. Several due at once means the machine was asleep
/// or suspended across them; they are all marked as done and only the **latest** is acted on, because one window is what they add up to.
///
/// `window_open` is whether the five-hour window is open, decided by the caller from whatever it can read.
pub fn schedule_tick(
    times: &[ScheduledTime],
    fired: &FiredTimes,
    now_ms: i64,
    offset_minutes: i32,
    window_open: bool,
) -> ScheduleAction {
    let today = day_at(now_ms, offset_minutes);
    let now = minute_of_day_at(now_ms, offset_minutes);
    let due: Vec<ScheduledTime> = times
        .iter()
        .copied()
        .filter(|&time| time <= now && fired.get(&time) != Some(&today))
        .collect();
    let Some(&at) = due.iter().max() else {
        return ScheduleAction::Idle;
    };
    let mut fired = fired.clone();
    for time in due {
        fired.insert(time, today.clone());
    }
    if window_open {
        ScheduleAction::Skip { at, fired }
    } else {
        ScheduleAction::Open { at, fired }
    }
}

/// The next listed time: today's if one is still ahead, and otherwise tomorrow's first. None only for an empty list.
pub fn next_schedule_time(times: &[ScheduledTime], now_ms: i64, offset_minutes: i32) -> Option<ScheduledTime> {
    let now = minute_of_day_at(now_ms, offset_minutes);
    // Strictly ahead: the minute that has just fired is behind, and its next turn is tomorrow.
    times
        .iter()
        .copied()
        .filter(|&time| time > now)
        .min()
        .or_else(|| times.iter().copied().min())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::strings;

    /// The watch's clock for these tables: JST, nine hours ahead. A non-zero offset is the point: with zero, a wrong answer that used UTC would still look right.
    const JST: i32 = 540;
    /// A negative one, for the same reason in the other direction (US Eastern, standard time).
    const EST: i32 = -300;

    /// A wall-clock time in the watch's zone, as epoch ms.
    fn at(day: &str, time: &str, offset: i32) -> i64 {
        let sign = if offset < 0 { '-' } else { '+' };
        let abs = offset.abs();
        iso::parse(&format!("{day}T{time}{sign}{:02}:{:02}", abs / 60, abs % 60)).unwrap()
    }

    fn jst(day: &str, time: &str) -> i64 {
        at(day, time, JST)
    }

    #[test]
    fn the_listed_times_are_read_sorted_and_the_bad_ones_refused() {
        // Passing examples: one time, an unsorted list, both ends of the day, surrounding space.
        let good = [
            (vec!["09:00"], vec![540]),
            (vec!["14:00", "06:00", "21:30"], vec![360, 840, 1290]),
            (vec!["00:00", "23:59"], vec![0, 1439]),
            (vec![" 09:00 "], vec![540]),
        ];
        for (times, want) in good {
            assert_eq!(parse_schedule_times(&strings(&times), "config"), Ok(want), "{times:?}");
        }
        // Failing examples: an empty list, a single-digit hour, hour 24, minute 60, seconds, a word, a duplicate, a number.
        let bad: [(Vec<&str>, &str); 8] = [
            (vec![], "時刻が 1 つは要る"),
            (vec!["9:00"], "\"9:00\" は時刻ではない"),
            (vec!["24:00"], "は時刻ではない"),
            (vec!["12:60"], "は時刻ではない"),
            (vec!["09:00:00"], "は時刻ではない"),
            (vec!["noon"], "は時刻ではない"),
            (vec!["09:00", "09:00"], "2 回書いてある"),
            (vec!["900"], "は時刻ではない"),
        ];
        for (times, says) in bad {
            let error = parse_schedule_times(&strings(&times), "[watch] quota_session_at").unwrap_err();
            assert!(error.contains(says), "{times:?}: {error}");
            // The message names the list it was about, because the file and the flag are both possible.
            assert!(error.starts_with("[watch] quota_session_at:"), "{error}");
        }
    }

    #[test]
    fn a_listed_time_is_written_back_as_hh_mm() {
        for (text, minutes) in [
            ("00:00", 0),
            ("06:00", 360),
            ("09:00", 540),
            ("14:00", 840),
            ("23:59", 1439),
        ] {
            assert_eq!(format_schedule_time(minutes), text);
        }
    }

    #[test]
    fn arming_marks_the_times_behind_the_clock_as_done() {
        let day = "2026-09-16";
        let cases: [(&str, Vec<u32>, Vec<u32>, &str); 5] = [
            (
                "15:00:00",
                vec![360, 540, 840],
                vec![360, 540, 840],
                "started in the afternoon: the morning is not made up",
            ),
            (
                "08:59:00",
                vec![360, 540],
                vec![360],
                "the one still ahead is left alone",
            ),
            (
                "09:00:30",
                vec![540],
                vec![],
                "still inside the 09:00 minute, so it will fire",
            ),
            ("00:00:00", vec![0], vec![], "midnight exactly, at the moment it is due"),
            (
                "23:59:59",
                vec![0, 1439],
                vec![0],
                "this morning's midnight is behind; 23:59 is this minute",
            ),
        ];
        for (now, times, done, why) in cases {
            let want: FiredTimes = done.into_iter().map(|time| (time, day.to_string())).collect();
            assert_eq!(arm_schedule(&times, jst(day, now), JST), want, "{now}: {why}");
        }
        // The watch's clock decides the day, not the host's: 01:00Z is still the 15th at UTC-5.
        let fired = arm_schedule(&[540], iso::parse("2026-09-16T01:00:00Z").unwrap(), EST);
        assert_eq!(fired, FiredTimes::from([(540, "2026-09-15".to_string())]));
    }

    fn tick(now: &str, fired: &[(u32, &str)], window_open: bool, day: &str) -> ScheduleAction {
        let fired: FiredTimes = fired.iter().map(|(time, day)| (*time, day.to_string())).collect();
        schedule_tick(&[360, 540, 840], &fired, jst(day, now), JST, window_open)
    }

    fn fired(entries: &[(u32, &str)]) -> FiredTimes {
        entries.iter().map(|(time, day)| (*time, day.to_string())).collect()
    }

    #[test]
    fn a_tick_fires_each_listed_time_once_a_day() {
        let d = "2026-09-16";
        assert_eq!(
            tick("05:59:59", &[], false, d),
            ScheduleAction::Idle,
            "before the first"
        );
        assert_eq!(
            tick("06:00:00", &[], false, d),
            ScheduleAction::Open {
                at: 360,
                fired: fired(&[(360, d)])
            }
        );
        // A look that lands minutes late still fires, and says which time it was.
        assert_eq!(
            tick("06:07:00", &[], false, d),
            ScheduleAction::Open {
                at: 360,
                fired: fired(&[(360, d)])
            }
        );
        assert_eq!(
            tick("06:30:00", &[(360, d)], false, d),
            ScheduleAction::Idle,
            "not twice in a day"
        );
        assert_eq!(
            tick("06:00:00", &[(360, d)], false, "2026-09-17"),
            ScheduleAction::Open {
                at: 360,
                fired: fired(&[(360, "2026-09-17")])
            },
            "the same time again the next day"
        );
        // While the window is open nothing is sent, and the time is still marked as done.
        assert_eq!(
            tick("09:00:00", &[(360, d)], true, d),
            ScheduleAction::Skip {
                at: 540,
                fired: fired(&[(360, d), (540, d)])
            }
        );
        // A machine asleep from 05:00 to 15:00: three times came round, one window is what they add up to.
        assert_eq!(
            tick("15:00:00", &[], false, d),
            ScheduleAction::Open {
                at: 840,
                fired: fired(&[(360, d), (540, d), (840, d)])
            }
        );
    }

    #[test]
    fn a_tick_crosses_midnight_and_leaves_its_input_alone() {
        // Yesterday having fired says nothing about today.
        let yesterday = fired(&[(0, "2026-09-16")]);
        assert_eq!(
            schedule_tick(&[0], &yesterday, jst("2026-09-17", "00:00:10"), JST, false),
            ScheduleAction::Open {
                at: 0,
                fired: fired(&[(0, "2026-09-17")])
            }
        );
        assert_eq!(yesterday, fired(&[(0, "2026-09-16")]));
    }

    #[test]
    fn the_next_time_is_today_s_if_one_is_ahead_and_tomorrow_s_first_otherwise() {
        let times = [360, 540, 840];
        let cases = [
            ("00:30:00", Some(360)),
            ("06:00:00", Some(540)), // the one just fired is behind
            ("07:00:00", Some(540)),
            ("23:00:00", Some(360)), // past the last: tomorrow morning
        ];
        for (now, want) in cases {
            assert_eq!(next_schedule_time(&times, jst("2026-09-16", now), JST), want, "{now}");
        }
        assert_eq!(next_schedule_time(&[], 0, JST), None);
    }

    #[test]
    fn the_clock_helpers_use_the_zone_given() {
        let moment = iso::parse("2026-09-16T20:30:00Z").unwrap();
        assert_eq!(day_at(moment, JST), "2026-09-17");
        assert_eq!(day_at(moment, 0), "2026-09-16");
        assert_eq!(minute_of_day_at(moment, JST), 5 * 60 + 30);
        assert_eq!(hour_minute_at(moment, JST), "05:30");
        assert_eq!(hour_minute_at(moment, EST), "15:30");
    }
}
