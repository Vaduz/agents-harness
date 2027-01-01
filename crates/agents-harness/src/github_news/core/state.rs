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
    /// The ids read and when each was made, the oldest first.
    pub seen: Vec<(u64, String)>,
    /// The newest time of an id that was dropped from `seen`: nothing made up to it is new.
    pub dropped: String,
}

impl Cursor {
    /// Whether `item` has not been read before. An edit of an old one is not new.
    pub fn is_new(&self, item: &Item) -> bool {
        item.created >= self.floor && item.created > self.dropped && !self.knows(item.id)
    }

    fn knows(&self, id: u64) -> bool {
        self.seen.iter().any(|(seen, _)| *seen == id)
    }

    pub fn see(&mut self, item: &Item) {
        if !self.knows(item.id) && item.created > self.dropped {
            let at = self.seen.partition_point(|(_, created)| *created <= item.created);
            self.seen.insert(at, (item.id, item.created.clone()));
        }
        if item.updated > self.watermark {
            self.watermark.clone_from(&item.updated);
        }
        let over = self.seen.len().saturating_sub(SEEN);
        if let Some((_, created)) = self.seen.drain(..over).next_back() {
            self.dropped = created;
        }
    }

    fn to_json(&self) -> Value {
        json!({"etag": self.etag, "floor": self.floor, "watermark": self.watermark, "seen": self.seen, "dropped": self.dropped})
    }

    fn of(value: &Value) -> Cursor {
        let text = |key: &str| value[key].as_str().unwrap_or("").to_string();
        Cursor {
            etag: value["etag"].as_str().map(str::to_string),
            floor: text("floor"),
            watermark: text("watermark"),
            seen: value["seen"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|one| Some((one[0].as_u64()?, one[1].as_str()?.to_string())))
                .collect(),
            dropped: text("dropped"),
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
    use crate::github_news::core::item::Source;

    #[test]
    fn an_old_comment_that_is_edited_after_its_id_was_dropped_is_not_new() {
        let item = |id: u64| Item {
            source: Source::Comments,
            id,
            number: 1,
            pull: false,
            association: "NONE",
            login: String::new(),
            body: String::new(),
            created: format!("2027-01-01T{:02}:{:02}:{:02}Z", id / 3600, id / 60 % 60, id % 60),
            updated: String::new(),
            only_commented: false,
        };
        let mut cursor = Cursor::default();
        for id in 1..=SEEN as u64 + 1 {
            cursor.see(&item(id));
        }
        assert_eq!(cursor.seen.len(), SEEN);
        // Failing: the dropped one, read again with a new time of change. Passing: one made after it.
        assert!(!cursor.is_new(&item(1)));
        assert!(cursor.is_new(&item(SEEN as u64 + 2)));
    }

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
            seen: vec![(7, "2027-01-01T00:00:00Z".into())],
            dropped: "2026-12-31T00:00:00Z".into(),
        };
        assert_eq!(State::of(&state.to_json()), Some(state));
        assert_eq!(State::of("{"), None);
        assert_eq!(State::of("{}"), None);
    }
}
