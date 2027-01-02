//! The hook bodies (including guard). The wiring names only bootstrap's `hook <name>`.
//!
//! The only blocking hook is guard (PreToolUse); the others never block (they return advice only. →
//! src/agents_harness/docs/hooks.md#操作を止めるフックは-pretooluse-の-guard-だけ). The entry point `hook <name>` launches `run()`. The list
//! of names is authoritative in `HOOKS` of cli.

pub mod flow_note;
pub mod guard;
pub mod install_record;
pub mod instructions_loaded;
pub mod literals;
pub mod live_peers;
pub mod message_note;
pub mod post_format;
pub mod session_role;
pub mod session_start;
pub mod session_start_remote;
pub mod session_start_tools;
pub mod session_stop;
pub mod session_title;
pub mod util;

/// Launches a hook. Returns None for an unknown name.
pub fn run(name: &str, args: &[String]) -> Option<i32> {
    Some(match name {
        "guard" => guard::main(args),
        "post-format" => post_format::main(),
        "session-start" => session_start::main(),
        "session-start-tools" => session_start_tools::main(),
        "session-start-remote" => session_start_remote::main(),
        "session-title" => session_title::main(),
        "instructions-loaded" => instructions_loaded::main(),
        "session-stop" => session_stop::main(),
        "message-wait" => crate::message::cli::hook::wait(args),
        "message-stop" => crate::message::cli::hook::stop(args),
        _ => return None,
    })
}

/// Python truthiness of a payload value (None, empty, 0, and false are falsy).
pub fn truthy(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::Null => false,
        serde_json::Value::Bool(flag) => *flag,
        serde_json::Value::Number(number) => number.as_f64() != Some(0.0),
        serde_json::Value::String(text) => !text.is_empty(),
        serde_json::Value::Array(items) => !items.is_empty(),
        serde_json::Value::Object(map) => !map.is_empty(),
    }
}
