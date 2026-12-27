//! How long a window is, from its name: the span its trend shows. Pure.

/// The span of a window whose name gives no length: a day.
pub const FALLBACK_HOURS: u64 = 24;

/// The longest span read from a name (7 days): the log is read back this far and no further.
pub const MAX_HOURS: u64 = 7 * 24;

/// The span in hours that the last word of the name gives: `5h`, `Fable 7d` and `7d` are 5, 168 and 168. A name that does not end in digits and `h` or `d`, a length of 0, and one over a week give [`FALLBACK_HOURS`].
pub fn window_hours(name: &str) -> u64 {
    let word = name.split_whitespace().next_back().unwrap_or("");
    let Some(unit) = word.chars().last() else {
        return FALLBACK_HOURS;
    };
    let digits = &word[..word.len() - unit.len_utf8()];
    let per_unit = match unit {
        'h' => 1,
        'd' => 24,
        _ => return FALLBACK_HOURS,
    };
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return FALLBACK_HOURS;
    }
    match digits.parse::<u64>().ok().and_then(|count| count.checked_mul(per_unit)) {
        Some(hours) if (1..=MAX_HOURS).contains(&hours) => hours,
        _ => FALLBACK_HOURS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_word_of_a_name_gives_the_span_and_anything_else_gives_a_day() {
        // (name, hours).
        let rows: [(&str, u64); 14] = [
            // Passing: a length read from the name.
            ("5h", 5),
            ("7d", 168),
            ("Fable 7d", 168),
            ("1d", 24),
            ("12h", 12),
            // Failing: no length that can be read.
            ("", FALLBACK_HOURS),
            ("weekly", FALLBACK_HOURS),
            ("5", FALLBACK_HOURS),
            ("h", FALLBACK_HOURS),
            ("5m", FALLBACK_HOURS),
            ("5 h", FALLBACK_HOURS),
            // Failing: a length that is 0 or longer than the log is read back.
            ("0h", FALLBACK_HOURS),
            ("8d", FALLBACK_HOURS),
            ("99999999999999999999d", FALLBACK_HOURS),
        ];
        for (name, hours) in rows {
            assert_eq!(window_hours(name), hours, "{name:?}");
        }
    }
}
