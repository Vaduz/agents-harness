//! The table of subcommands, version, unimplemented subcommands, SIGPIPE, and the decision table of the bundled files
//! (→ docs/decisions/architecture.md#同梱は追跡ファイルだけを-buildrs-で写す). Failing and passing examples are kept in pairs
//! (→ src/agents_harness/docs/checks.md#判定表は落ちる例と落ちない例を対で持つ).
//!
//! The cases are in the files under tests/cli/, one for each target: `version`, `--help` and the table of subcommands, and
//! `__bundled`. Cargo builds the test executable `cli` from this file alone.

mod common;

#[path = "cli"]
mod cases {
    mod bundled;
    mod help;
    mod version;
}
