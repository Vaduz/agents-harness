//! The decisions of `harness schedule`, with no clock, disk or session in them: what a request is, when its rounds fall, what the log says, and what is due.

pub mod plan;
pub mod record;
pub mod slots;
pub mod spec;
pub mod state;
pub mod text;
pub mod zone;
