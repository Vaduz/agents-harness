//! The verbs of `harness records`.

pub mod args;
pub mod list;
pub mod move_verbs;
mod notes;

use crate::clone_place::{Here, here};
use crate::message::io::dirs::{self, Dirs};
use crate::msg;
use crate::records::io::view::{View, view};
use crate::worker_clone::Place;

/// The reason printed for a stop, with the command's name.
fn stop(reason: &str) -> i32 {
    eprintln!("records: {reason}");
    1
}

/// The state directory, where the command was typed, and what the clone finds under its key. Every verb is the Organizer's.
fn setup() -> Result<(Dirs, Here, View), String> {
    let dirs = dirs::current()?;
    let here = here();
    if here.place != Place::Organizer {
        return Err(msg!(
            "records.not_organizer",
            "harness records は Organizer の clone で実行する。ここは {clone}",
            clone = here.name
        ));
    }
    let view = view(&dirs, &here.organizer_root);
    Ok((dirs, here, view))
}
