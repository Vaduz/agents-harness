//! Refusing to open a Worker pane in a clone whose pin is too old for the pane's `PATH` to be repaired later
//! (→ docs/decisions/sync.md#固定が引き継ぎより古い-clone-には-worker-のペインを開かず-clone-を進めてからにする).
//!
//! A pane's shell gets, from `mise activate`, the location of the version pinned in the clone's conf.d *at that moment* at the head of `PATH`, and the agent
//! (and the shell snapshot that Claude Code's Bash tool sources) keeps it for the whole session. If that version has no handover (`handover`), a named `harness` runs that old executable
//! even after the clone's pin is raised, and it fails on the commands that the harness itself tells the Worker to type (`harness tasks report`). The launcher cannot put another
//! executable ahead of it (`mise activate` puts its directories first, also in the snapshot), and does not write other clones, so it stops and tells the fix: raise the clone's pin first.

use std::path::Path;

use super::files::read_version;
use super::version::version_key;
use crate::msg;

/// The first release whose executable hands a command typed by name over to the clone's bootstrap (the release that added `handover`). A pin below it leaves a stale `PATH` in the session.
pub const HANDOVER_SINCE: &str = "v2.39.0";

/// The pin of the clone at `root` when it is below `HANDOVER_SINCE`, as written. None when it is not below, when there is no conf.d (the harness repository, a repository without the harness), and when the
/// pin cannot be read (a conflict mark, an unreadable name): such a clone is not judged here.
pub fn below_handover(root: &Path) -> Option<String> {
    let pin = read_version(root)?;
    let have = version_key(&pin)?;
    (have < version_key(HANDOVER_SINCE)?).then_some(pin)
}

/// The sentence that stops one pane (`workers add`, `restart --new`).
pub fn refusal(clone: &Path, pin: &str) -> String {
    msg!(
        "pin.launch_gate",
        "clone {clone} の固定したバージョンは {pin} で、名前で実行した harness を clone の bootstrap へ引き継ぐ最初のバージョン（{since}）より古いので、ペインを開かない。開くと、このペインの PATH にはこのバージョンが残り、clone の固定したバージョンが新しくなった後も、ハーネスが案内するコマンド（harness tasks report など）がこのバージョンで実行されて失敗する。直し方: その clone で git pull --ff-only を実行してから、もう一度このコマンドを実行する。git pull はその clone のセッションか人が実行する（このコマンドを実行した側は、ほかの clone のワーキングツリーを書き換えない）。restart --new なら、その clone で動いている Worker が先に実行できる",
        clone = clone.display(),
        pin = pin,
        since = HANDOVER_SINCE
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pin;
    use crate::tempdir::TempDir;
    use std::fs;

    fn clone_with(line: Option<&str>) -> TempDir {
        let dir = TempDir::new("agents-harness-launch-gate-").expect("temporary directory");
        if let Some(line) = line {
            let conf = dir.path.join(pin::CONF_D);
            fs::create_dir_all(conf.parent().expect("parent")).expect("parent");
            fs::write(conf, format!("[tools]\n{line}\n")).expect("conf.d");
        }
        dir
    }

    fn harness_repo() -> TempDir {
        let dir = clone_with(None);
        let manifest = dir.path.join(crate::config::repo_root::HARNESS_MARKER);
        fs::create_dir_all(manifest.parent().expect("parent")).expect("parent");
        fs::write(manifest, "[package]\nname = \"agents-harness\"\n").expect("Cargo.toml");
        dir
    }

    fn pinned(version: &str) -> TempDir {
        clone_with(Some(&format!("\"{}\" = \"{version}\"", pin::TOOL)))
    }

    #[test]
    fn a_pin_below_the_handover_is_found_and_the_others_are_not() {
        // (description, the clone, the expected pin). Failing examples: below v2.39.0, with and without the leading v, and the version before it. Passing examples: the first version
        // with the handover, newer ones, a version whose digits are longer, no pin line, no conf.d, an unreadable name.
        let rows: Vec<(&str, TempDir, Option<&str>)> = vec![
            ("old, with v", pinned("v2.34.0"), Some("v2.34.0")),
            ("old, without v", pinned("2.33.0"), Some("2.33.0")),
            ("the previous version", pinned("v2.38.0"), Some("v2.38.0")),
            (
                "compared as numbers even with more digits (2.4.0 is older than 2.39.0)",
                pinned("2.4.0"),
                Some("2.4.0"),
            ),
            ("the first version with the handover", pinned("v2.39.0"), None),
            ("the same version without v", pinned("2.39.0"), None),
            ("newer", pinned("v2.47.0"), None),
            ("more digits", pinned("v2.100.0"), None),
            ("no pin line", clone_with(Some("")), None),
            ("no conf.d", clone_with(None), None),
            ("the harness repository (has no pin in conf.d)", harness_repo(), None),
            ("unreadable name", pinned("latest"), None),
        ];
        for (description, dir, expected) in rows {
            assert_eq!(below_handover(&dir.path).as_deref(), expected, "{description}");
        }
    }

    #[test]
    fn the_refusal_names_the_clone_the_pin_and_the_fix() {
        let text = refusal(Path::new("/w/repo2"), "v2.34.0");
        for part in ["/w/repo2", "v2.34.0", HANDOVER_SINCE, "git pull --ff-only"] {
            assert!(text.contains(part), "{part}: {text}");
        }
    }
}
