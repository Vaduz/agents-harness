//! Decision table for `harness schedule` (→ docs/decisions/schedule.md#承認は持ち主が端末で行い定義の-hash-を機械の側に記録する).
//! It holds failing and passing examples in pairs (→ src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ).
//!
//! The commands run in a clone of their own (`<scratch>/site`) with `HOME`, `XDG_STATE_HOME` and `TMPDIR` in the case's directory, so the user's `~/.local/state/agents-harness/schedule` is never touched. What the watch
//! does with a due round is the table of `schedule::io::deliver` (the decisions with a fake clock and a fake session); this table is about the command: the mistakes `--check` finds, what `list` says, and that an approval is
//! accepted only from a terminal. The terminal is made with `script` (util-linux) where it exists; a case says so and passes when it is absent.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use common::{LANG_ENV, LANG_JA, MARKER_ENV, Scratch, bin, git, text, write};

const ONE: &str = "[[schedule.items]]\nname = \"daily-check\"\nat = \"09:00\"\nmessage = \"今日の点検を回す\"\n";

/// A clone named `site` with the settings `config`, and the state directories of the case.
struct Site {
    _scratch: Scratch,
    root: PathBuf,
    state: PathBuf,
    home: PathBuf,
    tmp: PathBuf,
}

impl Site {
    fn new(config: &str) -> Site {
        let scratch = Scratch::new("schedule");
        let root = scratch.path.join("site");
        fs::create_dir_all(&root).unwrap();
        git(&root, &["init", "-q", "."]);
        write(&root, ".config/agent-harness.toml", config);
        let (state, home, tmp) = (
            scratch.path.join("state"),
            scratch.path.join("home"),
            scratch.path.join("tmp"),
        );
        for dir in [&state, &home, &tmp] {
            fs::create_dir_all(dir).unwrap();
        }
        Site {
            _scratch: scratch,
            root,
            state,
            home,
            tmp,
        }
    }

    fn command(&self, program: &Path) -> Command {
        let mut command = Command::new(program);
        command
            .current_dir(&self.root)
            .env(MARKER_ENV, "1")
            .env(LANG_ENV, LANG_JA)
            .env("HOME", &self.home)
            .env_remove("CLAUDE_CONFIG_DIR")
            .env_remove("CODEX_HOME")
            .env("XDG_STATE_HOME", &self.state)
            .env("TMPDIR", &self.tmp);
        command
    }

    /// Runs the command with standard input closed and both outputs captured, as an agent's tool runs it.
    fn run(&self, args: &[&str]) -> (i32, String) {
        let output: Output = self
            .command(&bin())
            .arg("schedule")
            .args(args)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        (
            output.status.code().unwrap_or(-1),
            format!("{}{}", text(&output.stdout), text(&output.stderr)),
        )
    }

    /// Runs the command on a terminal that `script` makes, with `typed` as what the person types. None when `script` is not there.
    fn run_on_terminal(&self, args: &[&str], typed: &str) -> Option<(i32, String)> {
        let line = format!("{} schedule {}", bin().display(), args.join(" "));
        let mut child = self
            .command(Path::new("script"))
            .args(["-qec", &line, "/dev/null"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .ok()?;
        // Only a `script` that does not start means that it is missing.
        std::io::Write::write_all(child.stdin.as_mut().expect("stdin"), typed.as_bytes()).expect("the typed answers");
        drop(child.stdin.take());
        let output = child.wait_with_output().expect("cannot wait for script");
        Some((output.status.code().unwrap_or(-1), text(&output.stdout)))
    }

    fn log(&self) -> Option<String> {
        let dir = self.state.join("agents-harness/schedule");
        let repo = fs::read_dir(dir).ok()?.flatten().next()?.path();
        fs::read_to_string(repo.join("events.jsonl")).ok()
    }
}

#[test]
fn check_finds_each_mistake_by_name_and_passes_a_valid_setting() {
    let site = Site::new(&format!(
        "{ONE}[[schedule.items]]\nname = \"bad-time\"\nat = \"9am\"\nmessage = \"x\"\n[[schedule.items]]\nname = \"bad-every\"\nevery_hours = 5\nmessage = \"x\"\n"
    ));
    // Failing example: two requests are wrong, each told by its name, and the exit code is 1. Passing example: the valid request next to them is not reported.
    let (code, out) = site.run(&["list", "--check"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("bad-time") && out.contains("bad-every") && !out.contains("daily-check"),
        "{out}"
    );
    let good = Site::new(ONE);
    let (code, out) = good.run(&["list", "--check"]);
    assert!(code == 0 && out.contains("誤りは無い"), "{out}");
    // A settings file that is not TOML is a reason and 1, not "no request".
    write(&good.root, ".config/agent-harness.toml", "[schedule\n");
    let (code, out) = good.run(&["list", "--check"]);
    assert_eq!(code, 1, "{out}");
}

#[test]
fn list_says_a_request_is_not_approved_and_how_to_approve_it_and_no_request_is_the_default() {
    let site = Site::new(ONE);
    let (code, out) = site.run(&["list"]);
    assert!(
        code == 0 && out.contains("daily-check") && out.contains("未承認") && out.contains("harness schedule approve"),
        "{out}"
    );
    let (code, out) = site.run(&["list", "--json"]);
    let value: serde_json::Value = serde_json::from_str(out.trim()).expect(&out);
    assert!(
        code == 0 && value["items"][0]["approved"] == false && value["items"][0]["next"].is_string(),
        "{out}"
    );
    // Passing example: with no request written, there is nothing to list and nothing to approve.
    let none = Site::new("");
    let (code, out) = none.run(&["list"]);
    assert!(code == 0 && out.contains("依頼 0 件"), "{out}");
    let (code, out) = none.run(&["approve"]);
    assert!(code == 0 && out.contains("承認を待つ依頼は無い"), "{out}");
}

#[test]
fn an_approval_is_refused_where_the_outputs_are_captured_and_check_writes_nothing() {
    let site = Site::new(ONE);
    // Failing example (an agent's tool: standard input closed, outputs captured): refused with 1, and nothing is written.
    let (code, out) = site.run(&["approve"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("ターミナル") && out.contains("今日の点検を回す"), "{out}");
    assert!(
        site.log().is_none(),
        "a record was written although the approval was refused"
    );
    // A pipe on standard input with the output captured is refused the same way.
    // The refusal does not read standard input, so the command can end before `yes` is written to it.
    let piped = common::output_with_input(site.command(&bin()).args(["schedule", "approve"]), b"yes\n");
    assert_eq!(piped.status.code(), Some(1), "{}", text(&piped.stdout));
    assert!(text(&piped.stderr).contains("ターミナル"), "{}", text(&piped.stderr));
    assert!(site.log().is_none(), "approved when yes was passed through a pipe");
    // Passing example: --check shows the full text and the count, and writes nothing, with no terminal.
    let (code, out) = site.run(&["approve", "--check"]);
    assert!(
        code == 0 && out.contains("今日の点検を回す") && out.contains("1 件が承認を待っている"),
        "{out}"
    );
    assert!(site.log().is_none());
}

#[test]
fn a_person_on_a_terminal_approves_with_yes_only_and_an_edited_request_waits_again() {
    let site = Site::new(ONE);
    let Some((code, out)) = site.run_on_terminal(&["approve"], "no\n") else {
        common::not_run::tool("script", "the scenes of approval from a terminal");
        return;
    };
    // Failing example: anything but yes does not approve, and nothing is written.
    assert_eq!(code, 1, "{out}");
    assert!(site.log().is_none());
    // Passing example: yes approves, `list` then says so, and a second approval has nothing to ask.
    let (code, out) = site.run_on_terminal(&["approve"], "yes\n").unwrap();
    assert_eq!(code, 0, "{out}");
    assert!(site.log().is_some_and(|log| log.contains("\"event\":\"approved\"")));
    let (_, out) = site.run(&["list"]);
    assert!(
        out.contains("承認済み") && !out.contains("harness schedule approve"),
        "{out}"
    );
    let (code, out) = site.run(&["approve"]);
    assert!(code == 0 && out.contains("承認を待つ依頼は無い"), "{out}");
    // Failing example (the text was edited, as by a pull): it is not approved any more.
    write(
        &site.root,
        ".config/agent-harness.toml",
        &ONE.replace("今日の点検を回す", "別の文"),
    );
    let (_, out) = site.run(&["list"]);
    assert!(out.contains("承認した定義から変わっている"), "{out}");
}

#[test]
fn help_after_a_verb_prints_the_usage_and_exits_0_and_writes_nothing_and_the_word_help_after_a_verb_is_refused() {
    let site = Site::new(ONE);
    // Passing: `--help` and `-h` after each verb print the usage and exit 0, even with the flags of the verb.
    for args in [
        &["list", "--help"][..],
        &["list", "-h"],
        &["list", "--json", "--help"],
        &["approve", "--help"],
        &["approve", "-h"],
        &["approve", "--check", "--help"],
    ] {
        let (code, out) = site.run(args);
        assert_eq!(code, 0, "{args:?}: {out}");
        assert!(out.contains("harness schedule approve"), "{args:?}: {out}");
    }
    assert!(!site.state.join("agents-harness").exists(), "nothing is written");
    // Failing: the word `help` after a verb is an unknown argument (exit 2).
    let (code, out) = site.run(&["list", "help"]);
    assert_eq!(code, 2, "{out}");
}
