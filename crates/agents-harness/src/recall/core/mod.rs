//! The pure part of the kept conversations: the items, what a line of the host's record gives, what to read next, and what a search asks for (→ docs/decisions/recall.md#発言の保管は-clone-の外にセッションごとの追記だけのファイルで持つ).

pub mod codex;
pub mod extract;
pub mod find;
pub mod item;
pub mod plan;
pub mod scope;
