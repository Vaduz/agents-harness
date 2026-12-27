//! Whether the Claude above `message-wait` is a non-interactive run (`claude -p`), which ends when the hook ends, so the hook must not wait
//! (→ docs/decisions/message.md#claude-の非対話の実行では待つ-hook-は保留を-1-回だけ探して終わる).

/// What the hook sees of the Claude above it.
pub struct Seen<'a> {
    /// `CLAUDE_CODE_ENTRYPOINT` in the hook's environment.
    pub entrypoint: Option<&'a str>,
    /// `CLAUDE_CODE_SESSION_ATTENDED` in the hook's environment.
    pub attended: Option<&'a str>,
    /// The argv of the claude process. Empty when it cannot be read (no `/proc`, or no claude found above the hook).
    pub argv: &'a [String],
    /// Whether the standard output of the claude process is a terminal. None when it cannot be read.
    pub stdout_terminal: Option<bool>,
}

/// True only when every sign says so. **Anything missing or different is false**, so the hook waits: a wrong true stops waking an interactive or a long-lived session, a wrong false only makes a run end late.
///
/// The two variables are not enough alone: an interactive session keeps an `entrypoint` it inherited from a `-p` run, and a `--bg` session whose service was started from a `-p` environment has both
/// (measured with claude 2.1.358). Neither has `-p`, and both write to a terminal. A session fed with `--input-format stream-json` stays open between turns for its driver, and one started with `--sdk-url` is a Remote Control
/// session a person talks to, so both are waited for.
pub fn is_noninteractive(seen: &Seen<'_>) -> bool {
    if seen.entrypoint != Some("sdk-cli") || seen.attended != Some("0") || seen.argv.is_empty() {
        return false;
    }
    // What follows `--` is the prompt, not a flag.
    let flags: Vec<&str> = seen
        .argv
        .iter()
        .map(String::as_str)
        .take_while(|arg| *arg != "--")
        .collect();
    let stream_input = flags.contains(&"--input-format=stream-json")
        || flags.windows(2).any(|pair| pair == ["--input-format", "stream-json"]);
    // A Remote Control worker process: a person talks to it between turns.
    let remote_control = flags
        .iter()
        .any(|arg| *arg == "--sdk-url" || arg.starts_with("--sdk-url="));
    let print = flags.iter().any(|arg| *arg == "-p" || *arg == "--print");
    !stream_input && !remote_control && (print || seen.stdout_terminal == Some(false))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_print_run_with_every_sign_is_non_interactive() {
        const SDK: Option<&str> = Some("sdk-cli");
        const NO: Option<&str> = Some("0");
        const TTY: Option<bool> = Some(true);
        const PIPE: Option<bool> = Some(false);
        // (entrypoint, attended, argv, stdout is a terminal, non-interactive)
        type Row = (
            Option<&'static str>,
            Option<&'static str>,
            &'static [&'static str],
            Option<bool>,
            bool,
        );
        let rows: &[Row] = &[
            // `-p` with a prompt, at a terminal or in a pipe; `--print`.
            (SDK, NO, &["claude", "-p", "hi"], TTY, true),
            (SDK, NO, &["claude", "-p", "hi"], PIPE, true),
            (SDK, NO, &["claude", "--print", "hi"], None, true),
            // Piped input without `-p`. The same argv at a terminal waits.
            (SDK, NO, &["claude", "--model", "haiku"], PIPE, true),
            (SDK, NO, &["claude", "--model", "haiku"], TTY, false),
            (SDK, NO, &["claude", "--model", "haiku"], None, false),
            // A driver keeps a stream-json input session open, in either spelling. Another input format, and the words after `--`, do not.
            (SDK, NO, &["claude", "-p", "--input-format", "stream-json"], PIPE, false),
            (SDK, NO, &["claude", "-p", "--input-format=stream-json"], PIPE, false),
            (SDK, NO, &["claude", "-p", "--input-format", "text", "hi"], PIPE, true),
            (
                SDK,
                NO,
                &["claude", "-p", "--", "--input-format=stream-json"],
                PIPE,
                true,
            ),
            // A Remote Control worker, in either spelling. The word after `--` is the prompt.
            (SDK, NO, &["claude", "-p", "--sdk-url", "wss://example"], PIPE, false),
            (SDK, NO, &["claude", "-p", "--sdk-url=wss://example"], PIPE, false),
            (SDK, NO, &["claude", "-p", "--", "--sdk-url"], PIPE, true),
            // An interactive session that inherited the variables of a `-p` run.
            (SDK, Some("1"), &["claude"], TTY, false),
            // `--bg` from a `-p` environment.
            (SDK, NO, &["claude bg-spare", "--bg-spare", "x.sock"], TTY, false),
            // Another entrypoint (an ordinary session, an SDK host), and each variable missing.
            (Some("cli"), NO, &["claude", "-p", "hi"], PIPE, false),
            (Some("sdk-ts"), NO, &["claude", "-p", "hi"], PIPE, false),
            (None, NO, &["claude", "-p", "hi"], PIPE, false),
            (SDK, None, &["claude", "-p", "hi"], PIPE, false),
            // argv that cannot be read: a standard output that is not a terminal is not enough.
            (SDK, NO, &[], PIPE, false),
            (SDK, NO, &[], None, false),
        ];
        for (entrypoint, attended, argv, stdout_terminal, want) in rows {
            let argv: Vec<String> = argv.iter().map(|arg| (*arg).to_string()).collect();
            let got = is_noninteractive(&Seen {
                entrypoint: *entrypoint,
                attended: *attended,
                argv: &argv,
                stdout_terminal: *stdout_terminal,
            });
            assert_eq!(got, *want, "{entrypoint:?} {attended:?} {argv:?} {stdout_terminal:?}");
        }
    }
}
