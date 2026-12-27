//! `harness watch` and `harness sessions`: the dashboard.
//!
//! Three layers, `core` → `io` → `cli`: `core` is pure (the data model, the log format, the keys, the rows of the screen) and is held to tables, `io` touches the world (the terminal, the disk, the network, threads), and `cli` assembles them.
//! The direction of the layers is a rule of every module that has them, kept by the test in `crates/agents-harness/src/layering.rs` (→ docs/decisions/architecture.md#module-の層の向きは全-module-の単体テストが見る).

pub mod cli;
pub mod core;
pub mod io;
