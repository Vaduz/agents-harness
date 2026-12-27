//! The H group of doctor: items that start a host agent (Claude Code, Codex) and call AI, to see what only the host shows. They run
//! only with `--with-ai` (→ src/agents_harness/docs/checks.md#ホストを動かして確認する項目は---with-ai-を付けたときだけ回す).

mod claude;
pub mod h01;
pub mod h02;
pub mod h03;
pub mod h04;
pub mod host;
