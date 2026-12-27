//! Reading the quota from outside: the credentials on disk, the usage endpoint, one round trip through the Codex app server, and the two cache files.
//!
//! Which of these to ask, how long a figure stays fresh, how long to back off, and what to say when it fails belong to `cards`; the conversation itself is in
//! `watch::core::quota` and is pure.

pub mod cards;
pub mod files;
pub mod sources;
