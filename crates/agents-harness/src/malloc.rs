//! Limits the number of glibc malloc arenas, so that a long-running `harness watch` does not keep growing
//! (→ docs/decisions/release.md#glibc-の-build-の-malloc-の-arena-は実行ファイルの中で-2-つに制限する).
//!
//! glibc gives every thread that allocates its own arena, up to eight times the number of CPUs, and keeps the memory a thread freed
//! inside that arena. `watch` starts many short-lived threads (they read the output of child processes), so the arenas hold freed memory
//! that no other thread reuses, and the process grows by 1 to 2 MB an hour. Two arenas stopped the growth in the measurement.
//! Other targets (macOS, and a non-glibc libc) have no such arenas, so this does nothing there.

/// The number of arenas: the main arena and one more (the value that did not grow in the measurement).
#[cfg(any(all(target_os = "linux", target_env = "gnu"), test))]
pub const ARENA_MAX: i32 = 2;

/// The value to give `mallopt(M_ARENA_MAX, …)`, or `None` when the user already decided it with `MALLOC_ARENA_MAX`
/// (an explicit setting of the environment wins over this default).
#[cfg(any(all(target_os = "linux", target_env = "gnu"), test))]
fn arena_limit(user_setting: Option<&std::ffi::OsStr>) -> Option<i32> {
    match user_setting {
        Some(_) => None,
        None => Some(ARENA_MAX),
    }
}

/// Limits the arenas. It has to run in `main` before the first thread starts: arenas that exist already are not taken back.
/// Returns whether the limit was set by this call.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
pub fn limit_arenas() -> bool {
    let Some(limit) = arena_limit(std::env::var_os("MALLOC_ARENA_MAX").as_deref()) else {
        return false;
    };
    // mallopt returns 1 on success and 0 on an error.
    unsafe { libc::mallopt(libc::M_ARENA_MAX, limit) == 1 }
}

/// A target without glibc arenas: nothing to limit.
#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
pub fn limit_arenas() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    /// A pair of the cases of `arena_limit`: no setting gets the limit; a setting of the user (any value, even an empty one) keeps its own.
    #[test]
    fn the_limit_is_set_only_when_the_user_did_not_decide() {
        assert_eq!(arena_limit(None), Some(ARENA_MAX));
        assert_eq!(arena_limit(Some(OsStr::new("8"))), None);
        assert_eq!(arena_limit(Some(OsStr::new(""))), None);
    }

    /// On glibc the call really reaches `mallopt` (it returns 1), unless the environment of the test has its own `MALLOC_ARENA_MAX`.
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    #[test]
    fn mallopt_accepts_the_limit() {
        if std::env::var_os("MALLOC_ARENA_MAX").is_none() {
            assert!(limit_arenas());
        }
    }

    /// Where there are no arenas to limit, the call does nothing and says so.
    #[cfg(not(all(target_os = "linux", target_env = "gnu")))]
    #[test]
    fn nothing_to_limit_without_glibc() {
        assert!(!limit_arenas());
    }
}
