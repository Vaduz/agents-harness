//! A live `claude` that wrote no session record. Pure.
//!
//! The rows of the session table are built from `~/.claude/sessions/<pid>.json`, which the CLI writes for a session it considers its own. It does not always write one: a session started by
//! another Claude Code session inherits `CLAUDE_CODE_CHILD_SESSION`, and then transcript saving is off and no record appears. The process is running, answering prompts, and spending the same quota
//! as any other, so it gets a row, with **empty cells rather than invented ones**: without the record there is no model, no context figure, no idle time, and no version.
//! Under-reporting is the worse failure here, on a machine where agents start agents.
//!
//! The criterion for "a `claude` process" differs from `is_claude_command` of the recorded side on purpose: this one
//! takes the **basename of the first word** (`claude`, or a full path ending in `claude`), so the versioned binary a background session execs (`…/claude/versions/2.1.267`, whose last
//! segment is the version) is **not** an unrecorded session here, while `is_live_session` accepts it for a recorded one. A background session that wrote no record is therefore not listed.
//!
//! One narrowing, decided later and not a change of this decision: an unrecorded row whose process has a `HOME` other than the reader's belongs to another environment (a test's fake agent, an isolated measurement) and
//! is left out of the list, and so is one whose process ended while the list was being read. What cannot be told of a living process stays listed (→ docs/decisions/events.md#セッションの一覧はプロセスの-home-が違う走査の行を除き分からないものは載せる).

use crate::session_status::Status;
use crate::watch::core::types::session::AgentSessionRow;

/// The subcommands that make a `claude` process not an interactive session.
///
/// The two that matter are the ones the watcher runs itself: `claude -p "hi"` opens a quota window and `claude update` installs a release. Counting either as an agent session would put the watcher's
/// own work in the table. The rest are listed because they are the same kind of thing: a command that runs and exits, not a session someone is in.
const NOT_A_SESSION: [&str; 8] = [
    "update",
    "mcp",
    "doctor",
    "config",
    "install",
    "plugin",
    "setup-token",
    "migrate-installer",
];

/// What the text of a command line settles about whether it is an interactive `claude` session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextVerdict {
    /// An interactive session.
    Session,
    /// Not one: another program, a one-shot subcommand.
    NotSession,
    /// A print word is in the text, and the text cannot tell a flag from a word inside an option's value (a role prompt, a tool pattern, a prompt): `ps` joins the arguments with spaces, so the borders are lost.
    /// The caller reads the arguments of the process and asks `is_interactive_claude_argv`.
    CannotTell,
}

fn is_print_word(word: &str) -> bool {
    word == "-p" || word == "--print" || word.starts_with("--print=")
}

/// The first test, on the text of the command line: the basename of the first word decides which program it is, so a full path works; a known subcommand **as the first argument** means no; no print word anywhere means yes.
/// `claude --model update` is a session that chose a model, and only `claude update` is the updater. A print word makes the answer `CannotTell`.
///
/// No `Vec` of the words: a command line holds a whole role prompt, and this runs for every process at every sample.
pub fn judge_claude_command_text(command: &str) -> TextVerdict {
    let mut words = command.split_whitespace();
    let Some(head) = words.next() else {
        return TextVerdict::NotSession;
    };
    if head.rsplit('/').next() != Some("claude") {
        return TextVerdict::NotSession;
    }
    let first = words.clone().next();
    if first.is_some_and(|first| NOT_A_SESSION.contains(&first)) {
        return TextVerdict::NotSession;
    }
    if words.any(is_print_word) {
        TextVerdict::CannotTell
    } else {
        TextVerdict::Session
    }
}

/// Whether the arguments of a process (`/proc/<pid>/cmdline`, borders kept) are an interactive `claude` session. A print flag is an argument that **is** `-p` or `--print`, or starts with `--print=`: a role prompt,
/// a tool pattern or a prompt is one argument, so a word inside it is not read. The program and the subcommand rules are those of the text.
pub fn is_interactive_claude_argv(argv: &[String]) -> bool {
    let Some(head) = argv.first() else {
        return false;
    };
    if head.rsplit('/').next() != Some("claude") {
        return false;
    }
    if argv.get(1).is_some_and(|first| NOT_A_SESSION.contains(&first.as_str())) {
        return false;
    }
    !argv[1..].iter().any(|arg| is_print_word(arg))
}

/// The answer from the text alone, for a process whose arguments cannot be read (no `/proc`, as on macOS, or it ended in between). Where the text cannot tell, a print word **before** a system-prompt option is a flag,
/// and the rest of the line after `--append-system-prompt` or `--system-prompt` is read as that option's value. The limit: a one-shot that puts its print flag after such an option is read as a session.
pub fn is_interactive_claude_command(command: &str) -> bool {
    match judge_claude_command_text(command) {
        TextVerdict::Session => true,
        TextVerdict::NotSession => false,
        TextVerdict::CannotTell => !command
            .split_whitespace()
            .take_while(|word| *word != "--append-system-prompt" && *word != "--system-prompt")
            .any(is_print_word),
    }
}

/// The working tree's name: the last segment of the cwd, the same unit every other row uses. `-` when the cwd is unknown.
fn tree_of_cwd(cwd: Option<&str>) -> String {
    match cwd {
        None => "-".to_string(),
        Some(cwd) => super::claude::tree_label(cwd),
    }
}

/// What `io` found out about the process.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unrecorded {
    pub pid: u32,
    pub cwd: Option<String>,
    pub started_seconds_ago: Option<u64>,
    pub is_self: bool,
    pub role: Option<String>,
}

/// The row for one such process. Everything the record would have carried is left None, and `unrecorded` tells the renderer to leave those cells empty rather than dashed.
/// There is no session id, so there is nothing to type back into a pane: no pane and no resume line, in tmux or not.
pub fn unrecorded_session_row(found: Unrecorded) -> AgentSessionRow {
    AgentSessionRow {
        pid: found.pid,
        agent: "claude".to_string(),
        name: format!("(no record) pid {}", found.pid),
        tree: tree_of_cwd(found.cwd.as_deref()),
        cwd: found.cwd.unwrap_or_default(),
        session_id: None,
        role: found.role,
        status: Status::NoRecord,
        model: None,
        context_tokens: None,
        idle_seconds: None,
        status_at_ms: None,
        version: None,
        is_self: found.is_self,
        pane: None,
        restartable: false,
        unrecorded: true,
        started_seconds_ago: found.started_seconds_ago,
        resume: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_interactive_command_is_told_from_a_one_shot_one() {
        let cases = [
            ("a bare claude", "claude", true),
            ("a full path", "/home/user/.local/bin/claude", true),
            (
                "a resumed session",
                "claude --resume 4d717cc5-942a-496a-a5e8-1e44c364bf66",
                true,
            ),
            ("a model chosen on the command line", "claude --model opus-5", true),
            // Failing example for the row above: the same model flag without the print flag is a session someone is in.
            ("the cheapest model chosen for a session", "claude --model haiku", true),
            // The two rows this filter exists for: the watcher runs both of these itself.
            ("the message that opens a quota window", "claude -p hi", false),
            // The argv the watcher sends today carries the model and setting flags in front of the prompt; the print flag still decides, wherever it stands.
            (
                "the message as sent, with the cheapest model named",
                "claude -p --setting-sources user --model haiku hi",
                false,
            ),
            (
                "the same, as a full path",
                "/home/user/.local/bin/claude -p --setting-sources user --model haiku hi",
                false,
            ),
            ("the same, written out", "claude --print hi", false),
            ("the same, with an equals", "claude --print=hi", false),
            ("an update the watcher started", "claude update", false),
            ("another one-shot subcommand", "claude doctor", false),
            ("mcp management", "claude mcp list", false),
            // A flag's value is not a subcommand.
            (
                "a flag whose value looks like a subcommand",
                "claude --model update",
                true,
            ),
            ("something else entirely", "node server.mjs", false),
            ("a program whose name merely ends in claude", "notclaude", false),
            ("nothing at all", "", false),
            // The versioned binary is not an unrecorded session here (see the module note).
            (
                "the versioned binary a background session execs",
                "/home/user/.local/share/claude/versions/2.1.267 --session-id 8bccdc61",
                false,
            ),
        ];
        for (name, command, expected) in cases {
            assert_eq!(is_interactive_claude_command(command), expected, "{name}");
        }
    }

    const ORGANIZER_TEXT: &str = "tmux capture-pane -p -t %3 and --print and --print=x";

    #[test]
    fn the_text_settles_what_it_can_and_says_when_it_cannot() {
        let cases = [
            ("a bare claude", "claude", TextVerdict::Session),
            ("a model chosen", "claude --model update", TextVerdict::Session),
            ("an update", "claude update", TextVerdict::NotSession),
            ("another program", "node -p x", TextVerdict::NotSession),
            ("a print flag", "claude -p hi", TextVerdict::CannotTell),
            (
                "a print word in a role prompt",
                "claude --append-system-prompt run tmux capture-pane -p -t x",
                TextVerdict::CannotTell,
            ),
            ("an equals form", "claude --print=hi", TextVerdict::CannotTell),
        ];
        for (name, command, expected) in cases {
            assert_eq!(judge_claude_command_text(command), expected, "{name}");
        }
    }

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_string()).collect()
    }

    #[test]
    fn the_arguments_tell_a_flag_from_a_word_inside_a_value() {
        let cases: [(&str, Vec<String>, bool); 14] = [
            (
                "a role prompt holding -p, --print and --print=x",
                args(&["claude", "--append-system-prompt", ORGANIZER_TEXT]),
                true,
            ),
            (
                "the same with -p as its own argument before the option",
                args(&["claude", "-p", "--append-system-prompt", ORGANIZER_TEXT]),
                false,
            ),
            (
                "the same with -p as its own argument after the option",
                args(&["claude", "--append-system-prompt", ORGANIZER_TEXT, "-p", "hi"]),
                false,
            ),
            ("--print as its own argument", args(&["claude", "--print", "hi"]), false),
            (
                "--print=x as its own argument",
                args(&["claude", "--print=x", "hi"]),
                false,
            ),
            (
                "a tool pattern holding -p",
                args(&["claude", "--allowedTools", "Bash(tmux capture-pane -p:*)"]),
                true,
            ),
            (
                "the same pattern with the flag as its own argument",
                args(&["claude", "-p", "--allowedTools", "Bash(tmux capture-pane -p:*)"]),
                false,
            ),
            (
                "a prompt argument holding -p",
                args(&["claude", "fix the -p flag"]),
                true,
            ),
            (
                "the same prompt with the flag as its own argument",
                args(&["claude", "-p", "fix the -p flag"]),
                false,
            ),
            ("a model named update", args(&["claude", "--model", "update"]), true),
            ("the updater", args(&["claude", "update"]), false),
            ("a full path", args(&["/home/u/.local/bin/claude"]), true),
            ("another program", args(&["node", "x.mjs"]), false),
            ("no arguments", Vec::new(), false),
        ];
        for (name, argv, expected) in cases {
            assert_eq!(is_interactive_claude_argv(&argv), expected, "{name}");
        }
    }

    #[test]
    fn without_arguments_the_text_falls_back_on_the_position_of_the_print_word() {
        let cases = [
            (
                "a print word inside a role prompt",
                "claude --append-system-prompt run tmux capture-pane -p -t x",
                true,
            ),
            (
                "the same for the other prompt option",
                "claude --system-prompt a --print b",
                true,
            ),
            (
                "the print flag before the option",
                "claude -p --append-system-prompt a b",
                false,
            ),
            (
                "a print flag with no prompt option",
                "claude -p --setting-sources user --model haiku hi",
                false,
            ),
            // The limit: the flag after the prompt option cannot be told from a word of its value.
            (
                "the print flag after the option",
                "claude --append-system-prompt a b -p hi",
                true,
            ),
        ];
        for (name, command, expected) in cases {
            assert_eq!(is_interactive_claude_command(command), expected, "{name}");
        }
    }

    #[test]
    fn the_tree_is_the_last_segment_or_a_dash() {
        for (cwd, expected) in [
            (Some("/home/user/Code/site"), "site"),
            (Some("/home/user/Code/site/"), "site"),
            (Some("/"), "/"),
            (None, "-"),
        ] {
            assert_eq!(tree_of_cwd(cwd), expected, "{cwd:?}");
        }
    }

    fn found(self_: bool) -> Unrecorded {
        Unrecorded {
            pid: 871_312,
            cwd: Some("/tmp/nw-shot/site".to_string()),
            started_seconds_ago: Some(7200),
            is_self: self_,
            role: None,
        }
    }

    #[test]
    fn the_row_names_the_process_and_leaves_every_unknown_cell_empty() {
        let row = unrecorded_session_row(found(false));
        assert_eq!(
            (
                row.name.as_str(),
                row.tree.as_str(),
                row.agent.as_str(),
                row.status.as_str()
            ),
            ("(no record) pid 871312", "site", "claude", "no record")
        );
        assert_eq!(
            (
                row.model,
                row.context_tokens,
                row.idle_seconds,
                row.version,
                row.status_at_ms
            ),
            (None, None, None, None, None)
        );
        assert!(row.unrecorded);
        assert_eq!(row.started_seconds_ago, Some(7200));
        assert_eq!(row.cwd, "/tmp/nw-shot/site");
    }

    #[test]
    fn the_row_offers_no_way_to_restart_it() {
        // No session id, so nothing to type back, whether or not the process is inside a pane.
        let row = unrecorded_session_row(found(true));
        assert!(row.pane.is_none() && row.resume.is_none() && row.session_id.is_none());
        assert!(row.is_self);
        // A process whose cwd cannot be read keeps a dash for the clone and an empty cwd.
        let blind = unrecorded_session_row(Unrecorded {
            cwd: None,
            ..found(false)
        });
        assert_eq!((blind.tree.as_str(), blind.cwd.as_str()), ("-", ""));
    }
}
