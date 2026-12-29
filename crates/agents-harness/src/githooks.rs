//! The one place that decides whether the location of git hooks (core.hooksPath) may be pointed at the location the harness tracks.
//!
//! The hook bodies are placed in a tracked directory (`HOOKS_DIR`), and a per-clone setting (core.hooksPath) points there
//! (→ src/agents_harness/docs/checks.md#ハーネス自身の検査は配る設定に置かない). The form of placing them in `.git/hooks/` had to be installed
//! in every clone, and the content started internal paths directly, so every move of the location meant reinstalling in all clones.
//!
//! It may be written only when all of the following hold.
//!
//! - core.hooksPath is not set.
//! - `[git.pre_commit] provider` is empty (no tool that installs hooks is in use). If the settings exist but cannot be read, it cannot
//!   be confirmed to be empty, so it is not written.
//! - `.git/hooks/` has no hooks other than samples (`*.sample`), or only the harness's own pre-commit (the one that
//!   starts the bootstrap).
//!
//! Once core.hooksPath is set, none of the hooks in `.git/hooks/` run (measured with git 2.43.0: not only pre-commit but
//! commit-msg stopped too). This is why it is not written in a clone that has other hooks. When it is not written, the reason is returned, and C12 of the inspection reports that
//! reason and the steps.
//!
//! It is read in 5 places. sync and init (they point it with the same decision as sync), the session-start-tools hook of SessionStart (a new clone → docs/decisions/hooks.md#corehookspath-は導入後の-session-start-tools-が書く), `harness install` (a clone where it could not be started at the head of the session and the install went through midway. In the harness
//! repository, a clone where the build went through midway → docs/decisions/checks.md#ハーネスのリポジトリでは-bootstrap-install-が-build-してから-hookspath-を向ける),
//! C12 of the inspection, and `harness git-hooks` (CI, and when pointing it by hand). The decision is placed in one place because if the writing side and the inspection judge by different conditions,
//! the inspection fails what was written, or passes what was not written.
//!
//! The provider is read directly from the settings of the clone being judged (`provider`). init works on a derived repository, so if it went through the
//! settings reader determined from cwd, it would read the settings of the clone that started it.

use std::fs;
use std::path::{Path, PathBuf};

use crate::{config, msg, process};

/// The tracked location of hooks (relative to the repository root). This relative path is written in core.hooksPath. A relative path is resolved from the top of the working tree
/// even when committing from a subdirectory (measured with git 2.43.0).
pub const HOOKS_DIR: &str = ".agents/harness/githooks";
/// The harness's bootstrap (sh → docs/distribution.md#bootstrap). Both the tracked hooks and the derived repository's provider
/// hooks start it.
pub const ENTRY: &str = ".agents/harness/bin/bootstrap";
/// In the harness repository, the hooks and the bootstrap are inside the package (→ docs/decisions/architecture.md#package-に入るものは-srcagents_harness-の下の実体に置きルート直下は-package-外だけにする). A derived repository uses the 2 above.
/// Both hooks start the bootstrap relative to their own position (../bin/bootstrap), so the same hook file reaches
/// the bootstrap in either.
const HARNESS_HOOKS_DIR: &str = concat!(crate::data::package_dir!(), "/githooks");
pub const HARNESS_ENTRY: &str = concat!(crate::data::package_dir!(), "/bin/bootstrap");
/// The values of core.hooksPath that the harness itself has written so far. A clone of the harness repository pointing at any of them may be
/// pointed again at the current location (the location before moving into the package, and the location directly under the root before that → docs/decisions/architecture.md#package-に入るものは-srcagents_harness-の下の実体に置きルート直下は-package-外だけにする).
const PREVIOUS_HOOKS_DIRS: &[&str] = &[HOOKS_DIR, "githooks"];
/// The path of the bootstrap of the previous version (before it was renamed to `bin/bootstrap` → docs/decisions/delivery.md#届ける-bootstrap-の名前は-cli-と分けて-bootstrap-にする). Held so that hook entries with the previous
/// path left in a derived repository's wiring can be replaced as harness entries (`agents::sync::merge::is_harness_entry`). The forwarding sh
/// that had been delivered to this path was removed in v1.3.0 (→ docs/decisions/delivery.md#改名前の-bootstrap-のパスは-1-バージョンだけ転送して取り下げる), but it is kept for sync that upgrades directly from a clone older than v1.1.0.
pub const PREVIOUS_ENTRIES: &[&str] = &[".agents/harness/bin/harness"];
/// The path of the bootstrap of the previous version in the harness repository. It is a record of a path written in the past, so it is not built from the current location
/// (→ docs/decisions/architecture.md#届けるデータの置き場は移さず定数を-1-か所にする).
pub const PREVIOUS_HARNESS_ENTRY: &str = "src/agents_harness/bin/harness";
/// The first version that delivers the bootstrap under the name `ENTRY` (→ docs/decisions/delivery.md#届ける-bootstrap-の名前は-cli-と分けて-bootstrap-にする). In a clone pinned at an earlier version, the bootstrap exists under a name in
/// `PREVIOUS_ENTRIES` (used by doctor's guidance → docs/decisions/doctor.md#bootstrap-が無い-clone-では-hook-を起動せず-t10-の-1-件に数える).
pub const BOOTSTRAP_SINCE: &str = "v1.1.0";
/// The marks for whether the text of a hook starts the bootstrap (matched against the whole path). A tracked hook starts the bootstrap relative to its own position,
/// and a hook copied into `.git/hooks/` starts it relative to the root, so both forms are listed. A mark of only the tail such as `bin/harness` is not used,
/// because it could match the user's own hook, which would make core.hooksPath get written and stop that hook from running
/// (→ docs/decisions/delivery.md#届ける-bootstrap-の名前は-cli-と分けて-bootstrap-にする).
pub const ENTRY_MARKS: &[&str] = &["$(dirname \"$0\")/../bin/bootstrap", ENTRY, HARNESS_ENTRY];
/// The marks for the bootstrap path of the previous version. Held so that `.git/hooks/pre-commit`, a copy of the previous version's pre-commit, is also regarded
/// as the harness's own. It is a record of a path written in the past, so it is not built from the current location (`crate::data::PACKAGE_DIR`)
/// (→ docs/decisions/architecture.md#届けるデータの置き場は移さず定数を-1-か所にする).
const PREVIOUS_ENTRY_MARKS: &[&str] = &[
    "$(dirname \"$0\")/../bin/harness",
    ".agents/harness/bin/harness",
    PREVIOUS_HARNESS_ENTRY,
];
const GIT_TIMEOUT: u64 = 30;

/// The state returned by `decide()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Already points at the tracked location.
    Set,
    /// May be written.
    Write,
    /// Not written (with a reason).
    Skip,
}

impl State {
    /// The name of the state (`set`, `write`, `skip`. Shown in the answer of the development-only subcommand).
    pub fn name(self) -> &'static str {
        match self {
            State::Set => "set",
            State::Write => "write",
            State::Skip => "skip",
        }
    }
}

/// The tracked hooks location of that clone (relative to the root). The value written in core.hooksPath.
pub fn hooks_dir(root: &Path) -> &'static str {
    if config::repo_root::declares_harness(root) {
        HARNESS_HOOKS_DIR
    } else {
        HOOKS_DIR
    }
}

/// The bootstrap of that clone (relative to the root).
pub fn entry(root: &Path) -> &'static str {
    if config::repo_root::declares_harness(root) {
        HARNESS_ENTRY
    } else {
        ENTRY
    }
}

fn succeeded(done: Option<&process::Done>) -> Option<&process::Done> {
    done.filter(|done| done.code == Some(0))
}

/// The core.hooksPath currently in effect (from the settings of any level). Empty if absent.
pub fn current(root: &Path) -> String {
    succeeded(process::git::git_in(root, &["config", "--get", "core.hooksPath"], GIT_TIMEOUT).as_ref())
        .map_or_else(String::new, |done| done.stdout.trim().to_string())
}

/// The form of Python's `str()` (shown in the text when something other than a string is written in the settings).
fn python_str(value: &toml::Value) -> String {
    match value {
        toml::Value::String(text) => text.clone(),
        toml::Value::Boolean(flag) => if *flag { "True" } else { "False" }.to_string(),
        toml::Value::Integer(number) => number.to_string(),
        toml::Value::Float(number) => format!("{number:?}"),
        other => other.to_string(),
    }
}

/// `[git.pre_commit] provider` of the clone being judged. Some(empty) if there are no settings, None if they exist but cannot be read. When unreadable it is not treated as empty
/// (the side not using a tool), because writing would stop the hooks in `.git/hooks/` from running. When it cannot be confirmed, it is not written
/// and the decision falls to the side that prints a reason.
pub fn provider(root: &Path) -> Option<String> {
    let data = config::other::section_at(root, "git").ok()?;
    let value = data
        .get("pre_commit")
        .and_then(toml::Value::as_table)
        .and_then(|pre_commit| pre_commit.get("provider"))
        .map_or_else(String::new, python_str);
    Some(if value.is_empty() || value == "none" {
        String::new()
    } else {
        value
    })
}

/// The location git looks at before core.hooksPath is written (`.git/hooks`). A location shared even by worktrees.
pub fn default_hooks_dir(root: &Path) -> Option<PathBuf> {
    let done = process::git::git_in(root, &["rev-parse", "--git-common-dir"], GIT_TIMEOUT);
    let common = succeeded(done.as_ref())?.stdout.trim().to_string();
    if common.is_empty() {
        return None;
    }
    let common = PathBuf::from(common);
    Some(
        if common.is_absolute() {
            common
        } else {
            root.join(common)
        }
        .join("hooks"),
    )
}

/// Whether the text of a hook starts the bootstrap or the previous version's bootstrap (contains any of `ENTRY_MARKS` and `PREVIOUS_ENTRY_MARKS`).
fn runs_entry(body: &str) -> bool {
    ENTRY_MARKS
        .iter()
        .chain(PREVIOUS_ENTRY_MARKS)
        .any(|mark| body.contains(mark))
}

/// Whether it is the harness's own pre-commit (it starts the bootstrap).
fn is_own_pre_commit(path: &Path) -> bool {
    fs::read(path).is_ok_and(|bytes| runs_entry(&String::from_utf8_lossy(&bytes)))
}

/// The names of the hooks in `.git/hooks/` excluding samples and the harness's own pre-commit (in name order).
pub fn other_hooks(root: &Path) -> Vec<String> {
    let Some(hooks) = default_hooks_dir(root).filter(|hooks| hooks.is_dir()) else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(&hooks) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    paths.sort();
    let mut names = Vec::new();
    for path in paths {
        let name = path
            .file_name()
            .map_or_default(|name| name.to_string_lossy().to_string());
        if !path.is_file() || name.ends_with(".sample") {
            continue;
        }
        if name == "pre-commit" && is_own_pre_commit(&path) {
            continue;
        }
        names.push(name);
    }
    names
}

/// Whether core.hooksPath may be written. Returns (state, reason). The reason is only for Skip.
///
/// `expect_hook` is true when the tracked hook is about to be placed (when sync and init make their plan, it may not exist yet).
pub fn decide(root: &Path, expect_hook: bool) -> (State, String) {
    if succeeded(process::git::git_in(root, &["rev-parse", "--git-dir"], GIT_TIMEOUT).as_ref()).is_none() {
        return (State::Skip, msg!("githooks.not_git", "git のリポジトリでない"));
    }
    let place = hooks_dir(root);
    if !expect_hook && !root.join(place).join("pre-commit").is_file() {
        return (
            State::Skip,
            msg!(
                "githooks.no_hook",
                "追跡する hook（{place}/pre-commit）が無い",
                place = place
            ),
        );
    }
    let value = current(root);
    if value == place {
        return (State::Set, String::new());
    }
    // A value pointing at a location the harness itself wrote before may be pointed again at the place it was moved to (→ docs/decisions/architecture.md#package-に入るものは-srcagents_harness-の下の実体に置きルート直下は-package-外だけにする).
    if !value.is_empty() && (!PREVIOUS_HOOKS_DIRS.contains(&value.as_str()) || place == value) {
        return (
            State::Skip,
            msg!(
                "githooks.other_value",
                "core.hooksPath が別の値（{value}）になっている",
                value = value
            ),
        );
    }
    match provider(root) {
        None => {
            return (
                State::Skip,
                msg!(
                    "githooks.config_unreadable",
                    "{path} を読めず、[git.pre_commit] provider が空かどうかを確認できない",
                    path = config::load::CONFIG_REL
                ),
            );
        }
        Some(name) if !name.is_empty() => {
            return (
                State::Skip,
                msg!(
                    "githooks.provider",
                    "[git.pre_commit] provider に {name} が書かれている（hook はそのツールが設定する）",
                    name = name
                ),
            );
        }
        Some(_) => {}
    }
    let others = other_hooks(root);
    if !others.is_empty() {
        return (
            State::Skip,
            msg!(
                "githooks.other_hooks",
                ".git/hooks にほかの hook（{hooks}）がある。書くとそれらが動かなくなる",
                hooks = others.join(&msg!("githooks.list_separator", "・"))
            ),
        );
    }
    (State::Write, String::new())
}

/// Makes this clone's core.hooksPath the tracked hooks location (`hooks_dir()`). true if it could be written.
pub fn write(root: &Path) -> bool {
    succeeded(process::git::git_in(root, &["config", "core.hooksPath", hooks_dir(root)], GIT_TIMEOUT).as_ref())
        .is_some()
}

/// Points this clone's core.hooksPath only when it may be written. If pointed, returns one line to show people, and if not, returns empty (the reason and
/// steps are printed by C12). Called by the session-start-tools hook and `install` (→ docs/decisions/hooks.md#corehookspath-は導入後の-session-start-tools-が書く, docs/decisions/checks.md#ハーネスのリポジトリでは-bootstrap-install-が-build-してから-hookspath-を向ける).
pub fn ensure(root: &Path) -> String {
    let (state, _) = decide(root, false);
    if state != State::Write || !write(root) {
        return String::new();
    }
    msg!(
        "githooks.pointed",
        "core.hooksPath を {dir} にした（この clone の commit 前のチェックは、そこの hook から始まる）",
        dir = hooks_dir(root)
    )
}

/// The steps a person can take when it was not written (printed by C12 and git-hooks).
pub fn steps_for(reason: &str) -> String {
    let here = entry(config::repo_root::root());
    msg!(
        "githooks.steps",
        "書かなかった理由: {reason}。ハーネスのチェックを commit 前に実行するには、hook から bootstrap を起動する（{here} check hook）か、\
         上の理由を取り除いてから {here} git-hooks を実行する",
        reason = reason,
        here = here
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::load::CONFIG_REL;
    use crate::tempdir::TempDir;

    fn provider_of(text: Option<&[u8]>) -> Option<String> {
        let root = TempDir::new("githooks-provider-").unwrap();
        if let Some(text) = text {
            std::fs::create_dir_all(root.path.join(".config")).unwrap();
            std::fs::write(root.path.join(CONFIG_REL), text).unwrap();
        }
        provider(&root.path)
    }

    // Passing examples: nothing written (no file, no section, no key, "none", empty) is "no tool"; a value is returned in Python's `str()` form, whatever its type.
    // Failing examples: a file that cannot be confirmed (broken TOML, not UTF-8) is None, not "no tool", because writing would stop the hooks in `.git/hooks/`.
    #[test]
    fn nothing_written_is_no_tool_and_a_file_that_cannot_be_confirmed_is_none() {
        assert_eq!(provider_of(None), Some(String::new()));
        assert_eq!(provider_of(Some(b"[watch]\ntasks = false\n")), Some(String::new()));
        assert_eq!(provider_of(Some(b"git = 3\n")), Some(String::new()));
        assert_eq!(provider_of(Some(b"[git]\npre_commit = 3\n")), Some(String::new()));
        assert_eq!(provider_of(Some(b"[git.pre_commit]\nother = 1\n")), Some(String::new()));
        assert_eq!(
            provider_of(Some(b"[git.pre_commit]\nprovider = \"none\"\n")),
            Some(String::new())
        );
        assert_eq!(
            provider_of(Some(b"[git.pre_commit]\nprovider = \"\"\n")),
            Some(String::new())
        );
        assert_eq!(
            provider_of(Some(b"[git.pre_commit]\nprovider = \"lefthook\"\n")),
            Some("lefthook".into())
        );
        assert_eq!(provider_of(Some(b"[git.pre_commit]\nprovider = 3\n")), Some("3".into()));
        assert_eq!(
            provider_of(Some(b"[git.pre_commit]\nprovider = true\n")),
            Some("True".into())
        );
        assert_eq!(provider_of(Some(b"[git.pre_commit\n")), None);
        assert_eq!(provider_of(Some(&[0xff, 0xfe, b'\n'])), None);
    }

    // The one changed answer: a directory at the settings path cannot be confirmed (None), where it used to read as "no tool".
    #[test]
    fn a_directory_at_the_settings_path_cannot_be_confirmed() {
        let root = TempDir::new("githooks-provider-dir-").unwrap();
        std::fs::create_dir_all(root.path.join(CONFIG_REL)).unwrap();
        assert_eq!(provider(&root.path), None);
    }
}
