//! What the machine's clock says: the time, the time since boot, and the local time (the form of Python's `time.strftime(..., time.localtime(...))`) with its offset from UTC.
//!
//! This module reads the machine (the system clock and the time zone of the process). The calendar arithmetic on values the caller gives is `crate::iso`, which reads nothing, so `core` may read it and may not read this.
//!
//! The standard library has no local-time conversion, so this calls `libc::localtime_r` (the one call of the crate).

use std::time::{SystemTime, UNIX_EPOCH};

/// The current time (seconds since the epoch).
pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64)
}

/// The current time (milliseconds since the epoch). `i64::MAX` if it does not fit, 0 if the clock is before the epoch.
pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| i64::try_from(since.as_millis()).unwrap_or(i64::MAX))
}

/// The clock since boot (seconds of Python's `time.clock_gettime(time.CLOCK_BOOTTIME)`). Used for `requested_boot` in the restart record,
/// compared on the same clock as the agent's starttime
/// (→ docs/decisions/restart.md#restart-の名乗りは時計の誤差を見込んだウィンドウで比べる). Only linux has this clock; on other OSes it returns 0
/// (on an OS without /proc, restart stops before reading this).
pub fn boot_now() -> f64 {
    #[cfg(target_os = "linux")]
    {
        #[repr(C)]
        struct Timespec {
            sec: i64,
            nsec: i64,
        }
        unsafe extern "C" {
            fn clock_gettime(clock: i32, out: *mut Timespec) -> i32;
        }
        /// linux's CLOCK_BOOTTIME.
        const CLOCK_BOOTTIME: i32 = 7;
        let mut spec = Timespec { sec: 0, nsec: 0 };
        // SAFETY: clock_gettime writes only the location it is given.
        if unsafe { clock_gettime(CLOCK_BOOTTIME, &raw mut spec) } == 0 {
            return spec.sec as f64 + spec.nsec as f64 / 1e9;
        }
    }
    0.0
}

/// The local time of `seconds` as C's `struct tm`. None when `localtime_r` cannot convert it (a year that does not fit).
fn local_tm(seconds: i64) -> Option<libc::tm> {
    // The type is left to `localtime_r`: naming `libc::time_t` warns as deprecated on musl, where the crate plans to widen it.
    let seconds = seconds as _;
    // SAFETY: `libc::tm` is plain integers and a pointer, for which all-zero bytes are a valid value (the pointer is null).
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: localtime_r reads and writes only the 2 locations it is given.
    let done = unsafe { libc::localtime_r(&raw const seconds, &raw mut tm) };
    (!done.is_null()).then_some(tm)
}

/// `%Y-%m-%d<separator>%H:%M:%S` (local time). The seconds as they are, when the time cannot be converted.
pub fn local(seconds: i64, separator: char) -> String {
    let Some(tm) = local_tm(seconds) else {
        return seconds.to_string();
    };
    format!(
        "{:04}-{:02}-{:02}{separator}{:02}:{:02}:{:02}",
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min,
        tm.tm_sec
    )
}

/// The offset of the local time zone from UTC, in minutes, at `at_ms`. 0 when the time cannot be converted.
pub fn utc_offset_minutes(at_ms: i64) -> i32 {
    local_tm(at_ms / 1_000).map_or(0, |tm| (tm.tm_gmtoff / 60) as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The environment variable that makes `offset_in_child` print the offset. Without it the test does nothing, so a plain run is not affected.
    const CHILD: &str = "AGENTS_HARNESS_TEST_UTC_OFFSET_CHILD";

    /// The half that runs inside the child process started by `offset_under`, whose `TZ` is set.
    #[test]
    fn offset_in_child() {
        if std::env::var_os(CHILD).is_some() {
            println!("offset={}", utc_offset_minutes(0));
        }
    }

    /// The offset that a process with `TZ` set to `tz` reads. The environment of the test process is not changed (changing it would race
    /// with the other tests), so the test executable is started again with only `offset_in_child`.
    fn offset_under(tz: &str) -> i32 {
        let done = std::process::Command::new(std::env::current_exe().expect("test executable"))
            .args(["offset_in_child", "--nocapture", "--test-threads=1"])
            .env("TZ", tz)
            .env(CHILD, "1")
            .output()
            .expect("the child starts");
        assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
        let out = String::from_utf8_lossy(&done.stdout);
        // The harness prints the name of the test before the output on the same line, so the value is found after the mark.
        let (_, value) = out.split_once("offset=").expect(&out);
        value.lines().next().unwrap_or_default().trim().parse().expect(&out)
    }

    /// Passing example: the time zone of UTC gives 0. Failing example (the pair): a zone 9 hours ahead gives 540, not 0. A POSIX `TZ` string
    /// is used so that the result does not depend on the time zone database of the machine.
    #[test]
    fn the_offset_follows_the_time_zone() {
        assert_eq!(offset_under("UTC0"), 0);
        assert_eq!(offset_under("JST-9"), 540);
        assert_eq!(offset_under("EST5"), -300);
    }
}
