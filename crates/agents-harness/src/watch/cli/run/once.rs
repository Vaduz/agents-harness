//! `harness watch --once`: one panel, printed, with nothing else done.

use crate::clock::{now_ms, utc_offset_minutes};
use crate::watch::cli::args::Options;
use crate::watch::cli::readers;
use crate::watch::core::section::Update;
use crate::watch::core::term::Paint;
use crate::watch::core::types::panel::WatchPanel;
use crate::watch::core::view::layout::watch_layout;
use crate::watch::core::view::panel::render_watch_panel;
use crate::watch::core::view::{Canvas, Clock, WatchView};
use crate::watch::io::reader::ReaderSpec;
use crate::watch::io::terminal;

/// The panel of a single run: every reader in `specs` is called once, in order and on this thread, and what it returned is applied to an empty
/// panel. Events a reader returned are added in memory only.
pub(super) fn once_panel(specs: Vec<ReaderSpec>, now_ms: i64, self_version: Option<String>) -> WatchPanel {
    let mut panel = WatchPanel::empty(now_ms, now_ms, self_version);
    for mut spec in specs {
        for update in (spec.read)() {
            match update {
                Update::Section(section) => panel.apply(section),
                Update::Event(event) => panel.push_event(event),
                Update::Tick | Update::Key(_) | Update::Done(_) => {}
            }
        }
    }
    panel
}

/// `--once`: one panel, printed, with nothing else done. The readers only observe, so nothing is sent, started, pulled, or written (`watch.jsonl` is not
/// even opened, because reading it at startup cuts it). On a terminal the panel is drawn with colour; off one it is plain, and `--json` prints the data.
pub(super) fn once(options: &Options, self_version: Option<String>) -> i32 {
    // The quota reader talks to `codex app-server` over pipes; a codex that ends before it is written to must come back as an error the reader reports, not as
    // SIGPIPE ending the run without a panel (`main` leaves SIGPIPE at the default).
    terminal::ignore_broken_pipe();
    let now = now_ms();
    let panel = once_panel(readers::all(options), now, self_version);
    if options.json {
        let text = serde_json::to_string_pretty(&panel.to_json()).unwrap_or_default();
        terminal::stream_lines(&[text]);
    } else {
        let size = terminal::size();
        let layout = watch_layout(
            size.map(|(columns, _)| columns),
            size.map(|(_, rows)| rows),
            options.log_lines,
            options.access_lines,
        );
        let rows = render_watch_panel(
            &panel,
            Canvas::new(
                Paint::new(terminal::is_tty(libc::STDOUT_FILENO)),
                &layout,
                Clock::new(utc_offset_minutes(now)),
            ),
            &WatchView::default(),
        );
        terminal::stream_lines(&rows);
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch::cli::args;
    use crate::watch::core::section::{ActionDone, Section};
    use crate::watch::core::types::event::{Mark, WatchEvent};
    use std::time::Duration;

    fn spec(name: &'static str, updates: Vec<Update>) -> ReaderSpec {
        ReaderSpec {
            name,
            interval: Duration::from_secs(60),
            read: Box::new(move || updates.clone()),
        }
    }

    #[test]
    fn once_runs_every_reader_once_and_applies_what_it_returned() {
        let note = WatchEvent {
            at_ms: 1,
            mark: Mark::Info,
            text: "read".to_string(),
            tone: None,
        };
        let panel = once_panel(
            vec![
                spec(
                    "sessions",
                    vec![Update::Section(Section::Sessions(Vec::new())), Update::Event(note)],
                ),
                spec("tools", vec![Update::Section(Section::Tools(Vec::new())), Update::Tick]),
            ],
            9,
            None,
        );
        // Passing example: what each reader returned is in the panel. Failing example: a section nobody read stays unread (null, not []).
        assert_eq!(panel.sessions, Some(Vec::new()));
        assert_eq!(panel.events.len(), 1);
        assert!(panel.ssh.is_none() && panel.versions.is_empty());
        assert_eq!(panel.now_ms, 9);
        // The end of a verb is not a reader's: it is ignored here.
        let ignored = once_panel(
            vec![spec(
                "x",
                vec![Update::Done(ActionDone {
                    target: "tool:claude".to_string(),
                    verb: "update".to_string(),
                    ok: true,
                    elapsed_ms: 1,
                })],
            )],
            9,
            None,
        );
        assert!(ignored.events.is_empty());
    }

    #[test]
    fn the_list_has_the_sessions_reader_and_an_empty_list_reads_nothing() {
        let options = args::parse(&["--once".to_string(), "--json".to_string()]).expect("the flags are read");
        assert!(readers::all(&options).iter().any(|reader| reader.name == "sessions"));
        assert_eq!(once_panel(Vec::new(), 5, None).sessions, None);
    }
}
