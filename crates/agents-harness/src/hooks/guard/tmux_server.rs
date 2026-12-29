//! Blocks `tmux kill-server` / `tmux kill-session` that can reach the user's tmux server (→
//! docs/decisions/guard.md#guard-は-tmux-のサーバとセッションを終わらせる形を届く先が文字から言えるときだけ通す).
//!
//! Which server a tmux command reaches is decided by `-S <path>`, else `-L <name>` (`$TMUX_TMPDIR/tmux-<uid>/<name>`),
//! else, inside a pane, by `$TMUX`, else by the default socket. `TMUX_TMPDIR=<dir>` loses to `$TMUX`, so the form
//! `TMUX_TMPDIR=<dir> tmux kill-server` ended the user's server (measured with tmux 3.4). The command text cannot say
//! where a form with neither `-S` nor `-L` lands, whether it is prefixed with `TMUX_TMPDIR=` or passed through a wrapper
//! such as `iso`, so it is denied. A form that names a socket is allowed unless the text itself shows the socket is the
//! user's: `-L default`, an empty value, a path directly under `/tmp/tmux-<uid>/` (the default socket directory), or a
//! value that names the variable `$TMUX`.
//!
//! The words are read once, from the `tmux` word onward, wherever it stands (`iso tmux …`, `env -i … tmux …`,
//! `/usr/bin/tmux`). A chain of commands joined by `;` is read as a whole, because tmux runs `list-sessions \; kill-server`
//! on the same server (the shell turns `\;` and `';'` into the word `;`, the same as a real `;`, so they cannot be told
//! apart). A subcommand name is read as tmux reads it: any unambiguous prefix (`kill-ser`, `kill-ses` and longer).
//!
//! What is not read (→ src/agents_harness/docs/hooks.md#guard-は事故になりやすい形を止める仕組みで境界ではない): the
//! environment (the socket in `$TMUX`, a name that the user's server was started with by `-L`), a value kept in a
//! variable, and text inside `bash -c`. The override `AGENT_GUARD_OK=1` does not lift this decision.

use super::common::{Guard, Verdict};
use crate::msg;
use crate::pyshlex as shlex;

/// Operators that end a tmux command line. `;` is not one of them (tmux reads it as the separator of its own commands).
const LINE_ENDS: &[&str] = &[";;", "&&", "||", "|", "&", "(", ")"];

/// The subcommands this decision looks at.
const KILLING: &[&str] = &["kill-server", "kill-session"];

/// The shortest prefix tmux takes as one subcommand of `KILLING` (`kill-se` is ambiguous between the two).
const SHORTEST_PREFIX: usize = 8;

/// The global flags of tmux that take a value.
const WITH_VALUE: &[char] = &['c', 'f', 'L', 'S', 'T'];

/// What the words of one tmux line show about where it lands.
#[derive(Debug, PartialEq)]
enum Landing {
    /// Neither `-S` nor `-L` is given.
    Unnamed,
    /// A socket is named and the text itself shows it is the user's.
    Users,
    /// A socket is named and the text does not show it is the user's.
    Named,
}

pub fn check_tmux_kill(guard: &Guard, command: &str) -> Verdict {
    let Ok(words) = shlex::split(command) else {
        return Ok(());
    };
    for (at, word) in words.iter().enumerate() {
        if !is_tmux(word) {
            continue;
        }
        let end = words[at + 1..]
            .iter()
            .position(|next| LINE_ENDS.contains(&next.as_str()))
            .map_or(words.len(), |len| at + 1 + len);
        let line = &words[at + 1..end];
        let (landing, rest) = landing_of(line);
        if landing == Landing::Named || !kills(rest) {
            continue;
        }
        let reason = match landing {
            Landing::Unnamed => msg!(
                "guard.tmux.unnamed",
                "tmux の kill-server / kill-session を、対象の socket を指定せずに実行することは禁止（`-S` も `-L` も無いと、ペインの中では `$TMUX` が優先され、ユーザの tmux のサーバの全セッションが終了する。\
                 `TMUX_TMPDIR` を前に付けても、`env -i` を通しても同じ）。\
                 自分が起動した使い捨てのサーバなら、`tmux -S <socket> list-sessions` で対象を確認してから、`tmux -S <socket> kill-server` を実行する（`-L <名前>` でもよい）。\
                 ユーザのサーバは、ユーザが自分で終了する。検出したコマンド: {command}",
                command = command
            ),
            _ => msg!(
                "guard.tmux.users",
                "tmux の kill-server / kill-session がユーザの tmux のサーバの socket を指定しているので、禁止（`-L default`・空の値・`/tmp/tmux-<uid>/` の直下の path・変数 `$TMUX`）。\
                 自分が起動した使い捨てのサーバの socket を `-S <socket>` で指定する。ユーザのサーバは、ユーザが自分で終了する。検出したコマンド: {command}",
                command = command
            ),
        };
        return guard.deny(reason);
    }
    Ok(())
}

/// `tmux` by name or by path (`/usr/bin/tmux`).
fn is_tmux(word: &str) -> bool {
    word == "tmux" || word.ends_with("/tmux")
}

/// Reads the global flags of a tmux line and returns where the line lands and the words after the flags (the commands).
/// `-S` wins over `-L`, as in tmux. A flag cluster (`-uv`) and a value written right after the flag (`-Sx`) are read as
/// getopt reads them.
fn landing_of(line: &[String]) -> (Landing, &[String]) {
    let mut socket: Option<&str> = None;
    let mut label: Option<&str> = None;
    let mut at = 0;
    while let Some(word) = line.get(at) {
        let Some(flags) = word.strip_prefix('-').filter(|flags| !flags.is_empty()) else {
            break;
        };
        at += 1;
        for (offset, flag) in flags.char_indices() {
            if !WITH_VALUE.contains(&flag) {
                continue;
            }
            let attached = &flags[offset + flag.len_utf8()..];
            let value = if attached.is_empty() {
                let value = line.get(at).map_or("", String::as_str);
                at += 1;
                value
            } else {
                attached
            };
            match flag {
                'S' => socket = Some(value),
                'L' => label = Some(value),
                _ => {}
            }
            break;
        }
    }
    let rest = &line[at.min(line.len())..];
    let landing = match (socket, label) {
        (Some(path), _) if names_users_socket(path) => Landing::Users,
        (Some(_), _) => Landing::Named,
        (None, Some(name)) if name.is_empty() || name == "default" => Landing::Users,
        (None, Some(_)) => Landing::Named,
        (None, None) => Landing::Unnamed,
    };
    (landing, rest)
}

/// Whether the commands (separated by `;`, or by a word that ends with `;`) include one that ends a server or a session.
fn kills(commands: &[String]) -> bool {
    let mut head = true;
    for word in commands {
        let (text, separator) = match word.strip_suffix(';') {
            Some(text) => (text, true),
            None => (word.as_str(), false),
        };
        if head && !text.is_empty() && names_killing(text) {
            return true;
        }
        head = separator;
    }
    false
}

/// Whether the word is a subcommand in `KILLING`, or an unambiguous prefix of one (as tmux reads it).
fn names_killing(word: &str) -> bool {
    word.len() >= SHORTEST_PREFIX && KILLING.iter().any(|full| full.starts_with(word))
}

/// Whether the text of `-S <path>` shows the socket is the user's: empty, directly under `/tmp/tmux-<uid>/`, or a value
/// naming the variable `$TMUX`. A path under another directory (`/tmp/x/tmux-1000/default`, where `TMUX_TMPDIR=/tmp/x`
/// puts the socket of an isolated server) is not the default location.
fn names_users_socket(path: &str) -> bool {
    path.trim().is_empty() || in_default_directory(path) || names_tmux_variable(path)
}

fn in_default_directory(path: &str) -> bool {
    let Some(rest) = path.strip_prefix("/tmp/tmux-") else {
        return false;
    };
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    digits > 0 && rest[digits..].starts_with('/')
}

/// Whether the text refers to the variable `TMUX` (`$TMUX`, `${TMUX}`), not another name that begins with it.
fn names_tmux_variable(text: &str) -> bool {
    text.match_indices('$').any(|(at, _)| {
        let rest = &text[at + 1..];
        let rest = rest.strip_prefix('{').unwrap_or(rest);
        rest.strip_prefix("TMUX")
            .is_some_and(|after| !after.starts_with(|next: char| next.is_alphanumeric() || next == '_'))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hooks::guard::common::Decision;

    fn decide(command: &str) -> &'static str {
        match check_tmux_kill(&Guard::for_test(&[]), command) {
            Err(Decision::Deny(_)) => "deny",
            Err(Decision::Ask(_)) => "ask",
            Ok(()) => "allow",
        }
    }

    #[test]
    fn socket_not_named_is_denied() {
        for command in [
            "tmux kill-server",
            "tmux kill-session -t m",
            "TMUX_TMPDIR=/tmp/x tmux kill-server",
            "iso tmux kill-server",
            "env -i HOME=/tmp/h TMUX_TMPDIR=/tmp/x tmux kill-server",
            "command tmux kill-server",
            "/usr/bin/tmux kill-server",
            "tmux -u kill-server",
            "tmux -f /dev/null kill-server",
            "tmux kill-ser",
            "tmux kill-ses -t m",
            "tmux list-sessions \\; kill-server",
            "tmux list-sessions ';' kill-server",
            "tmux list-sessions\\; kill-server",
            "tmux list-sessions; tmux kill-server",
            "tmux -S /tmp/x/s list-sessions && tmux kill-server",
            // Known false positive: `tmux` as an argument, then a shell `;` and a kill word. The shell turns `\;` and `;`
            // into the same word, so the two cannot be told apart.
            "echo tmux; kill-server",
        ] {
            assert_eq!(decide(command), "deny", "{command}");
        }
    }

    #[test]
    fn socket_named_by_the_user_is_denied() {
        for command in [
            "tmux -L default kill-server",
            "tmux -Ldefault kill-server",
            "tmux -L '' kill-server",
            "tmux -S '' kill-server",
            "tmux -S /tmp/tmux-1000/default kill-server",
            "iso tmux -S /tmp/tmux-1000/default kill-session -t m",
            "tmux -S \"$TMUX\" kill-server",
            "tmux -S ${TMUX} kill-server",
            "tmux -S /tmp/x/s -S /tmp/tmux-1000/default kill-server",
        ] {
            assert_eq!(decide(command), "deny", "{command}");
        }
    }

    #[test]
    fn socket_named_elsewhere_is_allowed() {
        for command in [
            "tmux -S /tmp/isolated-tmux.Ep5bFB/tmux-1000/default kill-server",
            "tmux -S /tmp/x/s kill-server",
            "tmux -S \"$ISO_SOCK\" kill-server",
            "tmux -S $TMUX_TMPDIR/s kill-server",
            "tmux -Sx kill-server",
            "tmux -u -S /tmp/x/s kill-server",
            "tmux -uS /tmp/x/s kill-session -t m",
            "tmux -L mine kill-server",
            "iso tmux -S /tmp/x/s kill-server",
            "tmux -S /tmp/x/s list-sessions \\; kill-server",
            "tmux -L default -S /tmp/x/s kill-server",
        ] {
            assert_eq!(decide(command), "allow", "{command}");
        }
    }

    #[test]
    fn other_commands_are_allowed() {
        for command in [
            "tmux list-sessions",
            "tmux new-session -d -s m",
            "tmux kill-window -t m:1",
            "tmux kill-pane -t %3",
            "tmux kill-se",
            "tmux send-keys -t m 'kill-server' Enter",
            "tmux -S /tmp/x/s send-keys -t m kill-server Enter",
            "tmux list-sessions; echo kill-server",
            "git commit -m 'tmux kill-server'",
            "harness stop",
            "harness restart --new",
            "tmux \"unterminated kill-server",
        ] {
            assert_eq!(decide(command), "allow", "{command}");
        }
    }
}
