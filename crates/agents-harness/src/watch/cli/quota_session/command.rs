//! What a send is made of: the message, the cheapest model of each CLI, the arguments, and starting the child in a sandbox directory.

use std::io;
use std::path::Path;
use std::process::Command;
use std::sync::mpsc::Sender;

use crate::msg;
use crate::private_dir;
use crate::process::background::{Line, Streaming};
use crate::process::{self};
use crate::watch::core::quota::session_config::QuotaSessionCli;

/// What is sent. **The content is beside the point**: the window opening is the point, so it is the shortest thing there is.
const PROMPT: &str = "hi";

/// The model Claude is told to send with. **The cheapest one, by its alias**: the message exists to open a window, and the user's own `model` (Opus 5.5 on the machine this
/// was measured on) would charge the price of a long answer for it. Measured with claude 2.1.301 (2026-10-16, empty directory, `--output-format json`): `claude -p hi` bills
/// `claude-opus-5-5` 0.0942 USD, `claude -p hi --model haiku` bills `claude-haiku-5-5` 0.0030 USD, for the same 2 input and 14 output tokens. The alias, not a model id, so that it
/// follows the Haiku each release of the CLI resolves it to (Haiku 5.5 from 2.1.293) and does not go stale.
const CLAUDE_MODEL: &str = "haiku";

/// The model Codex is told to send with: the cheapest one the installed codex-cli 0.162.1 lists in `codex debug models` (2026-10-16), `gpt-6-luna` ("Fast and affordable model for
/// easier tasks"). Third-party price lists read the same day put it at 0.10 USD per million input tokens and 0.50 USD per million output tokens, under `gpt-5.6-luna` (0.20 and 1.20) and
/// well under `gpt-6-sol`, the model the user's own `model` names on the machine this was measured on. Unlike Claude's alias, this is a model id: Codex has no alias for "the cheapest".
const CODEX_MODEL: &str = "gpt-6-luna";

/// How each CLI is given one message with nobody at a terminal. **The prompt stays last**: `command_text` quotes the final argument as the message.
///
/// Claude is given `--setting-sources user`: the hooks of a `.claude/settings.json` in the directory run under `-p` without asking, and the CLAUDE.md of the directory
/// and of its parents is read. With the flag neither happens, and the user's own settings and the model given here still apply (measured with claude 2.1.358,
/// → docs/decisions/architecture.md#temp-の下の置き場は持ち主とディレクトリの形を確認してから使う). Codex was not measured.
///
/// `--skip-git-repo-check` is not optional for Codex 0.154.0. The sandbox is an empty directory, deliberately not a repository so that no
/// project's instructions are read into the context of a message whose only purpose is to exist, and Codex refuses to run outside a repository without it (`Not inside a
/// trusted directory and --skip-git-repo-check was not specified.`, exit 1 in a tenth of a second). `git init` in the sandbox would make the directory a repository only
/// to satisfy a check. Neither CLI is given a stdin (`process::background::stream` closes it), so the `Reading additional input from stdin...` Codex prints is it reaching the end at once.
fn arguments(cli: QuotaSessionCli) -> Vec<&'static str> {
    match cli {
        QuotaSessionCli::Claude => vec!["-p", "--setting-sources", "user", "--model", CLAUDE_MODEL, PROMPT],
        QuotaSessionCli::Codex => vec!["exec", "--skip-git-repo-check", "-m", CODEX_MODEL, PROMPT],
    }
}

/// The command line as the log says it, built from the arguments that are actually used so the two cannot say different things. The prompt is quoted the way a person
/// would type it.
pub(super) fn command_text(cli: QuotaSessionCli) -> String {
    let args = arguments(cli);
    let (_, head) = args.split_last().unwrap_or((&PROMPT, &[]));
    std::iter::once(cli.name().to_string())
        .chain(head.iter().map(std::string::ToString::to_string))
        .chain(std::iter::once(format!("\"{PROMPT}\"")))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Starts the real command in `cwd`. The sandbox is made here, not when the settings are read: reading them should not leave directories behind on a machine that never
/// sends. It is used only as a directory of this user's that nobody else can write; otherwise nothing is started and the reason comes back as the error.
pub(super) fn start_command(cli: QuotaSessionCli, cwd: &Path, lines: Sender<Line>) -> io::Result<Streaming> {
    start_program(Path::new(cli.name()), cli, cwd, lines)
}

/// `start_command` with the program given, so a table can run a script in the place of the CLI.
fn start_program(program: &Path, cli: QuotaSessionCli, cwd: &Path, lines: Sender<Line>) -> io::Result<Streaming> {
    prepare_sandbox(cwd).map_err(io::Error::other)?;
    let mut command = Command::new(program);
    command.args(arguments(cli)).current_dir(cwd);
    process::background::stream(&mut command, lines)
}

/// Makes the sandbox when it is missing and checks that it is this user's to start an agent in.
fn prepare_sandbox(cwd: &Path) -> Result<(), String> {
    if !cwd.is_absolute() {
        return Err(msg!(
            "watch.quota.session.no_sandbox",
            "送信に使うディレクトリが決まらない（HOME も XDG_CACHE_HOME も無い）。`[watch] quota_session_cwd` を書く"
        ));
    }
    private_dir::make_dir(cwd)?;
    private_dir::check_owned(cwd, private_dir::own_uid())
}

/// How a send is started (replaced by a table that does not run the real CLI).
pub(super) type StartSend = Box<dyn FnMut(QuotaSessionCli, &Path, Sender<Line>) -> io::Result<Streaming> + Send>;

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::mpsc;
    use std::thread;
    use std::time::{Duration, Instant};

    #[test]
    fn the_real_command_is_run_with_its_arguments_in_a_sandbox_directory() {
        let dir = std::env::temp_dir().join(format!("harness-quota-sandbox-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let record = dir.join("record.txt");
        let sandbox = dir.join("box");
        let clis = [QuotaSessionCli::Claude, QuotaSessionCli::Codex];
        for cli in clis {
            crate::process::test_exec::write_exec(
                &dir.join(cli.name()),
                &format!(
                    "#!/bin/sh\necho \"{} $* in $(basename \"$PWD\")\" >> \"{}\"\n",
                    cli.name(),
                    record.display()
                ),
            );
        }
        for cli in clis {
            let (lines, _output) = mpsc::channel();
            let mut streaming = start_program(&dir.join(cli.name()), cli, &sandbox, lines).unwrap();
            let until = Instant::now() + crate::test_support::EVENT_LIMIT;
            while streaming.try_wait().is_none() {
                assert!(Instant::now() < until);
                thread::sleep(Duration::from_millis(10));
            }
        }
        // Claude is given `-p --setting-sources user --model haiku hi`, Codex is given `exec --skip-git-repo-check -m gpt-6-luna hi` (both name the cheapest model), and both run from the empty sandbox (made on the way).
        let recorded = std::fs::read_to_string(&record).unwrap();
        assert_eq!(
            recorded.lines().collect::<Vec<_>>(),
            [
                "claude -p --setting-sources user --model haiku hi in box",
                "codex exec --skip-git-repo-check -m gpt-6-luna hi in box"
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_command_is_said_the_way_it_is_run() {
        assert_eq!(
            command_text(QuotaSessionCli::Claude),
            "claude -p --setting-sources user --model haiku \"hi\""
        );
        assert_eq!(
            command_text(QuotaSessionCli::Codex),
            "codex exec --skip-git-repo-check -m gpt-6-luna \"hi\""
        );
        assert_eq!(
            arguments(QuotaSessionCli::Claude),
            ["-p", "--setting-sources", "user", "--model", "haiku", "hi"]
        );
        assert_eq!(
            arguments(QuotaSessionCli::Codex),
            ["exec", "--skip-git-repo-check", "-m", "gpt-6-luna", "hi"]
        );
    }

    #[test]
    fn nothing_is_started_in_a_directory_others_could_have_prepared() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let scratch = crate::tempdir::TempDir::new("harness-quota-sandbox-trust-").unwrap();
        let base = &scratch.path;
        let started = base.join("started");
        let program = base.join("cli");
        crate::process::test_exec::write_exec(&program, &format!("#!/bin/sh\ntouch '{}'\n", started.display()));
        let start = |cwd: &Path| {
            let (lines, _output) = mpsc::channel();
            start_program(&program, QuotaSessionCli::Claude, cwd, lines)
        };
        let made = |name: &str, mode: u32| {
            let dir = base.join(name);
            std::fs::create_dir(&dir).unwrap();
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(mode)).unwrap();
            dir
        };
        // Failing: writable by the group or others, a link to a good directory, and no path at all.
        let link = base.join("link");
        symlink(made("target", 0o700), &link).unwrap();
        for cwd in [made("group", 0o775), made("all", 0o777), link, PathBuf::new()] {
            let refused = start(&cwd).err().map(|err| err.to_string());
            assert!(refused.is_some(), "{}", cwd.display());
        }
        assert!(!started.exists(), "the CLI was started");
        // Passing: our own 0700 and 0755, and a directory that is not there yet (made 0700).
        for cwd in [made("own", 0o700), made("shown", 0o755), base.join("new/box")] {
            let mut streaming = start(&cwd).unwrap();
            let until = Instant::now() + crate::test_support::EVENT_LIMIT;
            while streaming.try_wait().is_none() {
                assert!(Instant::now() < until);
                thread::sleep(Duration::from_millis(10));
            }
            assert!(std::fs::remove_file(&started).is_ok(), "{}", cwd.display());
        }
        assert_eq!(
            std::fs::metadata(base.join("new/box")).unwrap().permissions().mode() & 0o777,
            0o700
        );
    }
}
