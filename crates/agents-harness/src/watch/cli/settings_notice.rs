//! What of the settings `harness watch` does not use: the file that cannot be read, and the entries that were left out. Said once, at the first reading.

use std::time::Duration;

use crate::clock::now_ms;
use crate::msg;
use crate::watch::core::section::{Section, Update};
use crate::watch::core::types::event::{Mark, WatchEvent};
use crate::watch::io::reader::ReaderSpec;

/// The updates of the one reading: a warning event for each line, and for the unreadable file the fixed row too (an event is pushed out of the pane by
/// later ones, and the watch runs on the defaults until it ends).
fn updates(unreadable: Option<String>, dropped: Vec<String>, at_ms: i64) -> Vec<Update> {
    let unreadable = unreadable.map(|line| {
        msg!(
            "watch.settings.until_restart",
            "{line}ファイルを直して harness watch を起動し直すまで、この状態が続く。",
            line = line
        )
    });
    let row = unreadable
        .clone()
        .map(|line| Update::Section(Section::SettingsFile(line)));
    let events = unreadable.into_iter().chain(dropped).map(|text| {
        Update::Event(WatchEvent {
            at_ms,
            mark: Mark::Warn,
            text,
            tone: None,
        })
    });
    row.into_iter().chain(events).collect()
}

/// The reader, or None when there is nothing to say.
pub fn reader(unreadable: Option<String>, dropped: Vec<String>) -> Option<ReaderSpec> {
    if unreadable.is_none() && dropped.is_empty() {
        return None;
    }
    let mut said = false;
    Some(ReaderSpec {
        name: "settings",
        // Nothing is left to read after the first time.
        interval: Duration::from_secs(3600),
        read: Box::new(move || {
            if std::mem::replace(&mut said, true) {
                Vec::new()
            } else {
                updates(unreadable.clone(), dropped.clone(), now_ms())
            }
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(updates: &[Update]) -> Vec<(&'static str, String)> {
        updates
            .iter()
            .filter_map(|update| match update {
                Update::Section(Section::SettingsFile(line)) => Some(("row", line.clone())),
                Update::Event(event) if event.mark == Mark::Warn => Some(("event", event.text.clone())),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn an_unreadable_file_gets_a_row_and_an_event_and_a_dropped_entry_only_an_event() {
        let of = |unreadable: Option<&str>, dropped: &[&str]| {
            words(&updates(
                unreadable.map(str::to_string),
                dropped.iter().map(ToString::to_string).collect(),
                0,
            ))
        };
        // The row and the event hold the reason and what ends it.
        let found = of(Some("broken"), &[]);
        assert_eq!(
            found.iter().map(|(kind, _)| *kind).collect::<Vec<_>>(),
            ["row", "event"]
        );
        assert!(
            found
                .iter()
                .all(|(_, text)| text.starts_with("broken") && text.contains("harness watch")),
            "{found:?}"
        );
        assert_eq!(
            of(None, &["one", "two"]),
            [("event", "one".to_string()), ("event", "two".to_string())]
        );
    }

    #[test]
    fn there_is_a_reader_only_when_there_is_something_to_say_and_it_says_it_once() {
        // Failing example: a settings file that is read and has no wrong entry.
        assert!(reader(None, Vec::new()).is_none());
        let mut spec = reader(None, vec!["one".to_string()]).unwrap();
        assert_eq!((spec.read)().len(), 1);
        assert!((spec.read)().is_empty());
    }
}
