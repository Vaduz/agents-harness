//! The environment `gh` is started with: no session bus is started for it (→ docs/decisions/architecture.md#gh-を起動するときは-session-のバスの自動起動を止める).
//!
//! `gh` reads its token from the keyring through D-Bus. Where the environment names no session bus (no `DBUS_SESSION_BUS_ADDRESS`, and no `bus` socket in `XDG_RUNTIME_DIR`: a session over ssh, a cron job, a test), the
//! library then starts one itself (`dbus-launch --autolaunch`), a `dbus-daemon` that belongs to no process tree and outlives its caller, one more for each call. The call is given an address that nothing listens on instead, so the lookup fails at once
//! and `gh` goes on to the token in its own files. Where a session bus exists, nothing is changed.

use std::path::Path;

/// The address that nothing listens on.
const NO_BUS: &str = "unix:path=/nonexistent/agents-harness-no-session-bus";

/// Whether the environment leaves `gh` to start a session bus of its own: no address in `DBUS_SESSION_BUS_ADDRESS`, and no socket where the default bus is looked for.
pub fn would_autolaunch(address: Option<&str>, bus_socket_exists: bool) -> bool {
    address.is_none_or(str::is_empty) && !bus_socket_exists
}

/// The variables to add to the environment of a `gh` call: `extra`, and the unreachable address when the call would otherwise start a bus.
pub fn env(extra: &[(&'static str, &'static str)]) -> Vec<(&'static str, &'static str)> {
    let address = std::env::var("DBUS_SESSION_BUS_ADDRESS").ok();
    let socket = std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|dir| !dir.is_empty())
        .is_some_and(|dir| Path::new(&dir).join("bus").exists());
    let mut all = extra.to_vec();
    if would_autolaunch(address.as_deref(), socket) {
        all.push(("DBUS_SESSION_BUS_ADDRESS", NO_BUS));
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_gets_the_unreachable_address_only_where_it_would_start_a_bus_of_its_own() {
        // Failing: no address and no bus socket (an ssh session, cron, a test), and an address that is empty. Passing: an address is given, and the default bus socket exists.
        assert!(would_autolaunch(None, false));
        assert!(would_autolaunch(Some(""), false));
        assert!(!would_autolaunch(Some("unix:path=/run/user/1000/bus"), false));
        assert!(!would_autolaunch(None, true));
        assert!(!would_autolaunch(Some(""), true));
    }

    #[test]
    fn the_extra_variables_are_kept_in_order_and_the_address_is_not_one_that_exists() {
        let all = env(&[("GH_PROMPT_DISABLED", "1")]);
        assert_eq!(all[0], ("GH_PROMPT_DISABLED", "1"));
        assert!(all.len() <= 2);
        assert!(
            !Path::new("/nonexistent").exists(),
            "the address names a path that is not there"
        );
    }
}
