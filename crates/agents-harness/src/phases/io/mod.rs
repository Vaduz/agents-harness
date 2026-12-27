//! The part of the phases that reads and runs things outside the process: the settings at HEAD, the sessions in a clone, a command, and the files it leaves.

pub mod log;
pub mod read;
pub mod run;
pub mod sessions;
