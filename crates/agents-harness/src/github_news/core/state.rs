//! What is remembered about one repository between two reads, and by another watch of the machine.

use serde_json::{Value, json};

use super::item::Item;

/// How many ids of a list are remembered.
const SEEN: usize = 2000;

/// How far one list has been read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cursor {
    pub etag: Option<String>,
    /// What was made before this is never told: it was there at the first read.
    pub floor: String,
    /// The newest change that has been read.
    pub watermark: String,
    /// The ids read, the oldest first.
    pub seen: Vec<u64>,
}

impl Cursor {
    /// Whether `item` has not been read before. An edit of an old one is not new.
    pub fn is_new(&self, item: &Item) -> bool {
        item.created >= self.floor && !self.seen.contains(&item.id)
    }

    pub fn see(&mut self, item: &Item) {
        if !self.seen.contains(&item.id) {
            self.seen.push(item.id);
        }
        if item.updated > self.watermark {
            self.watermark.clone_from(&item.updated);
        }
        let over = self.seen.len().saturating_sub(SEEN);
        self.seen.drain(..over);
    }

    fn to_json(&self) -> Value {
        json!({"etag": self.etag, "floor": self.floor, "watermark": self.watermark, "seen": self.seen})
    }

    fn of(value: &Value) -> Cursor {
        let text = |key: &str| value[key].as_str().unwrap_or("").to_string();
        Cursor {
            etag: value["etag"].as_str().map(str::to_string),
            floor: text("floor"),
            watermark: text("watermark"),
            seen: numbers(&value["seen"]),
        }
    }
}

fn numbers<T: TryFrom<i64>>(value: &Value) -> Vec<T> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|one| T::try_from(one.as_i64()?).ok())
        .collect()
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    /// Whether the repository has been read once.
    pub read: bool,
    pub comments: Cursor,
    pub lines: Cursor,
    /// The list of pull requests, which leads to their reviews.
    pub pulls: Cursor,
    pub reviews: Cursor,
    /// Not before this time is GitHub asked again, by any watch.
    pub next_ms: i64,
    /// Reads that failed one after another.
    pub failures: u32,
    /// When the messages that were only about people without a relation went, in the last hour.
    pub strangers_told_ms: Vec<i64>,
    /// The lines that wait for such a message.
    pub held: Vec<String>,
    /// How many more wait without a line of their own.
    pub held_more: u64,
}

impl State {
    pub fn to_json(&self) -> String {
        json!({
            "read": self.read,
            "comments": self.comments.to_json(),
            "lines": self.lines.to_json(),
            "pulls": self.pulls.to_json(),
            "reviews": self.reviews.to_json(),
            "next_ms": self.next_ms,
            "failures": self.failures,
            "strangers_told_ms": self.strangers_told_ms,
            "held": self.held,
            "held_more": self.held_more,
        })
        .to_string()
    }

    /// The state a file holds. None for one that cannot be read, which is taken as a first read: nothing old is told.
    pub fn of(text: &str) -> Option<State> {
        let value: Value = serde_json::from_str(text).ok()?;
        Some(State {
            read: value["read"].as_bool()?,
            comments: Cursor::of(&value["comments"]),
            lines: Cursor::of(&value["lines"]),
            pulls: Cursor::of(&value["pulls"]),
            reviews: Cursor::of(&value["reviews"]),
            next_ms: value["next_ms"].as_i64().unwrap_or(0),
            failures: value["failures"]
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .unwrap_or(0),
            strangers_told_ms: numbers(&value["strangers_told_ms"]),
            held: value["held"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|line| line.as_str().map(str::to_string))
                .collect(),
            held_more: value["held_more"].as_u64().unwrap_or(0),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_state_is_read_back_as_it_was_written_and_a_broken_file_is_no_state() {
        let mut state = State {
            read: true,
            next_ms: 5,
            failures: 2,
            strangers_told_ms: vec![1, 2],
            held: vec!["a".into()],
            held_more: 3,
            ..State::default()
        };
        state.comments = Cursor {
            etag: Some("W/\"x\"".into()),
            floor: "2027-01-01T00:00:00Z".into(),
            watermark: "2027-01-02T00:00:00Z".into(),
            seen: vec![7, 8],
        };
        assert_eq!(State::of(&state.to_json()), Some(state));
        assert_eq!(State::of("{"), None);
        assert_eq!(State::of("{}"), None);
    }
}
