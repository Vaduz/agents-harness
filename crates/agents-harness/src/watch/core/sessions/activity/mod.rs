//! The activity bar of a session: how the timestamps of a conversation record turn into one value per tick of the bar.
//!
//! Both CLIs write a conversation record, one JSON object per line with a `timestamp`. These files are only the arithmetic and the reading of one line. Reading the file (the part
//! that remembers how far it has read) is in the sessions module of the io layer.
//!
//! - `ticks`: the ticks of the bar, and the time a record shows the session worked.
//! - `record`: what one line of a record says, and what the lines have said so far.
//! - `members`: the slicing of a JSON line that `record` reads it with. It is private to this module.

mod members;
pub mod record;
pub mod ticks;
