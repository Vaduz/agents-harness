//! The shape of each agent's command line: the flags of the running argv that are dropped when it is reused (and the ones kept), and the launch line typed into the pane
//! (→ docs/decisions/restart.md#restart-は-tmux-に渡して自分を再起動しフラグは動いている-argv-を使い回す). Where the flags to put in the line come from is in `launch_flags`. The line a new pane gets (`for_clone`) is the one place that decides the first input goes only to a new conversation.

use std::path::Path;

use crate::agent_process::base_name;
use crate::launch::{CLAUDE, CODEX};
use crate::msg;
use crate::pyshlex;
use crate::pytext;
use crate::role;

/// Flags that are not reused: those that take a value, and those that do not. The value of `--resume` and `-r` may be omitted.
const DROP_WITH_VALUE: &[&str] = &["--append-system-prompt", "--append-system-prompt-file", "--session-id"];
/// The flags that carry the role prompt: the first input of a launch line stands right after their value.
const ROLE_PROMPT_FLAGS: &[&str] = &["--append-system-prompt", "--append-system-prompt-file"];
const DROP_OPTIONAL_VALUE: &[&str] = &["--resume", "-r"];
const DROP_ALONE: &[&str] = &["--continue", "-c", "--fork-session"];
/// codex flags (from --help of codex-cli 0.157.1). Those that take one value.
const CODEX_WITH_VALUE: &[&str] = &[
    "-c",
    "--config",
    "-m",
    "--model",
    "-p",
    "--profile",
    "-s",
    "--sandbox",
    "-a",
    "--ask-for-approval",
    "-C",
    "--cd",
    "--enable",
    "--disable",
    "--remote",
    "--remote-auth-token-env",
    "--local-provider",
    "--add-dir",
];
/// Those that take any number of values (images attached to the first message). Dropped together with their values.
const CODEX_DROP_VALUES: &[&str] = &["-i", "--image"];
/// codex flags that are not reused (the way of choosing resume).
const CODEX_DROP_ALONE: &[&str] = &["--last", "--all", "--include-non-interactive"];
/// The key of the codex setting that passes the role prompt (`-c developer_instructions=…`).
const CODEX_ROLE_KEY: &str = "developer_instructions";
/// How long, in seconds, the line waits for the lock of the conversation to be released at most (the daemon released it 45 to 54 seconds after its terminal ended in the measurements of 2026-10-16).
const CODEX_WAIT_SECONDS: u32 = 90;
/// The `sh` script that waits until the writer lock of a conversation is free (`$1` the thread id, `$2` the longest wait in seconds, `$3` the sentence printed once when it starts to wait). codex-cli 0.162.1 takes
/// `$CODEX_HOME/thread-writer-locks/<id>.lock` with `flock` for the process that holds the conversation open. A `codex` started with `-c` holds the conversation itself, so it stops with "this conversation is open in
/// another app" while the `codex app-server` daemon of an earlier terminal that connected to it still holds the lock (45 to 54 seconds after that terminal ended). It does not wait where there is no lock file or no `flock`, and it
/// ends with 0 when the limit passes, so a lock held by a live terminal only delays `codex`, which then shows its own prompt. The script is plain `sh`, so it works from any shell the pane runs
/// (→ docs/decisions/restart.md#codex-の再起動は会話の-lock-が放れるのを待つ).
const CODEX_WAIT_TEMPLATE: &str = r#"l="@CODEX_HOME@/thread-writer-locks/$1.lock"; [ -e "$l" ] && command -v flock >/dev/null 2>&1 || exit 0; n=0; while ! flock -n "$l" true; do [ "$n" -ge "$2" ] && exit 0; [ "$n" -eq 0 ] && echo "$3" >&2; n=$((n+1)); sleep 1; done"#;

/// `CODEX_WAIT_TEMPLATE` with the Codex home written the way `host_homes` says it in `sh` (`CODEX_HOME_SH`): the script cannot call the rule because it runs in the shell of the pane, and a test in `host_homes` ties the expression to the rule.
fn codex_wait_script() -> String {
    CODEX_WAIT_TEMPLATE.replace("@CODEX_HOME@", crate::host_homes::CODEX_HOME_SH)
}
/// The line inserted before launching Codex (the user's decision, 2026-09-27).
const CODEX_UPDATE: &str = "codex update";
/// The first prompt a new Codex is started with (`codex … '<prompt>'`). Codex makes no rollout until its first turn, so until then `harness sessions` cannot list it and `harness message send` cannot reach it. Running a first
/// turn that does nothing makes the rollout, and after the turn the session is listed as idle
/// (→ docs/decisions/restart.md#新しく始める-codex-には最初のプロンプトを渡す).
fn codex_first_prompt() -> String {
    msg!(
        "restart.codex_first_prompt",
        "起動の確認です。ツールを使わず、何もせずに、次の指示を待ってください。返答は「待機」の 1 語にしてください。"
    )
}

/// The flags to reuse when restarting, from the argv of the running claude (excluding the leading program name). The flags for the role prompt and for how the conversation continues are
/// dropped (they are attached again when restarting). The `--flag=value` form is also dropped.
fn reused_flags(argv: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut index = 0;
    while index < argv.len() {
        let arg = &argv[index];
        let name = arg.split_once('=').map_or(arg.as_str(), |(name, _)| name);
        index += 1;
        // The first input that a launch line puts right after the role prompt (`launch_line_with`) is a positional argument of the running claude. It is not a flag to reuse: it belongs to the conversation it
        // started, and the new line has its own (or none), so it goes together with the role prompt.
        let after_role = |index: usize| index < argv.len() && !argv[index].starts_with('-');
        let is_role = ROLE_PROMPT_FLAGS.contains(&name);
        if arg.contains('=') && (DROP_WITH_VALUE.contains(&name) || DROP_OPTIONAL_VALUE.contains(&name)) {
            if is_role && after_role(index) {
                index += 1;
            }
            continue;
        }
        if DROP_WITH_VALUE.contains(&name) {
            index += 1;
            if is_role && after_role(index) {
                index += 1;
            }
        } else if DROP_OPTIONAL_VALUE.contains(&name) {
            if index < argv.len() && !argv[index].starts_with('-') {
                index += 1;
            }
        } else if !DROP_ALONE.contains(&name) {
            out.push(arg.clone());
        }
    }
    out
}

/// The flags to reuse when restarting, from the argv of the running codex (excluding the leading program name). The role prompt, the way of choosing resume, and
/// positional arguments are dropped, and the other flags are kept together with their values.
pub(crate) fn codex_reused_flags(argv: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut index = 0;
    while index < argv.len() {
        let arg = &argv[index];
        let (name, attached) = match arg.split_once('=') {
            Some((name, attached)) => (name, Some(attached)),
            None => (arg.as_str(), None),
        };
        index += 1;
        if CODEX_DROP_VALUES.contains(&name) {
            while attached.is_none() && index < argv.len() && !argv[index].starts_with('-') {
                index += 1;
            }
            continue;
        }
        if CODEX_WITH_VALUE.contains(&name) {
            let (value, pair) = if let Some(attached) = attached {
                (attached.to_string(), vec![arg.clone()])
            } else {
                let value = argv.get(index).cloned().unwrap_or_default();
                let mut pair = vec![arg.clone()];
                pair.extend(argv.get(index).cloned());
                index += 1;
                (value, pair)
            };
            let key = value.split_once('=').map_or(value.as_str(), |(key, _)| key);
            if (name == "-c" || name == "--config") && pytext::strip(key) == CODEX_ROLE_KEY {
                continue;
            }
            out.extend(pair);
        } else if arg.starts_with('-') && !CODEX_DROP_ALONE.contains(&name) {
            out.push(arg.clone());
        }
    }
    out
}

/// The part of the agent's argv after the program name. When it was launched as a script (`python3 …/claude …`), the part after the first element that
/// claims to be the agent.
pub fn agent_args(argv: &[String], agent: &str) -> Vec<String> {
    match argv.iter().position(|arg| base_name(arg) == agent) {
        Some(index) => argv[index + 1..].to_vec(),
        None => argv.iter().skip(1).cloned().collect(),
    }
}

/// The launch line typed into the pane's shell (the same form as the launcher's placement). If `session` is empty, a new session is launched.
///
/// codex has `codex update &&` inserted at the head, receives the role prompt by `-c developer_instructions`, and, when continuing, has `resume <id>` appended
/// after it and a wait for the lock of that conversation (`codex_wait_script`) inserted after `codex update`. When starting a new one, the first prompt (`codex_first_prompt`) is appended last as the positional argument.
/// `AGENT_ROLE` is placed before the second codex (a shell prefix applies to only one command;
/// → docs/decisions/restart.md#codex-のペインは-codex-update-を挟んで起動する).
pub fn launch_line(role: &str, flags: &[String], session: &str, role_file: &str, agent: &str) -> String {
    launch_line_with(role, flags, session, role_file, agent, None)
}

/// `launch_line`, with the first input of a new conversation (`first`: the sentence made from a task being worked → docs/decisions/restart.md#作業中の担当を持つ-clone-の新しい会話には担当を言う最初の入力を渡す).
/// It is used only when `session` is empty (a continued conversation already has its history and needs none). Claude gets it as the positional argument after the role prompt, so that no flag with several values takes it;
/// Codex gets it in place of the first prompt that does nothing (`codex_first_prompt`), because the first turn then does the work, and still makes the rollout.
fn launch_line_with(
    role: &str,
    flags: &[String],
    session: &str,
    role_file: &str,
    agent: &str,
    first: Option<&str>,
) -> String {
    let first = first.filter(|_| session.is_empty());
    let joined = if flags.is_empty() {
        String::new()
    } else {
        format!(" {}", pyshlex::join(flags))
    };
    if agent == CODEX {
        let (resume, wait) = if session.is_empty() {
            (
                format!(
                    " {}",
                    pyshlex::quote(&first.map_or_else(codex_first_prompt, str::to_string))
                ),
                String::new(),
            )
        } else {
            let sentence = msg!(
                "restart.waiting_lock",
                "codex の daemon が会話 {session} を解放するのを待っている",
                session = session
            );
            (
                format!(" resume {}", pyshlex::quote(session)),
                format!(
                    " && sh -c {} sh {} {CODEX_WAIT_SECONDS} {}",
                    pyshlex::quote(&codex_wait_script()),
                    pyshlex::quote(session),
                    pyshlex::quote(&sentence)
                ),
            )
        };
        return format!(
            "{CODEX_UPDATE}{wait} && {}={} {CODEX}{joined} -c {CODEX_ROLE_KEY}=\"$(cat {})\"{resume}",
            role::ENV,
            pyshlex::quote(role),
            pyshlex::quote(role_file)
        );
    }
    let resume = if session.is_empty() {
        String::new()
    } else {
        format!(" --resume {}", pyshlex::quote(session))
    };
    let input = first.map_or_else(String::new, |text| format!(" {}", pyshlex::quote(text)));
    format!(
        "{}={} {CLAUDE}{joined}{resume} --append-system-prompt \"$(cat {})\"{input}",
        role::ENV,
        pyshlex::quote(role),
        pyshlex::quote(role_file)
    )
}

/// The launch line of the agent in the clone `root`. `session` is the conversation to continue (empty for a new one); only a new conversation gets the first input made from the task being worked in `root`
/// (→ docs/decisions/restart.md#作業中の担当を持つ-clone-の新しい会話には担当を言う最初の入力を渡す), so a path that always continues never reads it. Every path that starts an agent in a clone that may hold a task
/// (the restart of a pane, `workers open`) goes through this one choice.
pub fn for_clone(role: &str, flags: &[String], session: &str, role_file: &str, agent: &str, root: &Path) -> String {
    line_with_first(role, flags, session, role_file, agent, || {
        crate::tasks::io::clone_task::first_prompt(root)
    })
}

/// `for_clone` with the first input given as a function, so that a test can say what it returns and see whether it was asked. It is asked only for a new conversation (empty `session`). This is a seam for the test; the behaviour is that of `for_clone`.
fn line_with_first(
    role: &str,
    flags: &[String],
    session: &str,
    role_file: &str,
    agent: &str,
    first: impl FnOnce() -> Option<String>,
) -> String {
    let first = if session.is_empty() { first() } else { None };
    launch_line_with(role, flags, session, role_file, agent, first.as_deref())
}

/// The flags of the running agent's argv that can be reused, which are read differently for Codex and for Claude.
pub(crate) fn reused_from_argv(args: &[String], agent: &str) -> Vec<String> {
    if agent == CODEX {
        codex_reused_flags(args)
    } else {
        reused_flags(args)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::test_support::{EVENT_LIMIT, strings};

    #[test]
    fn reused_flags_drop_role_and_session() {
        // (description, claude's argv (after the program name), the flags expected to be reused).
        let rows: &[(&str, &[&str], &[&str])] = &[
            (
                "drops the role prompt",
                &["--model", "opus", "--append-system-prompt", "文"],
                &["--model", "opus"],
            ),
            (
                "drops the role prompt in the = form too",
                &["--append-system-prompt=文", "--model", "opus"],
                &["--model", "opus"],
            ),
            (
                "drops the first input right after the role prompt too (it belongs to the previous conversation)",
                &[
                    "--model",
                    "opus",
                    "--append-system-prompt",
                    "文",
                    "この clone の担当は…",
                    "--effort",
                    "x",
                ],
                &["--model", "opus", "--effort", "x"],
            ),
            (
                "if the role prompt is last, there is nothing after it to drop",
                &["--model", "opus", "--append-system-prompt", "文"],
                &["--model", "opus"],
            ),
            (
                "drops the role prompt file too",
                &["--append-system-prompt-file", "p.md", "--effort", "x"],
                &["--effort", "x"],
            ),
            (
                "drops it together with the conversation id",
                &["--resume", "abc", "--model", "x"],
                &["--model", "x"],
            ),
            (
                "does not carry over an abbreviated or wrong conversation id either (the new line adds back the full id that the harness read)",
                &["--remote-control", "../..", "--resume", "5d22fbf0-...", "--model", "x"],
                &["--remote-control", "../..", "--model", "x"],
            ),
            (
                "drops the --resume=VALUE form too",
                &["--resume=5d22fbf0", "--model", "x"],
                &["--model", "x"],
            ),
            (
                "--resume without a value does not take the next flag as its value",
                &["--resume", "--model", "x"],
                &["--model", "x"],
            ),
            (
                "-r, -c, --continue, --fork-session, --session-id",
                &[
                    "-r",
                    "abc",
                    "-c",
                    "--continue",
                    "--fork-session",
                    "--session-id",
                    "u",
                    "--bare",
                ],
                &["--bare"],
            ),
            (
                "keeps other flags with their values",
                &[
                    "--remote-control",
                    "--remote-control-session-name-prefix",
                    "p-worker",
                    "--model",
                    "a b",
                ],
                &[
                    "--remote-control",
                    "--remote-control-session-name-prefix",
                    "p-worker",
                    "--model",
                    "a b",
                ],
            ),
        ];
        for (label, argv, want) in rows {
            assert_eq!(reused_flags(&strings(argv)), strings(want), "{label}");
        }
        assert_eq!(
            agent_args(&strings(&["claude", "--model", "x"]), CLAUDE),
            strings(&["--model", "x"])
        );
        assert_eq!(
            agent_args(&strings(&["/usr/bin/python3", "/t/bin/claude", "--model", "x"]), CLAUDE),
            strings(&["--model", "x"])
        );
    }

    #[test]
    fn codex_flags_drop_role_resume_and_positionals() {
        // Decision table of `codex_reused_flags()`.
        let rows: &[(&str, &[&str], &[&str])] = &[
            (
                "drops the role prompt",
                &[
                    "-s",
                    "read-only",
                    "-c",
                    "developer_instructions=# 役割",
                    "--no-alt-screen",
                ],
                &["-s", "read-only", "--no-alt-screen"],
            ),
            (
                "drops the role prompt in the = form too",
                &["--config=developer_instructions=x", "-m", "gpt"],
                &["-m", "gpt"],
            ),
            (
                "keeps other -c with their values",
                &["-c", "model=\"o3\"", "-c", "developer_instructions=x"],
                &["-c", "model=\"o3\""],
            ),
            (
                "drops resume, the conversation id and the selection flag",
                &["-s", "read-only", "resume", "u-1", "--last"],
                &["-s", "read-only"],
            ),
            (
                "drops the first message (positional argument)",
                &["--search", "直して"],
                &["--search"],
            ),
            (
                "drops images with their values",
                &["-i", "a.png", "b.png", "-m", "x"],
                &["-m", "x"],
            ),
        ];
        for (label, argv, want) in rows {
            assert_eq!(codex_reused_flags(&strings(argv)), strings(want), "{label}");
        }
        assert_eq!(
            agent_args(&strings(&["/usr/bin/python3", "/t/bin/codex", "-s", "x"]), CODEX),
            strings(&["-s", "x"])
        );
    }

    #[test]
    fn the_first_input_is_added_only_to_a_new_conversation() {
        // Failing examples: a new Claude line has the input as the last argument, after the role prompt; a new Codex line has it in place of the first prompt that does nothing.
        // Passing examples: a line that continues (`--resume <id>`, `resume <id>`) has none even if one is given; with none given the lines are the ones they were.
        let input = "この clone（r4）の担当は Issue 667（作業中）です。'quoted' \"x\"";
        let role = ".agents/harness/prompts/worker.md";
        let claude = launch_line_with("worker", &[], "", role, CLAUDE, Some(input));
        assert_eq!(
            claude,
            format!(
                "AGENT_ROLE=worker claude --append-system-prompt \"$(cat {role})\" {}",
                pyshlex::quote(input)
            )
        );
        let codex = launch_line_with("worker", &[], "", role, CODEX, Some(input));
        assert!(
            codex.ends_with(&pyshlex::quote(input)) && !codex.contains(&codex_first_prompt()),
            "{codex}"
        );
        for agent in [CLAUDE, CODEX] {
            let continued = launch_line_with("worker", &[], "s-1", role, agent, Some(input));
            assert_eq!(continued, launch_line("worker", &[], "s-1", role, agent));
            assert!(!continued.contains("Issue 667"), "{continued}");
            assert_eq!(
                launch_line_with("worker", &[], "", role, agent, None),
                launch_line("worker", &[], "", role, agent)
            );
        }
    }

    #[test]
    fn the_first_input_of_a_clone_goes_only_to_a_new_conversation() {
        // Failing examples: with an empty session the function is asked once, and its text is in the line (Claude: after the role prompt; Codex: as the last argument, in place of the first prompt that does nothing).
        // Passing examples: with a session to continue the function is not asked and the line is the plain one; a new conversation with no task (None) gets the plain line.
        let role = ".agents/harness/prompts/worker.md";
        let flags = strings(&["--model", "sonnet"]);
        for agent in [CLAUDE, CODEX] {
            let asked = std::cell::Cell::new(0);
            let ask = || {
                asked.set(asked.get() + 1);
                Some("担当は Issue 838".to_string())
            };
            let new = line_with_first("worker", &flags, "", role, agent, ask);
            assert_eq!(asked.get(), 1, "{agent}");
            assert_eq!(
                new,
                launch_line_with("worker", &flags, "", role, agent, Some("担当は Issue 838")),
                "{agent}"
            );
            assert!(new.contains("Issue 838"), "{new}");
            asked.set(0);
            let resumed = line_with_first("worker", &flags, "s-1", role, agent, || {
                asked.set(asked.get() + 1);
                Some("担当は Issue 838".to_string())
            });
            assert_eq!(asked.get(), 0, "{agent}");
            assert_eq!(resumed, launch_line("worker", &flags, "s-1", role, agent), "{agent}");
            assert!(!resumed.contains("Issue 838"), "{resumed}");
            let none = line_with_first("worker", &flags, "", role, agent, || None);
            assert_eq!(none, launch_line("worker", &flags, "", role, agent), "{agent}");
        }
    }

    #[test]
    fn launch_lines_match_the_layout() {
        assert_eq!(
            launch_line(
                "worker",
                &strings(&["--model", "a b"]),
                "s-1",
                ".agents/harness/prompts/worker.md",
                CLAUDE
            ),
            "AGENT_ROLE=worker claude --model 'a b' --resume s-1 --append-system-prompt \"$(cat .agents/harness/prompts/worker.md)\""
        );
        assert_eq!(
            launch_line("organizer", &[], "", ".agents/harness/prompts/organizer.md", CLAUDE),
            "AGENT_ROLE=organizer claude --append-system-prompt \"$(cat .agents/harness/prompts/organizer.md)\""
        );
        // Codex has codex update && inserted at the head, and AGENT_ROLE is placed before the second codex.
        assert_eq!(
            launch_line(
                "worker",
                &strings(&["-s", "read-only"]),
                "u-1",
                ".agents/harness/prompts/worker.md",
                CODEX
            ),
            format!(
                "codex update && sh -c {} sh u-1 {CODEX_WAIT_SECONDS} {} && AGENT_ROLE=worker codex -s read-only -c developer_instructions=\"$(cat .agents/harness/prompts/worker.md)\" resume u-1",
                pyshlex::quote(&codex_wait_script()),
                pyshlex::quote("codex の daemon が会話 u-1 を解放するのを待っている")
            )
        );
        assert_eq!(
            launch_line("worker", &[], "", ".agents/harness/prompts/worker.md", CODEX),
            format!(
                "codex update && AGENT_ROLE=worker codex -c developer_instructions=\"$(cat .agents/harness/prompts/worker.md)\" {}",
                pyshlex::quote(&codex_first_prompt())
            )
        );
        // Failing example: the new line without a session has a first prompt as the last argument. Passing example: the line that continues (`resume <id>`) has none, so `resume` is unchanged, and
        // neither of Claude's lines has one.
        let prompt = codex_first_prompt();
        let new = launch_line("worker", &[], "", "w.md", CODEX);
        let resumed = launch_line("worker", &[], "u-1", "w.md", CODEX);
        let claude = launch_line("worker", &[], "", "w.md", CLAUDE);
        assert!(new.ends_with(&pyshlex::quote(&prompt)), "{new}");
        assert!(
            !resumed.contains(&prompt) && resumed.ends_with(" resume u-1"),
            "{resumed}"
        );
        assert!(!claude.contains(&prompt), "{claude}");
    }

    /// Takes the lock file `lock` (made here) with `flock` in a process group of its own, and returns once it is held: the holder says so itself, so no wait for a time stands for it. The caller ends it with `kill_group`;
    /// left alone it ends by itself after `EVENT_LIMIT`.
    fn hold(lock: &Path) -> std::process::Child {
        use std::io::BufRead as _;
        std::fs::write(lock, "").unwrap();
        let mut command = std::process::Command::new("flock");
        command
            .arg(lock)
            .args([
                "sh",
                "-c",
                &format!("echo held; exec sleep {}", 5 * EVENT_LIMIT.as_secs()),
            ])
            .stdout(std::process::Stdio::piped());
        let mut holder = crate::process::test_exec::own_group(&mut command)
            .spawn()
            .expect("flock runs");
        let mut said = String::new();
        std::io::BufReader::new(holder.stdout.take().expect("stdout of the holder"))
            .read_line(&mut said)
            .expect("the holder says that it holds the lock");
        assert_eq!(said, "held\n");
        holder
    }

    /// Runs `codex_wait_script()` with `sh` as the line does, in a Codex home of its own. Returns (seconds it took, what it printed to the standard error, exit code).
    fn run_wait(home: &Path, thread: &str, limit: u32) -> (f64, String, i32) {
        run_wait_with(&[("CODEX_HOME", home.as_os_str())], thread, limit)
    }

    /// The same, in an environment of its own made of `vars` only.
    fn run_wait_with(vars: &[(&str, &std::ffi::OsStr)], thread: &str, limit: u32) -> (f64, String, i32) {
        let started = std::time::Instant::now();
        let done = std::process::Command::new("sh")
            .args(["-c", &codex_wait_script(), "sh", thread, &limit.to_string(), "waiting"])
            .env_clear()
            .envs(vars.iter().copied())
            .output()
            .expect("sh runs");
        (
            started.elapsed().as_secs_f64(),
            String::from_utf8_lossy(&done.stderr).into_owned(),
            done.status.code().unwrap_or(-1),
        )
    }

    #[test]
    fn the_wait_ends_when_the_lock_is_released_or_the_limit_passes() {
        if crate::pin::exe::which("flock").is_none() {
            crate::not_run::tool("flock", "the wait for the lock of a conversation");
            return;
        }
        let home = crate::tempdir::TempDir::new("codex-wait").expect("a directory");
        let locks = home.path.join("thread-writer-locks");
        std::fs::create_dir_all(&locks).unwrap();
        // Passing example: no lock file (a conversation nobody opened, or a Codex without the lock) is not waited for. The sentence is printed before the first sleep of the script, so nothing printed is nothing waited.
        let (_, printed, code) = run_wait(&home.path, "t-1", 5);
        assert!((printed.is_empty(), code) == (true, 0), "{printed:?} {code}");
        // Passing example: a lock file nobody holds is not waited for either.
        std::fs::write(locks.join("t-1.lock"), "").unwrap();
        let (_, printed, code) = run_wait(&home.path, "t-1", 5);
        assert!((printed.is_empty(), code) == (true, 0), "{printed:?} {code}");
        // Passing example: a held lock is waited for, with the sentence printed once, until it is released. It is released when the sentence has been read, so the script has seen it held however late it started; the limit
        // is far above the bound, so an end by the limit is told apart from an end by the release.
        {
            use std::io::{BufRead as _, Read as _};
            let mut holder = hold(&locks.join("t-2.lock"));
            let started = std::time::Instant::now();
            let mut waiting = std::process::Command::new("sh")
                .args(["-c", &codex_wait_script(), "sh", "t-2", "600", "waiting"])
                .env_clear()
                .env("CODEX_HOME", &home.path)
                .stderr(std::process::Stdio::piped())
                .spawn()
                .expect("sh runs");
            let mut said = std::io::BufReader::new(waiting.stderr.take().expect("stderr of the wait"));
            let mut printed = String::new();
            said.read_line(&mut printed).expect("the wait says that it waits");
            crate::process::test_exec::kill_group(&mut holder);
            said.read_to_string(&mut printed)
                .expect("the rest of what the wait says");
            let code = waiting.wait().expect("sh ends").code();
            assert!(
                started.elapsed() < EVENT_LIMIT && printed == "waiting\n" && code == Some(0),
                "{:?} {printed:?} {code:?}",
                started.elapsed()
            );
        }
        // Failing example: a lock that stays held is waited for up to the limit only, and the exit code is still 0 so that `codex` is started and shows its own prompt. The holder stays for `EVENT_LIMIT`, so an end
        // under half of it is the limit of the script and not the end of the holder.
        let mut holder = hold(&locks.join("t-3.lock"));
        let (took, printed, code) = run_wait(&home.path, "t-3", 2);
        crate::process::test_exec::kill_group(&mut holder);
        assert!(
            (1.5..EVENT_LIMIT.as_secs_f64() / 2.0).contains(&took) && printed == "waiting\n" && code == 0,
            "{took} {printed:?} {code}"
        );
    }

    #[test]
    fn the_wait_reads_the_lock_in_the_codex_home_the_rule_gives() {
        if crate::pin::exe::which("flock").is_none() {
            crate::not_run::tool("flock", "the wait for the lock of a conversation");
            return;
        }
        // Passing example: with `CODEX_HOME` empty, the lock is looked for under `$HOME/.codex`, as `host_homes` says, so a lock held there is waited for (the sentence is printed). Failing example: a lock held in a directory the rule does
        // not name (here a `CODEX_HOME` that the environment does not give) is not waited for.
        let scratch = crate::tempdir::TempDir::new("codex-wait-home-").expect("a directory");
        let fallback = scratch.path.join("home/.codex/thread-writer-locks");
        let elsewhere = scratch.path.join("elsewhere/thread-writer-locks");
        std::fs::create_dir_all(&fallback).unwrap();
        std::fs::create_dir_all(&elsewhere).unwrap();
        let home = scratch.path.join("home");
        let vars = [("HOME", home.as_os_str()), ("CODEX_HOME", std::ffi::OsStr::new(""))];
        let mut in_rule = hold(&fallback.join("t-1.lock"));
        let (_, printed, _) = run_wait_with(&vars, "t-1", 1);
        crate::process::test_exec::kill_group(&mut in_rule);
        assert_eq!(printed, "waiting\n");
        let mut outside = hold(&elsewhere.join("t-2.lock"));
        let (_, printed, _) = run_wait_with(&vars, "t-2", 1);
        crate::process::test_exec::kill_group(&mut outside);
        assert!(printed.is_empty(), "{printed:?}");
    }

    #[test]
    fn the_argv_is_read_by_the_agent() {
        // Failing example: the same argv gives different flags for Codex and for Claude (Codex drops the first utterance, a positional argument).
        // Passing example: the agent decides which reading is used.
        let argv = strings(&["--search", "直して"]);
        let codex = reused_from_argv(&argv, CODEX);
        let claude = reused_from_argv(&argv, CLAUDE);
        assert_eq!(codex, codex_reused_flags(&argv));
        assert_eq!(claude, reused_flags(&argv));
        assert_ne!(codex, claude);
    }
}
