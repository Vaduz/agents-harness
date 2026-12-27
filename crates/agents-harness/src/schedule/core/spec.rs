//! A request as the settings write it (`[[schedule.items]]`), checked: its name, when it falls, and the text to deliver (→ docs/decisions/schedule.md#時刻の書き方は毎日の時刻と曜日と-n-時間ごとの-2-形だけにする).
//!
//! No cron expression is read: a request is a time of day (with the days it applies to), or every N hours counted from 00:00 of the local day. A request that is not valid is reported by its name and is not delivered; the valid
//! ones next to it stay. The hash of the definition is what an approval names, so a change of any key (the text included) is a request the owner has not approved.

use crate::message::core::body::check_body;
use crate::msg;

/// The longest a name is.
pub const NAME_MAX: usize = 32;

/// The most bytes the text of a request has. A long procedure belongs in a document that the request points at.
pub const MESSAGE_MAX: usize = 4096;

/// The hours that `every_hours` may name: divisors of 24, so that a round is a clock time and needs no record of where it started.
pub const EVERY_HOURS: [u32; 7] = [1, 2, 3, 4, 6, 8, 12];

/// The days of the week, Monday first, as written.
pub const DAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

/// When a request falls.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum When {
    /// A time of day (minutes after 00:00) on the days in `days` (bit 0 is Monday; all seven when `days` was not written).
    At { minute: u32, days: u8 },
    /// Every `hours` hours from 00:00 of the local day.
    Every { hours: u32 },
}

/// One valid request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub name: String,
    pub when: When,
    pub message: String,
}

/// What the settings say: the valid requests, how late one may still be delivered, and the problems (each starts with the name or the position of the request).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Settings {
    pub items: Vec<Item>,
    pub late_hours: u32,
    pub problems: Vec<String>,
}

/// The default of `late_hours`, as `config::defaults` has it.
fn default_late_hours() -> u32 {
    u32::try_from(crate::config::defaults::int("schedule", "LATE_HOURS")).unwrap_or(12)
}

/// `HH:MM` as minutes after 00:00. None for anything else (a single digit, 24:00, seconds).
fn parse_time(text: &str) -> Option<u32> {
    let bytes = text.as_bytes();
    if bytes.len() != 5 || bytes[2] != b':' {
        return None;
    }
    let part = |range: std::ops::Range<usize>| -> Option<u32> {
        let digits = &text[range];
        digits
            .bytes()
            .all(|byte| byte.is_ascii_digit())
            .then(|| digits.parse().ok())
            .flatten()
    };
    let (hour, minute) = (part(0..2)?, part(3..5)?);
    (hour < 24 && minute < 60).then_some(hour * 60 + minute)
}

fn name_problem(name: &str) -> Option<String> {
    let fine = !name.is_empty()
        && name.chars().count() <= NAME_MAX
        && name
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || matches!(ch, '_' | '-'));
    (!fine).then(|| {
        msg!(
            "schedule.name_form",
            "name は英小文字・数字・_・- を {max} 文字までで書く: {name}",
            max = NAME_MAX,
            name = name
        )
    })
}

fn days_of(row: &toml::Table) -> Result<u8, String> {
    let Some(value) = row.get("days") else {
        return Ok(0b0111_1111);
    };
    let wrong = || {
        msg!(
            "schedule.days_form",
            "days は {days} のどれかの並びで書く",
            days = DAYS.join(&msg!("schedule.list_separator", "・"))
        )
    };
    let listed = value.as_array().ok_or_else(wrong)?;
    let mut mask = 0u8;
    for day in listed {
        let index = day
            .as_str()
            .and_then(|text| DAYS.iter().position(|known| *known == text))
            .ok_or_else(wrong)?;
        mask |= 1 << index;
    }
    if mask == 0 { Err(wrong()) } else { Ok(mask) }
}

fn when_of(row: &toml::Table) -> Result<When, String> {
    match (row.get("at"), row.get("every_hours")) {
        (Some(at), None) => {
            let minute = at
                .as_str()
                .and_then(parse_time)
                .ok_or_else(|| msg!("schedule.at_form", "at は 24 時間制の \"HH:MM\"（例 \"09:00\"）で書く"))?;
            Ok(When::At {
                minute,
                days: days_of(row)?,
            })
        }
        (None, Some(every)) => {
            let hours = every
                .as_integer()
                .and_then(|hours| u32::try_from(hours).ok())
                .filter(|hours| EVERY_HOURS.contains(hours))
                .ok_or_else(|| {
                    msg!(
                        "schedule.every_form",
                        "every_hours は {hours} のどれかで書く",
                        hours = EVERY_HOURS
                            .map(|hours| hours.to_string())
                            .join(&msg!("schedule.list_separator", "・"))
                    )
                })?;
            if row.contains_key("days") {
                return Err(msg!(
                    "schedule.every_days",
                    "every_hours には days を書けない（毎日、0 時から数える）"
                ));
            }
            Ok(When::Every { hours })
        }
        _ => Err(msg!(
            "schedule.when_one",
            "at と every_hours は、どちらか 1 つだけを書く"
        )),
    }
}

fn message_of(row: &toml::Table) -> Result<String, String> {
    let text = row
        .get("message")
        .and_then(|value| value.as_str())
        .ok_or_else(|| msg!("schedule.message_missing", "message（届ける文）を文字列で書く"))?;
    check_body(text, MESSAGE_MAX).map_err(|why| msg!("schedule.message_bad", "message: {why}", why = why))?;
    Ok(text.to_string())
}

fn item_of(row: &toml::Table) -> Result<Item, String> {
    let name = row
        .get("name")
        .and_then(|value| value.as_str())
        .ok_or_else(|| msg!("schedule.name_missing", "name を文字列で書く"))?;
    if let Some(why) = name_problem(name) {
        return Err(why);
    }
    Ok(Item {
        name: name.to_string(),
        when: when_of(row)?,
        message: message_of(row)?,
    })
}

/// The requests of a `[schedule]` table as written. Every problem is reported; a request with a problem is left out.
pub fn parse(section: &toml::Table) -> Settings {
    let mut out = Settings {
        late_hours: default_late_hours(),
        ..Settings::default()
    };
    match section.get("late_hours") {
        None => {}
        Some(value) => match value.as_integer().and_then(|hours| u32::try_from(hours).ok()) {
            Some(hours) => out.late_hours = hours,
            None => out
                .problems
                .push(msg!("schedule.late_hours_form", "late_hours は 0 以上の整数で書く")),
        },
    }
    let rows = match section.get("items") {
        None => return out,
        Some(toml::Value::Array(rows)) => rows,
        Some(_) => {
            out.problems.push(msg!(
                "schedule.items_form",
                "items は [[schedule.items]] の表の並びで書く"
            ));
            return out;
        }
    };
    for (index, value) in rows.iter().enumerate() {
        let position = msg!("schedule.position", "items[{number}]", number = index + 1);
        let Some(row) = value.as_table() else {
            out.problems
                .push(format!("{position}: {}", msg!("schedule.row_form", "表で書く")));
            continue;
        };
        match item_of(row) {
            Ok(item) if out.items.iter().any(|seen| seen.name == item.name) => out.problems.push(format!(
                "{}: {}",
                item.name,
                msg!("schedule.name_twice", "name が重なっている")
            )),
            Ok(item) => out.items.push(item),
            Err(why) => {
                let head = row
                    .get("name")
                    .and_then(|value| value.as_str())
                    .filter(|name| !name.is_empty())
                    .map_or(position, str::to_string);
                out.problems.push(format!("{head}: {why}"));
            }
        }
    }
    out
}

/// The text a definition is named by, whose hash an approval records: every key, in a fixed order.
fn canonical(item: &Item) -> String {
    let when = match &item.when {
        When::At { minute, days } => format!("at={minute};days={days}"),
        When::Every { hours } => format!("every={hours}"),
    };
    format!("{}\n{when}\n{}", item.name, item.message)
}

/// The hash of the definition of `item` (the first 16 hex digits of its sha256).
pub fn hash(item: &Item) -> String {
    crate::sha256::hex(canonical(item).as_bytes())[..16].to_string()
}

/// How `item` reads when it falls, for the lists: `daily 09:00`, `mon,fri 09:00` and `every 6 h`, in the settings' own words.
pub fn describe(when: &When) -> String {
    match when {
        When::At { minute, days } => {
            let clock = format!("{:02}:{:02}", minute / 60, minute % 60);
            if *days == 0b0111_1111 {
                msg!("schedule.describe_daily", "毎日 {clock}", clock = clock)
            } else {
                let listed: Vec<&str> = (0..7)
                    .filter(|bit| days & (1 << bit) != 0)
                    .map(|bit| DAYS[bit])
                    .collect();
                format!("{} {clock}", listed.join(","))
            }
        }
        When::Every { hours } => msg!("schedule.describe_every", "{hours} 時間ごと", hours = hours),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(text: &str) -> toml::Table {
        text.parse().unwrap()
    }

    #[test]
    fn a_valid_request_is_read_and_each_wrong_one_is_reported_by_name_and_left_out() {
        let section = table(
            "late_hours = 3\n\
             [[items]]\nname = \"daily-check\"\nat = \"09:00\"\nmessage = \"点検する\"\n\
             [[items]]\nname = \"sprint\"\nat = \"18:30\"\ndays = [\"mon\", \"fri\"]\nmessage = \"x\"\n\
             [[items]]\nname = \"hourly\"\nevery_hours = 6\nmessage = \"y\"\n\
             [[items]]\nname = \"bad-time\"\nat = \"9:00\"\nmessage = \"z\"\n\
             [[items]]\nname = \"bad-every\"\nevery_hours = 5\nmessage = \"z\"\n\
             [[items]]\nname = \"both\"\nat = \"09:00\"\nevery_hours = 6\nmessage = \"z\"\n\
             [[items]]\nname = \"Upper\"\nat = \"09:00\"\nmessage = \"z\"\n\
             [[items]]\nname = \"no-text\"\nat = \"09:00\"\n\
             [[items]]\nname = \"daily-check\"\nat = \"10:00\"\nmessage = \"重なり\"\n",
        );
        let settings = parse(&section);
        // Passing: three valid requests are kept, in order. Failing: each of the other six is a problem that starts with its name, and none of them is kept.
        assert_eq!(
            settings.items.iter().map(|item| item.name.as_str()).collect::<Vec<_>>(),
            ["daily-check", "sprint", "hourly"]
        );
        assert_eq!(settings.late_hours, 3);
        let heads: Vec<&str> = settings
            .problems
            .iter()
            .map(|text| text.split(':').next().unwrap())
            .collect();
        assert_eq!(
            heads,
            ["bad-time", "bad-every", "both", "Upper", "no-text", "daily-check"]
        );
    }

    #[test]
    fn the_times_the_days_and_the_text_are_held_to_their_forms() {
        // (at, accepted) — Passing: 00:00, 09:05, 23:59. Failing: 24:00, 09:60, a single digit, seconds, a space.
        for (text, accepted) in [
            ("00:00", true),
            ("09:05", true),
            ("23:59", true),
            ("24:00", false),
            ("09:60", false),
            ("9:00", false),
            ("09:00:00", false),
            ("09: 0", false),
        ] {
            assert_eq!(parse_time(text).is_some(), accepted, "{text}");
        }
        let row = |extra: &str| table(&format!("name = \"a\"\nat = \"09:00\"\nmessage = \"m\"\n{extra}"));
        assert!(item_of(&row("days = [\"sun\"]")).is_ok());
        assert!(item_of(&row("days = [\"funday\"]")).is_err());
        assert!(item_of(&row("days = []")).is_err());
        let long = "x".repeat(MESSAGE_MAX + 1);
        assert!(item_of(&table(&format!("name = \"a\"\nat = \"09:00\"\nmessage = \"{long}\""))).is_err());
        assert!(item_of(&table("name = \"a\"\nat = \"09:00\"\nmessage = \"a\\u001b[31m\"")).is_err());
    }

    #[test]
    fn no_item_is_no_request_and_a_changed_key_changes_the_hash() {
        assert!(parse(&table("")).items.is_empty());
        assert_eq!(parse(&table("")).late_hours, 12);
        let one = item_of(&table("name = \"a\"\nat = \"09:00\"\nmessage = \"m\"")).unwrap();
        let text = item_of(&table("name = \"a\"\nat = \"09:00\"\nmessage = \"m2\"")).unwrap();
        let time = item_of(&table("name = \"a\"\nat = \"09:01\"\nmessage = \"m\"")).unwrap();
        assert_eq!(hash(&one), hash(&one.clone()));
        assert_ne!(hash(&one), hash(&text));
        assert_ne!(hash(&one), hash(&time));
    }
}
