//! Whether the readers of the harness can still read the files the hosts (Claude Code and Codex) write (→ docs/decisions/doctor.md#t18-はホストの記録の形を読めなくなったことを注つきの-pass-で知らせる).
//!
//! The hosts' forms are not published, and a host changes them in a new version. A reader that meets a form it does not know skips the line and goes on, so a feature goes missing without a word. This looks at the real
//! files the hosts wrote last, with the readers themselves, and counts what the readers did not take. It reads only, starts no host, and puts no text of a conversation in what it returns: only numbers and the names of the kinds of lines.

pub mod core;
pub mod io;
