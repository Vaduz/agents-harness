//! Where the store and the outbox live. The check that a place is private is `crate::private_dir`, shared with the other users of the temporary directory.
//!
//! The store is `${XDG_STATE_HOME:-$HOME/.local/state}/agents-harness/messages/` and the outbox is `${TMPDIR:-/tmp}/agents-harness-<uid>/outbox/<sender>/`
//! (→ docs/decisions/message.md#置き場は-xdg_state_home-の下の-messages-と-tmpdir-の下の送り箱に分ける). The store holds every message of the machine (a message crosses clones), and the outbox is in the
//! temporary directory because that is the one place a Codex sandbox may write (measured on codex-cli 0.166.0, `workspace-write`).
//!
//! Every function takes the environment's values as arguments, so the tests give a directory of their own and nothing here reads the real ones.

use std::path::{Path, PathBuf};

use crate::msg;
pub use crate::private_dir::{check_private, ensure_private};
use crate::private_dir::{own_uid, user_temp_root};

/// The two directories, decided.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dirs {
    pub store: PathBuf,
    pub outbox: PathBuf,
}

impl Dirs {
    /// The directory of the state named `name`, beside the messages.
    pub fn beside(&self, name: &str) -> PathBuf {
        self.store.with_file_name(name)
    }
}

/// The directories for the given environment values (empty or relative values are taken as absent, as the XDG rule says for a relative path).
pub fn dirs_for(xdg_state: &str, home: &str, tmpdir: &str, uid: u32) -> Option<Dirs> {
    let absolute = |text: &str| (!text.is_empty() && Path::new(text).is_absolute()).then(|| PathBuf::from(text));
    let state = absolute(xdg_state).or_else(|| absolute(home).map(|home| home.join(".local/state")))?;
    Some(Dirs {
        store: state.join("agents-harness").join("messages"),
        outbox: user_temp_root(tmpdir, uid).join("outbox"),
    })
}

/// The directories for this process.
pub fn current() -> Result<Dirs, String> {
    let env = |name: &str| std::env::var(name).unwrap_or_default();
    dirs_for(&env("XDG_STATE_HOME"), &env("HOME"), &env("TMPDIR"), own_uid()).ok_or_else(|| {
        msg!(
            "message.no_home",
            "メッセージの保存先を決められない（HOME も XDG_STATE_HOME も絶対パスでない）"
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_directories_follow_xdg_then_home_and_tmpdir_then_slash_tmp() {
        // (XDG_STATE_HOME, HOME, TMPDIR) → (store, outbox)
        let rows = [
            (
                "/s",
                "/h",
                "/t",
                Some(("/s/agents-harness/messages", "/t/agents-harness-7/outbox")),
            ),
            (
                "",
                "/h",
                "",
                Some((
                    "/h/.local/state/agents-harness/messages",
                    "/tmp/agents-harness-7/outbox",
                )),
            ),
            // Relative values are not used.
            (
                "rel",
                "/h",
                "rel",
                Some((
                    "/h/.local/state/agents-harness/messages",
                    "/tmp/agents-harness-7/outbox",
                )),
            ),
            ("", "", "", None),
            ("", "rel", "", None),
        ];
        for (xdg, home, tmp, want) in rows {
            let got =
                dirs_for(xdg, home, tmp, 7).map(|d| (d.store.display().to_string(), d.outbox.display().to_string()));
            let want = want.map(|(a, b)| (a.to_string(), b.to_string()));
            assert_eq!(got, want, "{xdg} {home} {tmp}");
        }
    }
}
