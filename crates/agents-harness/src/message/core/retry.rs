//! The pure part of what `message-wait` does after a turn ended with an API error: the record of the failures in a row, the delay that goes with their number, and the states in which the wake is put off
//! (→ docs/decisions/message.md#api-の失敗で終わったターンの後は間隔を空けて読んでいないメッセージで動かし直す).

use std::time::Duration;

use crate::session_status::Status;

/// The failures in a row of one session. `token` is new at every failure, so a hook that sleeps for an earlier one sees that it was replaced even when the count is the same again (a normal turn cleared
/// the record, and another failure followed).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failures {
    pub count: usize,
    pub token: String,
}

impl Failures {
    /// The record as its file holds it: `<count> <token>`.
    pub fn line(&self) -> String {
        format!("{} {}", self.count, self.token)
    }

    /// Reads `line`. None when it is not of the form.
    pub fn parse(text: &str) -> Option<Failures> {
        let (count, token) = text.trim().split_once(' ')?;
        let count = count.parse().ok()?;
        (!token.is_empty()).then(|| Failures {
            count,
            token: token.to_string(),
        })
    }
}

/// How long to wait before waking after the `count`-th failure in a row. None when there is no delay for it: nothing more is scheduled, so a failure that does not pass wakes a session at most
/// `delays.len()` times.
pub fn delay_after(count: usize, delays: &[Duration]) -> Option<Duration> {
    delays.get(count.checked_sub(1)?).copied()
}

/// Whether the wake is put off while the session is in this state. A running turn ends with a hook of its own, and an open question is answered inside one. Every other state is woken in: a session with a
/// shell command running may stay so for hours, and a state that cannot be read must not keep a message from its reader.
pub fn puts_off(status: Option<&Status>) -> bool {
    matches!(status, Some(Status::Busy | Status::Waiting))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::core::tune::RETRY_DELAYS;

    #[test]
    fn a_record_survives_its_line_and_anything_else_is_not_one() {
        // Passing: a written line, with or without the newline. Failing: an empty file, no token, a count that is not a number.
        let record = Failures {
            count: 3,
            token: "12-34".into(),
        };
        assert_eq!(Failures::parse(&record.line()), Some(record.clone()));
        assert_eq!(Failures::parse(&format!("{}\n", record.line())), Some(record));
        for bad in ["", "3", "3 ", "x 12-34"] {
            assert_eq!(Failures::parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn each_failure_up_to_the_number_of_delays_is_scheduled_and_none_after_it() {
        let delays: Vec<Duration> = [1, 5, 15, 60].map(Duration::from_secs).into();
        // Passing: the 1st to the 4th. Failing: the 5th and later, and a count of 0.
        for (count, seconds) in [(1, 1), (2, 5), (3, 15), (4, 60)] {
            assert_eq!(
                delay_after(count, &delays),
                Some(Duration::from_secs(seconds)),
                "{count}"
            );
        }
        for count in [0, 5, 6, 100] {
            assert_eq!(delay_after(count, &delays), None, "{count}");
        }
    }

    /// The delays are written out where a reader looks (the help, the delivered documents, the upgrade note), so a change of `RETRY_DELAYS` that leaves one of them behind fails here.
    #[test]
    fn the_texts_that_name_the_delays_name_the_ones_the_hook_uses() {
        let minutes: Vec<u64> = RETRY_DELAYS.iter().map(|delay| delay.as_secs() / 60).collect();
        let japanese = |minutes: &[u64]| {
            minutes
                .iter()
                .map(|&m| {
                    if m.is_multiple_of(60) {
                        format!("{} 時間", m / 60)
                    } else {
                        format!("{m} 分")
                    }
                })
                .collect::<Vec<_>>()
                .join("・")
        };
        let english = |minutes: &[u64]| {
            let words: Vec<String> = minutes.iter().map(u64::to_string).collect();
            let (last, rest) = words.split_last().expect("delays");
            format!("{} and {last} minutes", rest.join(", "))
        };
        let japanese_texts = [
            include_str!("../mod.rs"),
            include_str!("../../../../../src/agents_harness/docs/multi-agent.md"),
        ];
        let english_texts = [
            include_str!("../../../../../src/agents_harness/locales/en/help.toml"),
            include_str!("../../../../../src/agents_harness/locales/en/docs/multi-agent.md"),
        ];
        for text in japanese_texts {
            assert!(text.contains(&japanese(&minutes)), "{}", japanese(&minutes));
        }
        for text in english_texts {
            assert!(text.contains(&english(&minutes)), "{}", english(&minutes));
        }
        // Failing: other delays are in none of them.
        let other = [2, 5, 15, 60];
        assert!(japanese_texts.iter().all(|text| !text.contains(&japanese(&other))));
        assert!(english_texts.iter().all(|text| !text.contains(&english(&other))));
    }

    #[test]
    fn a_running_turn_and_an_open_question_put_the_wake_off_and_nothing_else_does() {
        for status in [Status::Busy, Status::Waiting] {
            assert!(puts_off(Some(&status)), "{status}");
        }
        for status in [
            Status::Idle,
            Status::Shell,
            Status::Unreadable,
            Status::Other("x".into()),
        ] {
            assert!(!puts_off(Some(&status)), "{status}");
        }
        assert!(!puts_off(None));
    }
}
