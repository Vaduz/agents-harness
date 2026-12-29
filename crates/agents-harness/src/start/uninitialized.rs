//! A repository where `harness init` has not been run: what `start` does when the layout is absent (→ docs/decisions/restart.md#harness-start-は-init-していないリポジトリで端末なら-init-を聞き端末でなければ止まる).
//!
//! The layout is delivered by init (and by sync), together with the role prompts and the wiring of the guard. A layout alone would start an Organizer that has no role and no guard,
//! so `start` never launches from a copy of its own. In a repository where init has not been run, it asks on a terminal whether to run init, and runs it on a yes; on anything else
//! (no terminal, an answer other than yes, `--check`) it stops with the line that says what to type. After init it runs `start` again as a new process, not on in this one. A repository that has been initialized and only lacks the layout is stopped by the
//! line `read_layout` prints (`harness sync` delivers it). The only thing `start` writes here is what init writes, and only after the yes.

use std::io::Write;
use std::path::Path;

use crate::msg;

/// Whether init has been run in `root`: the version pin or the directory of the delivered files exists. Either is enough, because a repository that has one of them is mended by `harness sync`.
pub(super) fn is_initialized(root: &Path) -> bool {
    root.join(crate::pin::CONF_D).exists() || root.join(".agents/harness").exists()
}

/// Whether the line the user typed is a yes. Anything else, including an empty line and the end of the input, is a no.
pub(super) fn is_yes(line: &str) -> bool {
    matches!(line.trim().to_lowercase().as_str(), "y" | "yes" | "はい")
}

/// What the stage asks of the outside: whether stdin is a terminal, whether the run is `--check`, how to read one line, how to run init (its exit code), and how to run `start` again
/// (its exit code). After init the launch is not continued in this process: init has written the settings and the delivered files, and what this process read before (the settings are read
/// once) is stale, so a new process reads the repository as it is now.
pub(super) struct Outside<'a> {
    pub terminal: bool,
    pub check: bool,
    pub answer: &'a mut dyn FnMut() -> String,
    pub init: &'a mut dyn FnMut() -> i32,
    pub again: &'a mut dyn FnMut() -> i32,
}

/// The stage before the layout is read. Ok(()) when the launch goes on in this process, Err(exit code) when this process ends (a stop whose line is already printed, or the exit code of the `start` that ran again after init).
pub(super) fn before_layout(root: &Path, layout_rel: &str, outside: &mut Outside) -> Result<(), i32> {
    if root.join(layout_rel).is_file() || is_initialized(root) {
        return Ok(());
    }
    if !outside.terminal || outside.check {
        eprintln!("{}", not_initialized(layout_rel));
        return Err(1);
    }
    eprint!(
        "{}",
        msg!(
            "start.ask_init",
            "このリポジトリにはハーネスが入っていない（{layout} が無い）。`harness init` を実行して、続けて起動するか [y/N] ",
            layout = layout_rel
        )
    );
    let _ = std::io::stderr().flush();
    if !is_yes(&(outside.answer)()) {
        eprintln!("{}", not_initialized(layout_rel));
        return Err(1);
    }
    let code = (outside.init)();
    if code != 0 && super::wiring::ready(root, layout_rel) {
        // What the launch needs is in place, so the failure does not concern it (a seed that conflicts, for one): it was shown above, and the launch goes on.
        eprintln!(
            "{}",
            msg!(
                "start.init_partial",
                "`harness init` は終了コード {code} で終了したが、起動に必要なもの（配置・役割プロンプト・設定ファイル）はそろっているので、起動を続ける。init が出した失敗は、起動の後に直す",
                code = code
            )
        );
        return Err((outside.again)());
    }
    if code != 0 {
        eprintln!(
            "{}",
            msg!(
                "start.init_failed",
                "`harness init` が終了コード {code} で終了したので、起動しない。init が出した失敗を直してから `harness start` を実行し直す",
                code = code
            )
        );
        return Err(code);
    }
    eprintln!("{}", msg!("start.after_init", "init が終了した。続けて起動する"));
    Err((outside.again)())
}

/// Runs `harness start` with the same arguments as a new process (the standard streams are inherited, so the terminal stays the user's) and returns its exit code.
pub(super) fn start_again(args: &[String]) -> i32 {
    let run = std::env::current_exe().and_then(|exe| std::process::Command::new(exe).arg("start").args(args).status());
    match run {
        Ok(status) => status.code().unwrap_or(1),
        Err(err) => {
            eprintln!(
                "{}",
                msg!(
                    "start.again_failed",
                    "`harness start` を実行し直せない: {err}",
                    err = err
                )
            );
            1
        }
    }
}

/// The line printed when the repository has not been initialized and `start` does not ask or the answer was no.
fn not_initialized(layout_rel: &str) -> String {
    msg!(
        "start.not_initialized",
        "このリポジトリにはハーネスが入っていない（{layout} も {pin} も無い）ので、起動しない。`harness init` でインストールする（書くファイルは `harness init --dry` で先に確認できる。言語は `--language ja|en`、既定は en）。ターミナルから `harness start` を実行すると、init を実行するかを聞く",
        layout = layout_rel,
        pin = crate::pin::CONF_D
    )
}

#[cfg(test)]
mod tests {
    //! Checks the stage before the layout is read: which repositories are asked about init, and what each answer leads to.
    use super::*;
    use crate::tempdir::TempDir;

    const LAYOUT: &str = ".agents/harness/tmuxp.yaml";

    /// How many times each outside call ran: (result, asked, init, again). `again` returns 7, so that its exit code can be told from a stop.
    fn run(
        root: &Path,
        terminal: bool,
        check: bool,
        typed: &str,
        init_code: i32,
    ) -> (Result<(), i32>, usize, usize, usize) {
        let (mut asked, mut ran, mut again_ran) = (0, 0, 0);
        let mut answer = || {
            asked += 1;
            typed.to_string()
        };
        let mut init = || {
            ran += 1;
            init_code
        };
        let mut again = || {
            again_ran += 1;
            7
        };
        let mut outside = Outside {
            terminal,
            check,
            answer: &mut answer,
            init: &mut init,
            again: &mut again,
        };
        let result = before_layout(root, LAYOUT, &mut outside);
        (result, asked, ran, again_ran)
    }

    /// What a failed init leads to: the result, how many times init ran, and how many times `start` ran again.
    type Want = (Result<(), i32>, usize, usize);

    type Row<'a> = (
        &'a str,
        bool,
        bool,
        &'a str,
        i32,
        (Result<(), i32>, usize, usize, usize),
    );

    #[test]
    fn a_repository_without_init_is_asked_on_a_terminal_and_stopped_otherwise() {
        let dir = TempDir::new("start-uninit-").unwrap();
        // (label, terminal, check, typed, exit code of init, (result, asked, init, again)). Failing examples: no terminal, `--check`, an answer other than yes, an empty line, the end of the input
        // (nothing is run). A failing init stops with its exit code and does not run `start` again. Passing examples: a yes runs init once, and then `start` once as a new process (its exit code ends this one).
        let rows: [Row; 9] = [
            ("no terminal", false, false, "y\n", 0, (Err(1), 0, 0, 0)),
            ("--check on a terminal", true, true, "y\n", 0, (Err(1), 0, 0, 0)),
            ("no", true, false, "n\n", 0, (Err(1), 1, 0, 0)),
            ("empty line", true, false, "\n", 0, (Err(1), 1, 0, 0)),
            ("end of input", true, false, "", 0, (Err(1), 1, 0, 0)),
            ("init fails", true, false, "y\n", 3, (Err(3), 1, 1, 0)),
            ("y", true, false, "y\n", 0, (Err(7), 1, 1, 1)),
            ("Yes", true, false, " Yes \n", 0, (Err(7), 1, 1, 1)),
            ("はい", true, false, "はい\n", 0, (Err(7), 1, 1, 1)),
        ];
        for (label, terminal, check, typed, init_code, want) in rows {
            let root = dir.path.join(label.replace(' ', "-"));
            std::fs::create_dir_all(&root).unwrap();
            assert_eq!(run(&root, terminal, check, typed, init_code), want, "{label}");
        }
    }

    #[test]
    fn an_initialized_repository_or_one_with_the_layout_is_not_asked_and_not_stopped_here() {
        let dir = TempDir::new("start-init-done-").unwrap();
        // Each is a repository `read_layout` handles: the directory of the delivered files, the version pin, or the layout itself (the repository's own one).
        for (label, file) in [
            ("directory", ".agents/harness/prompts/worker.md"),
            ("pin", ".config/mise/conf.d/agents-harness.toml"),
            ("own layout", ".config/tmuxp.yaml"),
        ] {
            let root = dir.path.join(label.replace(' ', "-"));
            std::fs::create_dir_all(root.join(file).parent().unwrap()).unwrap();
            std::fs::write(root.join(file), "x").unwrap();
            let layout = if file.ends_with("tmuxp.yaml") {
                ".config/tmuxp.yaml"
            } else {
                LAYOUT
            };
            let mut answer = || unreachable!("asked");
            let mut init = || unreachable!("init ran");
            let mut again = || unreachable!("start ran again");
            let mut outside = Outside {
                terminal: true,
                check: false,
                answer: &mut answer,
                init: &mut init,
                again: &mut again,
            };
            assert_eq!(before_layout(&root, layout, &mut outside), Ok(()), "{label}");
        }
    }

    #[test]
    fn a_failed_init_still_launches_when_what_the_launch_needs_is_in_place_and_stops_otherwise() {
        use crate::start::fixtures::launchable;
        let dir = TempDir::new("start-init-failed-").unwrap();
        // (label, the file init did not place, the root .gitignore, (result, init, again)). The init always ends with exit code 1, as one does when a seed conflicts. Passing example: what the launch needs is
        // all there, so `start` runs again as a new process. Failing examples: the layout, a role prompt, or the wiring is missing, or the wiring is ignored: it stops with the exit code of init.
        let rows: [(&str, &str, &str, Want); 5] = [
            ("complete", "", ".env\n", (Err(7), 1, 1)),
            ("no layout", LAYOUT, ".env\n", (Err(1), 1, 0)),
            (
                "no role prompt",
                ".agents/harness/prompts/worker.md",
                ".env\n",
                (Err(1), 1, 0),
            ),
            ("no wiring", ".claude/settings.json", ".env\n", (Err(1), 1, 0)),
            ("wiring ignored", "", ".claude/\n", (Err(1), 1, 0)),
        ];
        for (label, skip, ignore, want) in rows {
            let root = dir.path.join(label.replace(' ', "-"));
            std::fs::create_dir_all(&root).unwrap();
            let (mut ran, mut again_ran) = (0, 0);
            let mut answer = || "y\n".to_string();
            let mut init = || {
                ran += 1;
                launchable(&root, LAYOUT, skip, Some(ignore));
                1
            };
            let mut again = || {
                again_ran += 1;
                7
            };
            let mut outside = Outside {
                terminal: true,
                check: false,
                answer: &mut answer,
                init: &mut init,
                again: &mut again,
            };
            let result = before_layout(&root, LAYOUT, &mut outside);
            assert_eq!((result, ran, again_ran), want, "{label}");
        }
    }
}
