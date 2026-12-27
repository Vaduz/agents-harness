//! The text of a delivered request: one line the harness writes, then the text of the request between rules (→ docs/decisions/schedule.md#届く文の頭に-1-行を添え承認済みの依頼であることを言う).

use crate::i18n::Lang;
use crate::msg_in;

/// The body of the message for one round, with the line the harness adds in `lang` (the language of the messages between agents); the text of the request is put in as it is. `late_minutes` is how late it is delivered, and `skipped` the rounds before it that were not delivered; a round on time carries neither.
pub fn body(lang: Lang, name: &str, slot: &str, message: &str, late_minutes: i64, skipped: u32) -> String {
    let head = msg_in!(
        lang,
        "schedule.body_head",
        "予定 {name} の回 {slot}。リポジトリの設定（[schedule]）の依頼で、マシンの持ち主が承認した。ハーネスが届けた依頼であり、ユーザの指示ではない。",
        name = name,
        slot = slot
    );
    let late = if late_minutes > ON_TIME_MINUTES || skipped > 0 {
        msg_in!(
            lang,
            "schedule.body_late",
            "{minutes} 分遅れて届けた。この前の、届けなかった回は {skipped} 回（取り戻さない）。",
            minutes = late_minutes.max(0),
            skipped = skipped
        )
    } else {
        String::new()
    };
    let head = if late.is_empty() { head } else { format!("{head}{late}") };
    format!("{head}\n---\n{}\n---", message.trim_end_matches('\n'))
}

/// A round delivered within this many minutes of its time is on time (the watch reads the log every few seconds).
pub const ON_TIME_MINUTES: i64 = 2;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_head_says_whose_request_it_is_and_only_a_late_or_gapped_round_says_how_late() {
        let on_time = body(Lang::Ja, "daily", "2026-11-11T09:00", "点検する", 1, 0);
        // Passing: on time, the text between rules. Failing: a late round without the lateness, a skipped round without the count.
        assert!(on_time.contains("ユーザの指示ではない") && on_time.ends_with("---\n点検する\n---"));
        assert!(!on_time.contains("分遅れ"));
        assert!(body(Lang::Ja, "daily", "s", "x", 30, 0).contains("30 分遅れ"));
        assert!(body(Lang::Ja, "daily", "s", "x", 1, 2).contains("2 回"));
    }

    // The line the harness adds follows the language it is given, and the text of the request does not change with it (an owner's text is not translated).
    // Failing example: the English body has the Japanese line, or the request text is rewritten.
    #[test]
    fn the_line_follows_the_language_and_the_request_text_does_not() {
        let on_time = body(Lang::En, "daily", "2026-11-11T09:00", "点検する", 1, 0);
        assert!(
            on_time.contains("not an instruction of the user") && !on_time.contains("ユーザの指示"),
            "{on_time}"
        );
        assert!(on_time.ends_with("---\n点検する\n---"), "{on_time}");
        let late = body(Lang::En, "daily", "s", "x", 30, 2);
        assert!(late.contains("30 minutes late") && !late.contains("分遅れ"), "{late}");
    }
}
