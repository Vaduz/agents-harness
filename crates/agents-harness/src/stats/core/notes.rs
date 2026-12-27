//! What is not counted on a local day (no record, not observed), as lines: the same words in the table and in the page. Pure.

use super::fmt::duration;
use super::report::DayNote;
use crate::msg;

/// What is not counted on a day, as words: none when the whole day was observed.
fn day_note_words(note: &DayNote) -> Option<String> {
    let mut parts = Vec::new();
    if note.no_record_ms > 0 {
        parts.push(msg!(
            "stats.day_no_record",
            "記録が無い {length}",
            length = duration(note.no_record_ms)
        ));
    }
    if note.unobserved_ms > 0 {
        parts.push(msg!(
            "stats.day_unobserved",
            "観測していない {length}",
            length = duration(note.unobserved_ms)
        ));
    }
    (!parts.is_empty()).then(|| parts.join(&msg!("stats.list_separator", "、")))
}

/// The notes of the days, with the days in a row that say the same thing made one line (`first - last`, each day alike): a log that began today would otherwise be a line for every day of the span before it.
pub fn day_note_lines(notes: &[DayNote]) -> Vec<String> {
    let mut groups: Vec<(String, String, String)> = Vec::new();
    for note in notes {
        let Some(words) = day_note_words(note) else {
            continue;
        };
        match groups.last_mut() {
            Some((_, last, same)) if *same == words && last != &note.day => last.clone_from(&note.day),
            _ => groups.push((note.day.clone(), note.day.clone(), words)),
        }
    }
    groups
        .into_iter()
        .map(|(first, last, words)| {
            if first == last {
                format!("{first}: {words}")
            } else {
                msg!(
                    "stats.day_note_run",
                    "{first} - {last}: {words}（日ごと）",
                    first = first,
                    last = last,
                    words = words
                )
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(day: &str, no_record_ms: i64, unobserved_ms: i64) -> DayNote {
        DayNote {
            day: day.into(),
            no_record_ms,
            unobserved_ms,
        }
    }

    #[test]
    fn days_in_a_row_that_say_the_same_are_one_line_and_a_different_day_is_its_own() {
        let day = 86_400_000;
        let lines = day_note_lines(&[
            note("2026-11-04", day, 0),
            note("2026-11-05", day, 0),
            note("2026-11-06", day, 0),
            note("2026-11-07", 3_600_000, 0),
            note("2026-11-08", 0, 0),
            note("2026-11-09", day, 0),
        ]);
        assert_eq!(
            lines,
            [
                "2026-11-04 - 2026-11-06: 記録が無い 1d00h（日ごと）",
                "2026-11-07: 記録が無い 1h00m",
                "2026-11-09: 記録が無い 1d00h",
            ]
        );
    }
}
