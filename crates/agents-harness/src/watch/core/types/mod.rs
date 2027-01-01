//! The data model of the dashboard: everything one panel is drawn from. Types and their JSON form only.
//!
//! This module is **the interface that the readers (sessions, quota, tools, services, tree) and the screen share**. A reader module
//! builds one of these types, and the screen and `harness watch --once --json` only read them. Changing a field in a file under it affects all of them.
//!
//! JSON form (`to_json`): the keys are the field names in camelCase (`nowMs`, `usedPercent`, …), a value that may be absent is `null`,
//! and every key is always present, except where a section says that a key is left out (`cloudWorkers` with none recorded, and what was not read of one). Times are epoch milliseconds, and the meaning of a value does not change with the display language
//! (→ docs/decisions/i18n.md#出力の文面は-msg-に移し機械が読む値は言語で変えない). `sessions` being `null` (nobody reads them) and `[]` (read, and none found) are
//! different. `repo` is `null` while the clone group is off (the default).
//!
//! The types are split by the section they belong to. A caller names the file it needs (`types::event::Mark`); nothing here is re-exported.
//!
//! - `event`: the event log (`Mark`, `Tone`, `WatchEvent`).
//! - `quota`: the quota cards and how the quota-opening session is set up.
//! - `clone`: the clone group (what came in, the repository, the dev servers and their access logs).
//! - `session`: one live agent session.
//! - `cloud`: one Worker in a cloud session, with its task.
//! - `machine`: the external services, the ssh-agent, and the CLI versions.
//! - `panel`: every section in one value (`WatchPanel`).

/// Declares an enum whose variants each have a name in JSON (and in `watch.jsonl` for the event log), and writes `as_str`, the variant-to-name table, from the same list that
/// declares the variants. The name is written out per variant, never derived from the variant's: `no-agent` is not what a case conversion of `NoAgent` gives, and a
/// name that changes with a rename would change the JSON. It sits before the `mod` lines below because `macro_rules!` is in scope only after it is written.
macro_rules! named_enum {
    (
        $(#[$meta:meta])*
        $vis:vis enum $name:ident {
            $($(#[$variant_meta:meta])* $variant:ident => $text:literal,)+
        }
    ) => {
        $(#[$meta])*
        $vis enum $name {
            $($(#[$variant_meta])* $variant,)+
        }

        impl $name {
            pub fn as_str(self) -> &'static str {
                match self {
                    $($name::$variant => $text,)+
                }
            }
        }
    };
}

pub mod clone;
pub mod cloud;
pub mod event;
pub mod machine;
pub mod panel;
pub mod quota;
pub mod session;
