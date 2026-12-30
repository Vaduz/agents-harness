//! How a Codex session was started: the model the config file names, and the model, the profile and the thread id the command line names. All of it is a fallback for what the rollout says.

use std::sync::LazyLock;

use regex::Regex;

static MODEL_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^model\s*=\s*["']([^"']*)["']\s*(?:#.*)?$"#).expect("a valid pattern"));

/// The model a Codex config file names, as the last fallback for a session's model.
///
/// Not a TOML parser, and not trying to be. One key is wanted, the top-level `model`, and the Codex config.toml under the home on a machine that has been used for a while holds project tables, hook state, and
/// connector settings, several of which have a `model` key of their own. Only what precedes the first table header is read, which answers the question exactly and cannot wander into `[tui]` or
/// `[projects."…"]`. A profile is a separate file in codex 0.154.0 (`-p name` layers name.config.toml under the Codex home over the base one), so it is read by the same function against that file.
pub fn codex_config_model(toml: &str) -> Option<String> {
    for raw in toml.lines() {
        let line = raw.trim();
        if line.starts_with('[') {
            return None;
        }
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(found) = MODEL_LINE.captures(line) {
            return Some(found[1].to_string()).filter(|model| !model.is_empty());
        }
    }
    None
}

/// What a `codex` command line names. Both are None when it names neither. This is a fallback, not the answer: the rollout carries the model the session is actually on, and the command line only says
/// what it was asked for at the start.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CodexInvocation {
    /// `-m` / `--model`.
    pub model: Option<String>,
    /// `-p` / `--profile`, which in 0.154.0 layers <name>.config.toml under the Codex home on top of the base config: a whole file, not a table inside one.
    pub profile: Option<String>,
}

/// The value of a flag written either way round (`-m sol`, `-m=sol`), or None.
fn flag_value(words: &[&str], short: &str, long: &str) -> Option<String> {
    for (at, word) in words.iter().enumerate() {
        for flag in [short, long] {
            if *word == flag {
                return words
                    .get(at + 1)
                    .filter(|value| !value.is_empty())
                    .map(|value| (*value).to_string());
            }
            if let Some(value) = word.strip_prefix(flag).and_then(|rest| rest.strip_prefix('='))
                && !value.is_empty()
            {
                return Some(value.to_string());
            }
        }
    }
    None
}

/// Reads a `ps` command column. Split on whitespace, which is what `ps` gives: a model name or a profile name with a space in it would be read short; both are identifiers in practice.
pub fn codex_invocation(command: &str) -> CodexInvocation {
    let words: Vec<&str> = command.split_whitespace().collect();
    CodexInvocation {
        model: flag_value(&words, "-m", "--model"),
        profile: flag_value(&words, "-p", "--profile"),
    }
}

/// Whether a `ps` command column is `codex` itself (`codex` / `codex exec …`). Children like `codex-code-mode-host` are excluded: they would count the same rollout twice.
fn is_codex_command(command: &str) -> bool {
    command.match_indices("codex").any(|(at, word)| {
        let before = command[..at].chars().next_back();
        let after = command[at + word.len()..].chars().next();
        before.is_none_or(|ch| ch == '/') && after.is_none_or(char::is_whitespace)
    })
}

/// Whether a `ps` command column is `codex app-server …`: the daemon a terminal talks to (and its helpers such as `app-server daemon pid-update-loop`). With codex-cli 0.162.1 one daemon runs per Codex home
/// and every terminal of that home connects to it, so it is neither a session nor something to stop or restart for one.
pub fn is_codex_app_server_command(command: &str) -> bool {
    // Pairs of neighbouring words without collecting them: the command line of a session holds a whole role prompt, and this runs for every process at every sample.
    let mut words = command.split_whitespace();
    let mut previous = words.next();
    words.any(|word| {
        let found =
            previous.is_some_and(|before| (before == "codex" || before.ends_with("/codex")) && word == "app-server");
        previous = Some(word);
        found
    })
}

/// Whether a `ps` command column is a terminal's `codex` (not its `app-server`). This is what a session row, a stop, and a restart are about.
pub fn is_codex_terminal_command(command: &str) -> bool {
    is_codex_command(command) && !is_codex_app_server_command(command)
}

/// The thread id after `resume` on a `ps` command column, or None (`codex resume <id>`; a word that is a flag is not an id).
pub fn codex_resume_id(command: &str) -> Option<String> {
    let mut words = command.split_whitespace();
    let mut previous = words.next();
    words.find_map(|word| {
        let found = previous
            .filter(|before| *before == "resume" && !word.starts_with('-'))
            .map(|_| word.to_string());
        previous = Some(word);
        found
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_config_model_is_only_the_top_level_one() {
        let cases: [(&str, &str, Option<&str>); 13] = [
            ("the key on its own", "model = \"gpt-6-astra\"\n", Some("gpt-6-astra")),
            ("single quotes", "model = 'gpt-6-astra'\n", Some("gpt-6-astra")),
            (
                "no spaces around the equals",
                "model=\"gpt-6-astra\"\n",
                Some("gpt-6-astra"),
            ),
            (
                "leading whitespace",
                "   model = \"gpt-6-astra\"\n",
                Some("gpt-6-astra"),
            ),
            (
                "a trailing comment",
                "model = \"gpt-6-astra\"  # the default\n",
                Some("gpt-6-astra"),
            ),
            (
                "other keys above it",
                "approval_policy = \"on-request\"\nmodel = \"gpt-6-astra\"\n",
                Some("gpt-6-astra"),
            ),
            ("nothing at all", "", None),
            ("a file with no model key", "approval_policy = \"on-request\"\n", None),
            ("a commented-out key", "# model = \"gpt-6-astra\"\n", None),
            // The row this exists for: a table with a `model` key of its own is somebody else's.
            (
                "a model inside a table",
                "approval_policy = \"on-request\"\n\n[tui]\nmodel = \"gpt-4.1\"\n",
                None,
            ),
            (
                "a model inside a project table",
                "[projects.\"/home/user/site\"]\nmodel = \"gpt-4.1\"\n",
                None,
            ),
            (
                "the top-level one still wins over a table below it",
                "model = \"gpt-6-astra\"\n\n[tui]\nmodel = \"gpt-4.1\"\n",
                Some("gpt-6-astra"),
            ),
            ("an empty value", "model = \"\"\n", None),
        ];
        for (name, toml, expected) in cases {
            assert_eq!(codex_config_model(toml).as_deref(), expected, "{name}");
        }
    }

    #[test]
    fn the_command_line_names_a_model_and_a_profile() {
        let cases: [(&str, &str, Option<&str>, Option<&str>); 10] = [
            ("a plain codex", "codex", None, None),
            (
                "the short model flag",
                "codex -m gpt-6-astra",
                Some("gpt-6-astra"),
                None,
            ),
            ("the long one", "codex --model gpt-6-astra", Some("gpt-6-astra"), None),
            (
                "the short one with an equals",
                "codex -m=gpt-6-astra",
                Some("gpt-6-astra"),
                None,
            ),
            (
                "the long one with an equals",
                "codex --model=gpt-6-astra",
                Some("gpt-6-astra"),
                None,
            ),
            ("a profile", "codex -p work", None, Some("work")),
            (
                "both, and a full path to the binary",
                "/home/user/.local/bin/codex --profile work --model gpt-6-astra",
                Some("gpt-6-astra"),
                Some("work"),
            ),
            ("a flag with nothing after it", "codex --model", None, None),
            ("extra spacing", "codex   -m    gpt-6-astra", Some("gpt-6-astra"), None),
            // The word after the flag is the value, wherever else the string mentions one.
            (
                "a prompt that talks about models",
                "codex exec which -m model do you use",
                Some("model"),
                None,
            ),
        ];
        for (name, command, model, profile) in cases {
            assert_eq!(
                codex_invocation(command),
                CodexInvocation {
                    model: model.map(str::to_string),
                    profile: profile.map(str::to_string)
                },
                "{name}"
            );
        }
    }

    #[test]
    fn codex_itself_is_told_from_its_children() {
        // Passing: the program, a full path, an `exec` form. Failing: the helper the program starts, and a program that merely ends in codex.
        for (command, expected) in [
            ("codex", true),
            ("/usr/local/bin/codex resume abc", true),
            ("codex exec hi", true),
            ("codex-code-mode-host", false),
            ("notcodex", false),
            ("node /x/codex-cli.js", false),
        ] {
            assert_eq!(is_codex_command(command), expected, "{command}");
        }
        // The daemon is told from the terminal by the word after `codex`, measured on codex-cli 0.162.1 (2026-10-16): the terminal is plain `codex`, and the daemon and its updater are
        // `…/bin/codex app-server …`. Failing examples are the daemon forms; a prompt that merely contains the word is not one.
        for (command, terminal) in [
            ("codex", true),
            ("codex resume 01a1 -c developer_instructions=x", true),
            ("codex fix the app-server", true),
            (
                "/home/u/.codex/packages/app-server-daemon/releases/0.162.1/bin/codex app-server --listen unix:// --managed-daemon",
                false,
            ),
            (
                "/home/u/.codex/packages/app-server-daemon/releases/0.162.1/bin/codex app-server daemon pid-update-loop",
                false,
            ),
            ("codex app-server", false),
        ] {
            assert_eq!(is_codex_terminal_command(command), terminal, "{command}");
            assert_eq!(
                is_codex_app_server_command(command),
                !terminal && is_codex_command(command),
                "{command}"
            );
        }
        for (command, expected) in [
            ("codex resume 01a1", Some("01a1")),
            ("codex -m gpt resume 01a1 --last", Some("01a1")),
            ("codex resume --last", None),
            ("codex resume", None),
            ("codex", None),
        ] {
            assert_eq!(codex_resume_id(command).as_deref(), expected, "{command}");
        }
    }
}
