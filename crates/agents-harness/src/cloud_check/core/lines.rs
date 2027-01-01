//! The lines that ask a cloud session for a run: what it is sent, and what the Organizer types to send it (→ docs/decisions/tasks.md#pr-のチェックはクラウドのセッションで実行し印と-digest-の付いた結果を読む). No disk, no process.

use crate::i18n::Lang;
use crate::msg_in;
use crate::pyshlex::{join, quote};

/// The file the runner writes and the cloud session posts. The nonce is new for every request, so a file of an earlier run on the same machine is never posted for it.
pub fn out_path(nonce: &str) -> String {
    format!("/tmp/harness-cloud-check-{nonce}.md")
}

pub struct Run<'a> {
    /// The path of the bootstrap from the root of the repository.
    pub bootstrap: &'a str,
    pub default_branch: &'a str,
    pub pr: u64,
    pub commit: &'a str,
    pub nonce: &'a str,
    pub steps: &'a [String],
}

/// The first command: the runner is built from the default branch, so the commit under check cannot change it.
pub fn run_line(run: &Run) -> String {
    let mut args = vec![
        run.bootstrap.to_string(),
        "cloud-check".to_string(),
        "run".to_string(),
        "--pr".to_string(),
        run.pr.to_string(),
        "--commit".to_string(),
        run.commit.to_string(),
        "--nonce".to_string(),
        run.nonce.to_string(),
    ];
    for step in run.steps {
        args.push("--step".to_string());
        args.push(step.clone());
    }
    let default = run.default_branch;
    format!(
        "git fetch -q origin {} && git checkout -q --detach {} && {}",
        quote(default),
        quote(&format!("origin/{default}")),
        join(&args)
    )
}

/// The second command, on a call of its own: the guard stops a line that writes the body file and posts it.
pub fn post_line(pr: u64, nonce: &str) -> String {
    format!(
        "gh api repos/{{owner}}/{{repo}}/issues/{pr}/comments -F body=@{}",
        out_path(nonce)
    )
}

pub fn prompt(lang: Lang, run: &str, post: &str) -> String {
    msg_in!(
        lang,
        "cloud_check.prompt",
        "Pull request のチェックを実行してください。下の 2 つのコマンドを、Bash の呼び出し 1 回につき 1 つずつ、書いたとおりに実行します。ほかは何も変えず、何も直さず、GitHub には 2 番目のコマンド以外を書きません。
1. run_in_background を true にして実行します。
{run}
2. 1 番目が終わった後に（終了コードが何でも）実行します。
{post}",
        run = run,
        post = post
    )
}

/// The arguments of `claude` that start a cloud session with its first message.
pub fn start_args<'a>(text: &'a str, name: &'a str) -> [&'a str; 6] {
    ["--cloud", text, "--name", name, "--model", "sonnet"]
}

/// The command that starts a session once. It needs a terminal, which `script` gives; the first message asks for nothing, so that no command of a run goes through the quoting of two shells.
pub fn start_command(name: &str) -> String {
    let mut args = vec!["claude".to_string()];
    args.extend(start_args("Wait for the next message. Do nothing else.", name).map(str::to_string));
    format!(
        "env -u CLAUDECODE script -qec {} /dev/null </dev/null",
        quote(&join(&args))
    )
}

/// `text` without the control sequences a program writes to a terminal.
pub fn plain(text: &str) -> String {
    let sequences = regex::Regex::new(r"\x1b\[[0-?]*[ -/]*[@-~]|\r").expect("regex");
    sequences.replace_all(text, "").into_owned()
}

/// The View address of the session in what `claude --cloud` printed, and its id.
pub fn view_address(output: &str) -> Option<(String, String)> {
    let found = regex::Regex::new(r"https://claude\.ai/code/session_[A-Za-z0-9]+").expect("regex");
    let address = found.find(&plain(output))?.as_str().to_string();
    let id = session_id(&address)?;
    Some((address, id))
}

pub fn send_command(prompt: &str, session: &str) -> String {
    format!(
        "claude -p {} --cloud {} --output-format json </dev/null",
        quote(prompt),
        quote(session)
    )
}

/// The id of a session in what was given: the id itself or its View address.
pub fn session_id(given: &str) -> Option<String> {
    let found = regex::Regex::new(r"session_[A-Za-z0-9]+").expect("regex");
    found.find(given).map(|id| id.as_str().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONCE: &str = "0123456789abcdef";

    #[test]
    fn the_run_line_keeps_every_step_one_word_and_starts_from_the_default_branch() {
        let steps = vec!["cd tests && bun install".to_string(), "echo 'a b'".to_string()];
        let line = run_line(&Run {
            bootstrap: "bin/bootstrap",
            default_branch: "main",
            pr: 7,
            commit: "abc",
            nonce: NONCE,
            steps: &steps,
        });
        let words = crate::pyshlex::split(&line).unwrap();
        assert!(line.starts_with("git fetch -q origin main && git checkout -q --detach origin/main && bin/bootstrap cloud-check run --pr 7 --commit abc"), "{line}");
        for step in &steps {
            assert!(words.contains(step), "{step}: {words:?}");
        }
    }

    #[test]
    fn the_post_line_posts_the_file_of_this_nonce() {
        let line = post_line(7, NONCE);
        assert_eq!(
            line,
            format!("gh api repos/{{owner}}/{{repo}}/issues/7/comments -F body=@/tmp/harness-cloud-check-{NONCE}.md")
        );
    }

    #[test]
    fn the_send_command_gives_the_prompt_as_one_word() {
        // Passing example: a prompt with quotes and line breaks comes back whole when the shell words are read.
        let prompt = "run this:\n git checkout 'x y'";
        let words = crate::pyshlex::split(&send_command(prompt, "session_abc123")).unwrap();
        assert_eq!(words[2], prompt);
        assert_eq!(words[4], "session_abc123");
        assert!(crate::pyshlex::split(&start_command("cloud-check-site")).is_ok());
    }

    #[test]
    fn the_view_address_is_read_through_what_a_terminal_writes() {
        // Passing example: colour codes, a carriage return and a query around the address.
        let output =
            "Created cloud session: x\r\nView: \x1b[34mhttps://claude.ai/code/session_01Ab\x1b[0m?from=cli\r\n";
        assert_eq!(
            view_address(output),
            Some((
                "https://claude.ai/code/session_01Ab".to_string(),
                "session_01Ab".to_string()
            ))
        );
        // Failing examples: nothing printed, an id with no address, the address of the sign-in.
        assert_eq!(view_address(""), None);
        assert_eq!(view_address("claude --teleport session_01Ab"), None);
        assert_eq!(view_address("open https://claude.ai/code"), None);
    }

    #[test]
    fn a_session_is_read_from_an_id_or_an_address() {
        // Passing examples: the id, the View address. Failing examples: a word with no id, the three words of another id.
        assert_eq!(session_id("session_01Ab").as_deref(), Some("session_01Ab"));
        assert_eq!(
            session_id("https://claude.ai/code/session_01Ab?from=cli&m=0").as_deref(),
            Some("session_01Ab")
        );
        assert_eq!(session_id("cse_01Ab"), None);
        assert_eq!(session_id("my session"), None);
    }
}
