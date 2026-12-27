//! Reading the text of a log with one JSON object per line, shared by the logs of tasks, schedule and events. It takes the text and reads nothing.

use serde_json::Value;

/// The lines `from_json` reads, in the order of the text, and how many lines could not be read. An empty line is neither.
pub fn parse_lines<T>(text: &str, from_json: impl Fn(&Value) -> Option<T>) -> (Vec<T>, usize) {
    let mut read = Vec::new();
    let mut skipped = 0;
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        match serde_json::from_str::<Value>(line)
            .ok()
            .and_then(|value| from_json(&value))
        {
            Some(line) => read.push(line),
            None => skipped += 1,
        }
    }
    (read, skipped)
}
