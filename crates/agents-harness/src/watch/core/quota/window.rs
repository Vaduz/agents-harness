//! The durations of the usage windows, and the names they are shown and cached under. Pure.

/// The length of the five-hour window, in minutes.
pub const FIVE_HOUR_WINDOW_MINUTES: i64 = 5 * 60;
/// The length of the weekly window, in minutes.
pub const WEEKLY_WINDOW_MINUTES: i64 = 7 * 24 * 60;

/// The names of the windows. **They are keys inside the shared cache file**, so every program that shares it has to spell them the same way.
pub const FIVE_HOUR_NAME: &str = "5h";
pub const WEEKLY_NAME: &str = "7d";
pub const FABLE_NAME: &str = "Fable 7d";

/// A window with its length in minutes, when the source says it.
#[derive(Clone, Debug, PartialEq)]
pub struct WithDuration<T> {
    pub window_minutes: Option<i64>,
    pub window: T,
}

/// Sorts windows by **how long they actually are**, not by their position in the provider's answer: Codex's primary and secondary are not fixed. Only the two known
/// lengths are kept; anything else is ignored rather than shown under a label that might be wrong. The first of each length wins.
pub fn classify<T>(windows: Vec<Option<WithDuration<T>>>) -> (Option<T>, Option<T>) {
    let mut five_hour = None;
    let mut weekly = None;
    for window in windows.into_iter().flatten() {
        match window.window_minutes {
            Some(FIVE_HOUR_WINDOW_MINUTES) if five_hour.is_none() => five_hour = Some(window.window),
            Some(WEEKLY_WINDOW_MINUTES) if weekly.is_none() => weekly = Some(window.window),
            _ => {}
        }
    }
    (five_hour, weekly)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(minutes: Option<i64>, name: &'static str) -> Option<WithDuration<&'static str>> {
        Some(WithDuration {
            window_minutes: minutes,
            window: name,
        })
    }

    #[test]
    fn windows_are_sorted_by_length_whatever_their_position() {
        // Passing examples: the 5-hour window in either position, and the first of equal lengths winning.
        assert_eq!(
            classify(vec![with(Some(300), "a"), with(Some(10080), "b")]),
            (Some("a"), Some("b"))
        );
        assert_eq!(
            classify(vec![with(Some(10080), "b"), with(Some(300), "a")]),
            (Some("a"), Some("b"))
        );
        assert_eq!(
            classify(vec![with(Some(300), "first"), with(Some(300), "second")]),
            (Some("first"), None)
        );
        // Failing examples: an unknown length, no length, an absent window. They are left out.
        assert_eq!(classify(vec![with(Some(60), "x"), with(None, "y"), None]), (None, None));
    }
}
