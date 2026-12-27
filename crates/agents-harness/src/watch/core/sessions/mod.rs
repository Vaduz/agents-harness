//! The pure side of the agent sessions: how the records of the two CLIs become rows. The reading of files and processes is in the sessions module of the io layer.

pub mod activity;
pub mod auto_restart;
pub mod claude;
pub mod codex;
pub mod codex_terminals;
pub mod resources;
pub mod unrecorded;
