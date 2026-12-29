//! The command registered in `[node.commands]`, which is run instead of the bundled checker (→ docs/decisions/languages.md#派生リポジトリの-node-の検査はコマンドを登録して回し同梱の検査器はフラグで調整する).

use std::path::Path;
use std::process::Command;

use crate::languages;

/// The environment variable that holds the name of the check whose registered command is running. A `harness <name>` started inside that command
/// runs the bundled checker (without it, a registered command that calls `harness <name>` would start itself again and never end).
const REGISTERED_ENV: &str = "AGENTS_HARNESS_NODE_COMMAND";

/// The `/bin/sh -c <command>` that runs the registered command of the check `name` in the clone root. The directory of the declared bun (mise) goes
/// first on PATH (the shims are not added; `languages::tools::path_with`), and `REGISTERED_ENV` names the check. `rest` are the arguments given to the subcommand, passed as the positional
/// parameters (`"$@"`). The caller decides standard input and the way to wait (doctor waits with a time limit; the subcommand replaces itself with it).
pub fn registered_shell(name: &str, command: &str, root: &Path, rest: &[String]) -> Command {
    let (bun, _source) = languages::tools::resolve(root, "bun");
    let mut shell = Command::new("/bin/sh");
    if rest.is_empty() {
        shell.args(["-c", command]);
    } else {
        shell.args(["-c", &format!("{command} \"$@\""), name]).args(rest);
    }
    shell.current_dir(root).env(REGISTERED_ENV, name);
    if !bun.is_empty() {
        shell.env("PATH", languages::tools::path_with(&[bun], ""));
    }
    shell
}

/// Whether this process runs inside the registered command of `name`.
pub(super) fn inside(name: &str) -> bool {
    std::env::var(REGISTERED_ENV).is_ok_and(|inside| inside == name)
}

/// The registered command to run for `name`: None when nothing is registered, and also None inside that registered command (→ `REGISTERED_ENV`).
pub(super) fn registered_for(name: &str) -> Option<String> {
    if inside(name) {
        return None;
    }
    languages::node::command("node", name)
}
