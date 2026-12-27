//! The events the watch records (`events/<YYYY>-<MM>.jsonl`): what each session did and how the quota moved, as fields, for `harness stats` to total up later (→ docs/decisions/events.md#watch-は構造を持つイベントの記録を-clone-の外に月ごとのファイルで書く).

pub mod core;
pub mod io;
