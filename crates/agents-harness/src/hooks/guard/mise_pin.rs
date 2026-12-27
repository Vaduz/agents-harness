//! Blocks writes to the version pin of a derived repository (guard A →
//! docs/package.md#mise-による配布と-bootstrap).
//!
//! The pin is one line of the mise project settings .config/mise/conf.d/agents-harness.toml, and only init and sync
//! write it (the harness code writes it directly, so it does not pass through this guard; the version is changed with
//! `harness sync --to <tag>`). The `harness` called by name selects, on mise's shims, the tool that has an executable
//! of that name. If an agent wrote a different tool in this file, `harness <subcommand>`, which passes without
//! confirmation through permissions.allow, could launch that tool, so it is closed off here. It is not exempted even by
//! `AGENT_GUARD_OK=1` (→ src/agents_harness/docs/hooks.md#唯一の抜け道).
//!
//! The routes looked at are the same three as the memory decision (`crates/agents-harness/src/hooks/guard/memory.rs`),
//! and the form that looks at them is shared (`crates/agents-harness/src/hooks/guard/protected.rs`). For Bash, among the segments in which this path appears, it blocks those other than a redirect whose destination is
//! this path, `sed -i`, and read-only commands (reading, handling with git, and checking existence are not blocked).
//! For Write / Edit tools it looks at the write target, and for Codex's apply_patch it looks at the headers for add,
//! update, move, and delete (deleting is also blocked because bootstrap would install the latest version with no pin).
//! git is counted among the read-only commands, but a segment that has this path and uses a subcommand that deletes,
//! moves, or reverts a file to another version (`GIT_WRITES`) is blocked.
//!
//! Limits. Only the form in which the whole path appears literally in a single segment is looked at (the same design as
//! the memory decision). The following forms are not blocked.
//! - A form written across segments (`cd .config/mise/conf.d && echo x > agents-harness.toml`).
//! - A form whose destination is a directory (`cp /tmp/x.toml .config/mise/conf.d/`).
//!
//! A rewritten pin is checked afterwards by guard B of doctor (whether there is only one tool that has `harness`)
//! (→ docs/package.md#mise-による配布と-bootstrap).

use std::sync::OnceLock;

use regex::Regex;

use super::common::Guard;
use super::git::git_sub_name;
use super::protected::{Protected, READ_ONLY_COMMANDS, writes_directly};
use crate::{msg, pin};

/// The path of the pin file (`pin::CONF_D`, the one definition). It is also applied to the raw command string, so the
/// front is delimited by one of the start of the line, `/`, whitespace, a quote, `=`, or the last character of a
/// redirect written without a space (`>`, `&`, `|`) (`x.config/...` is not matched), and the back is delimited by
/// the end or one character other than `[\w.-]` (the regex has no lookbehind or lookahead, so one character on each
/// side is used. Only whether it matches is looked at, so the answer is the same).
fn pin_path() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        let path = regex::escape(pin::CONF_D);
        Regex::new(&format!(r#"(?:^|[/\s'"=>&|]){path}(?:$|[^\w.-])"#)).unwrap()
    })
}

/// The git subcommands that delete a file in the working tree, move it, or revert it to the content of another version.
const GIT_WRITES: &[&str] = &["rm", "mv", "checkout", "restore"];

fn pin_reason() -> String {
    msg!(
        "guard.pin.reason",
        "バージョンの固定（.config/mise/conf.d/agents-harness.toml）はエージェントが書き換えない。書くのは init と sync だけで、\
         バージョンを変えるなら harness sync --to <tag> を打つ。このファイルに別の道具を書くと、確認なしに通る harness の\
         呼び出しがその道具を起動しうるため。"
    )
}

/// Whether this segment can rewrite the pin file. A redirect whose destination is a variable is also regarded as a
/// rewrite. Commands that only read, check existence, or handle with git are not (`rm` is not among them: deleting
/// removes the pin).
fn writes_pin(seg: &[String]) -> bool {
    if writes_directly(seg, pin_path()) {
        return true;
    }
    if seg[0] == "git" && GIT_WRITES.contains(&git_sub_name(seg)) {
        return true;
    }
    !READ_ONLY_COMMANDS.contains(&seg[0].as_str())
}

/// The decision that blocks writes to the pin file.
pub struct VersionPin;

impl Protected for VersionPin {
    fn path(&self) -> &'static Regex {
        pin_path()
    }

    fn reason(&self, _guard: &Guard) -> String {
        pin_reason()
    }

    fn blocks(&self, _guard: &Guard, seg: &[String]) -> bool {
        writes_pin(seg)
    }

    /// Deleting is also blocked because bootstrap would install the latest version with no pin.
    fn delete_is_write(&self) -> bool {
        true
    }
}
