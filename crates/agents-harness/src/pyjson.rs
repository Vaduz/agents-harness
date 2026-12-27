//! A JSON writer that writes the same strings as Python's `json.dump` (used for hook standard output, doctor's `--json`, the check's `--json`, and
//! sync's `.claude/settings.json`), and a reader (`loads`) that returns the same values as `json.loads` with the same error messages and positions (used for the check's
//! wiring stage `loads_kind` and sync's wiring). JSON reading and writing are placed in this one place (sync's reading and writing were also consolidated here →
//! docs/decisions/architecture.md#json-の読み書きは-pyjson-の-1-か所に持つ).
//!
//! For output that must match Python's `json.dump` byte for byte, it holds a value that orders keys in insertion order (`Json`) and the `json.dump` way of writing. serde_json's
//! Map sorts keys (this crate does not use preserve_order. The output of the hidden subcommands depends on that order), so
//! it is written here to keep the order.
//!
//! This file holds only this explanation. The rest is in the children, one per meaning space, and a caller names a child directly: `value` (the value that
//! keeps order and how it is handled), `dump` (the writer), `load` (the reader), and `serde_value` (reading into serde_json values, and the conversions with them).

pub mod dump;
pub mod error;
pub mod load;
pub mod serde_value;
pub mod value;
