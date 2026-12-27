//! The environment a server or command started by `watch` runs in, as `watch` shows it: the one mise resolves (`crate::mise_env`), with what it says turned into events on the screen.
//!
//! The resolution is not the dashboard's: `phases` starts its commands in the same environment, so it lives at the crate root. This file is only the turn from a line and its level into
//! an event (a warning is `Mark::Warn` with the warning tone; a step is `Mark::Step` with none). The message ids keep the prefix `watch.mise_env.`.

use std::path::Path;
use std::process::Command;

use crate::mise_env::{self, Level};
use crate::watch::core::types::event::{Mark, Tone};
use crate::watch::io::stream_command::Emit;

/// `crate::mise_env::apply`, saying what it did through `emit`.
pub fn apply(command: &mut Command, cwd: &Path, emit: &Emit) {
    mise_env::apply(command, cwd, &|level, text| {
        let (mark, tone) = shown_as(level);
        emit(mark, text, tone);
    });
}

/// The mark and the tone a line of each level is shown with: a warning is `Mark::Warn` with the warning tone, a step is `Mark::Step` with none.
fn shown_as(level: Level) -> (Mark, Option<Tone>) {
    match level {
        Level::Warn => (Mark::Warn, Some(Tone::Warn)),
        Level::Step => (Mark::Step, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::process::test_exec::write_exec;
    use crate::tempdir::TempDir;
    use std::sync::{Arc, Mutex};

    type Seen = Arc<Mutex<Vec<(Mark, Option<Tone>)>>>;

    #[test]
    fn a_warning_is_a_warn_event_with_the_warning_tone_and_a_step_is_a_step_event_with_no_tone() {
        // The two arms, pinned apart: swapping them fails one of the two.
        assert_eq!(shown_as(Level::Warn), (Mark::Warn, Some(Tone::Warn)));
        assert_eq!(shown_as(Level::Step), (Mark::Step, None));
    }

    #[test]
    fn what_mise_says_reaches_the_outlet_with_the_mark_and_the_tone_of_its_level() {
        // Passing example: a mise that fails is said once, as a warning with its tone, through `apply` and the outlet.
        let dir = TempDir::new("watch-mise-adapter-").expect("tempdir");
        let failing = dir.path.join("failing-mise");
        write_exec(&failing, "#!/bin/sh\necho 'mise ERROR boom' >&2\nexit 1\n");
        let seen: Seen = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        let emit: Emit = Arc::new(move |mark, _text, tone| sink.lock().unwrap().push((mark, tone)));
        crate::mise_env::with_mise(&failing, || apply(&mut Command::new("true"), &dir.path, &emit));
        assert_eq!(*seen.lock().unwrap(), [(Mark::Warn, Some(Tone::Warn))]);
    }
}
