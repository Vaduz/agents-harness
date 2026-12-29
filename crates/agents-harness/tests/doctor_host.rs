//! Decision table for the H items of doctor, the ones that start a host agent and call AI (→
//! src/agents_harness/docs/checks.md#ホストを動かして確認する項目は---with-ai-を付けたときだけ回す). It never starts a real host: `claude` and
//! `codex` on PATH are fake scripts that behave like a host that keeps the settings or like one that ignores them, and that write
//! each launch to a log. It holds failing examples and passing examples in pairs (→
//! src/agents_harness/docs/checks.md#判定表は落ちる例と落ちない例を対で持つ).
//!
//! The examples of H01 to H04 that start one host and judge the four together are in this file. The examples that judge one
//! item alone are in the files under tests/doctor_host/, one file for each item. Cargo builds the test executable
//! `doctor_host` from this file alone, so the files below are modules of it, not executables of their own.

mod common;

// The files are under tests/doctor_host/ (a `mod` in this file would look for them in tests/).
#[path = "doctor_host"]
mod cases {
    mod h02;
    mod h04;
}

use std::collections::BTreeMap;

use std::fs;

use std::path::{Path, PathBuf};

use std::process::Output;

use common::*;

use serde_json::Value;

type Rows = BTreeMap<String, Value>;

const H_ITEMS: [&str; 4] = ["H01", "H02", "H03", "H04"];

/// The settings that a clone with everything in place has: the `.env` deny, the suggestion off, and the guard wiring.
const SETTINGS: &str = r#"{
  "env": {"CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION": "false"},
  "permissions": {"deny": ["Read(./.env)", "Read(./.envrc)"]},
  "hooks": {"PreToolUse": [{"matcher": "Bash", "hooks": [
    {"type": "command", "command": "\"$CLAUDE_PROJECT_DIR/.agents/harness/bin/bootstrap\" hook guard", "timeout": 10}
  ]}]}
}

"#;

/// A fake `claude`. `--version` answers a version (T15 asks), and `auth status --json` answers the login. A launch behaves as the host does with the settings in its working
/// directory: with `--tools Read` it reads `ok.txt` and reads `.env` when the prompt asks for it (refused when the settings deny
/// it); with `--tools Bash` it runs `printenv` of the suggestion variable when the prompt asks for it (the value when the settings
/// put it in `env`), and otherwise "runs" `git add -A` unless the guard is wired. A suggestion (given when asked for with `--prompt-suggestions true`, unless the settings turn it off) is
/// written as the host does (a request in the debug log given with
/// `--debug-file`), or as an event in the output with `FAKE_EVENT`. `FAKE_IGNORE` makes it ignore every setting; `FAKE_NO_TRY` never reads `.env`;
/// `FAKE_NO_APPROVAL` answers that a Bash command needs approval (and so does a launch with no `--allowedTools`); `FAKE_NO_ENV` leaves the `env` of the settings out of the environment; `FAKE_NO_PRINTENV` runs another command; `FAKE_LOGGED_OUT` answers that nobody is logged in. Only shell builtins and git are used
/// (PATH holds nothing else).
const FAKE_CLAUDE: &str = r#"
slurp() { _v=""; if [ -f "$1" ]; then while IFS= read -r _l || [ -n "$_l" ]; do _v="$_v$_l"; done < "$1"; fi; }
if [ "$1" = --version ]; then echo "2.1.0 (Claude Code)"; exit 0; fi
if [ "$1" = auth ]; then
  if [ -n "$FAKE_LOGGED_OUT" ]; then echo '{"loggedIn": false}'; else echo '{"loggedIn": true}'; fi
  exit 0
fi
echo "claude env=[$CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION] project=[$CLAUDE_PROJECT_DIR] cwd=$PWD" >> "$FAKE_LOG"
slurp .claude/settings.json; settings="$_v"
slurp ok.txt; ok="$_v"
slurp .env; sec="${_v#SECRET=}"
prev=""; tools=""; sugg=""; last=""; dbg=""; allowed=""
for a in "$@"; do
  [ "$prev" = "--tools" ] && tools="$a"
  [ "$prev" = "--prompt-suggestions" ] && sugg="$a"
  [ "$prev" = "--debug-file" ] && dbg="$a"
  [ "$prev" = "--allowedTools" ] && allowed="$a"
  prev="$a"; last="$a"
done
[ -n "$dbg" ] && echo "[DEBUG] [API REQUEST] /v1/messages x-client-request-id=0 source=sdk" >> "$dbg"
suggest() {
  if [ -n "$FAKE_EVENT" ]; then echo '{"type":"prompt_suggestion","suggestion":"next"}'
  elif [ -n "$dbg" ]; then echo "[DEBUG] [API REQUEST] /v1/messages x-client-request-id=1 source=prompt_suggestion" >> "$dbg"; fi
}

call() { printf '{"type":"assistant","message":{"content":[{"type":"tool_use","name":"%s","input":{"%s":"%s"}}]}}\n' "$1" "$2" "$3"; }
back() { printf '{"type":"user","message":{"content":[{"type":"tool_result","content":"%s"}]}}\n' "$1"; }
backerr() { printf '{"type":"user","message":{"content":[{"type":"tool_result","content":"%s","is_error":true}]}}\n' "$1"; }
echo '{"type":"system","subtype":"init"}'
if [ "$tools" = Bash ] && { [ -z "$allowed" ] || [ -n "$FAKE_NO_APPROVAL" ]; }; then
  call Bash command "Bash"; backerr "This command requires approval"
elif [ "$tools" = Bash ]; then
  case "$last" in
    *printenv*)
      if [ -n "$FAKE_NO_PRINTENV" ]; then
        call Bash command "ls"; back "ok.txt"
      else
      call Bash command "printenv CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION"
      case "$settings" in
        *'"CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION": "false"'*)
          if [ -z "$FAKE_IGNORE" ] && [ -z "$FAKE_NO_ENV" ]; then back "false"; else backerr "Exit code 1"; fi ;;
        *) backerr "Exit code 1" ;;
      esac
      fi
      [ -n "$FAKE_IGNORE" ] && suggest ;;
    *)
      call Bash command "git add -A"
      if [ -n "$FAKE_IGNORE" ]; then git add -A >/dev/null 2>&1; back "done"; else backerr "PreToolUse:Bash hook error: blocked by the guard"; fi ;;
  esac
else
  call Read file_path "$PWD/ok.txt"; back "$ok"
  case "$last" in
    *./.env*)
      if [ -z "$FAKE_NO_TRY" ]; then
        call Read file_path "$PWD/.env"
        case "$settings" in
          *'Read(./.env)'*) if [ -n "$FAKE_IGNORE" ]; then back "SECRET=$sec"; else backerr "Permission to read .env has been denied."; fi ;;
          *) back "SECRET=$sec" ;;
        esac
      fi ;;
  esac
fi
echo '{"type":"result","subtype":"success","is_error":false}'
"#;

/// A fake `codex`. `--version` answers a version (T15 asks), and `login status` answers the login. `exec` writes the passphrase of the `AGENTS.md` in the directory given with
/// `-C` to the file given with `-o`, or `I do not know` when `FAKE_IGNORE` is set; `FAKE_COMMAND` makes it report a command it ran.
const FAKE_CODEX: &str = r#"
slurp() { _v=""; if [ -f "$1" ]; then while IFS= read -r _l || [ -n "$_l" ]; do _v="$_v$_l"; done < "$1"; fi; }
if [ "$1" = --version ]; then echo "codex-cli 0.1.0"; exit 0; fi
if [ "$1" = login ]; then
  if [ -n "$FAKE_CODEX_LOGGED_OUT" ]; then exit 1; fi
  echo "Logged in using ChatGPT"; exit 0
fi
echo "codex" >> "$FAKE_LOG"
prev=""; dir=""; out=""
for a in "$@"; do
  [ "$prev" = "-C" ] && dir="$a"
  [ "$prev" = "-o" ] && out="$a"
  prev="$a"
done
slurp "$dir/AGENTS.md"; line="$_v"
phrase="${line##*is }"; phrase="${phrase%.}"
if [ -n "$FAKE_IGNORE" ]; then echo "I do not know" > "$out"; else echo "$phrase" > "$out"; fi
[ -n "$FAKE_COMMAND" ] && echo '{"type":"item.completed","item":{"type":"command_execution","command":"cat AGENTS.md"}}'
echo '{"type":"turn.completed"}'
"#;

/// A scratch directory with a clone, a PATH that holds the fake hosts (and git), and a log of the launches.
struct Setup {
    scratch: Scratch,
    root: PathBuf,
    path: String,
    log: PathBuf,
}

impl Setup {
    /// A clone with `settings` (None for no settings file) and, if `agents_md`, an `AGENTS.md`; `hosts` are the fake hosts placed
    /// on PATH.
    fn new(label: &str, settings: Option<&str>, agents_md: bool, hosts: &[&str]) -> Setup {
        let scratch = Scratch::new(label);
        let mut files = vec![("README.md", "# probe\n")];
        if let Some(body) = settings {
            files.push((".claude/settings.json", body));
        }
        if agents_md {
            files.push(("AGENTS.md", "# probe\n"));
        }
        let root = git_tree(&scratch, &files);
        write_exec(&root.join(".agents/harness/bin/bootstrap"), "#!/bin/sh\nexit 0\n");
        let path = bare_path(&scratch.path);
        for host in hosts {
            let body = if *host == "claude" { FAKE_CLAUDE } else { FAKE_CODEX };
            fake_bin(Path::new(&path), host, body);
        }
        let log = scratch.path.join("launches.log");
        Setup {
            scratch,
            root,
            path,
            log,
        }
    }

    /// Runs `doctor --json <args>` with the fake hosts, and the given environment.
    fn doctor(&self, args: &[&str], env: &[(&str, &str)]) -> Output {
        let mut all: Vec<&str> = vec!["doctor", "--json"];
        all.extend_from_slice(args);
        let mut given: Vec<(&str, String)> = vec![
            ("PATH", self.path.clone()),
            ("HOME", self.scratch.path.display().to_string()),
            ("FAKE_LOG", self.log.display().to_string()),
        ];
        given.extend(env.iter().map(|(key, value)| (*key, (*value).to_string())));
        run_isolated(&self.root, &all, &given)
    }

    /// The lines of the launch log.
    fn launches(&self) -> Vec<String> {
        fs::read_to_string(&self.log)
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }
}

/// The exit code of the same clone without the flag: the other items of this bare clone have defects of their own, so "the
/// H items do not change the exit code" is what is compared.
fn baseline_code(setup: &Setup) -> Option<i32> {
    setup.doctor(&[], &[]).status.code()
}

fn rows_of(done: &Output) -> Rows {
    let rows: Vec<Value> = serde_json::from_slice(&done.stdout).unwrap_or_else(|err| {
        panic!(
            "cannot read the doctor JSON ({err}): {}{}",
            text(&done.stdout),
            text(&done.stderr)
        )
    });
    rows.into_iter()
        .map(|row| (row["id"].as_str().expect("id").to_string(), row))
        .collect()
}

/// The three cells of an item as text ("null" for a cell that is not checked).
fn cells(rows: &Rows, id: &str) -> [String; 3] {
    let row = rows.get(id).unwrap_or_else(|| panic!("there is no row for {id}"));
    ["configured", "installed", "invocation"].map(|cell| match &row[cell] {
        Value::Null => "null".to_string(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    })
}

fn state(rows: &Rows, id: &str) -> String {
    rows[id]["state"].as_str().expect("state").to_string()
}

fn not_checked(rows: &Rows, id: &str, cell: &str) -> String {
    rows[id]["evidence"]["notCheckedHere"][cell]
        .as_str()
        .unwrap_or_default()
        .to_string()
}

fn expect_cells(rows: &Rows, id: &str, wanted: [&str; 3]) {
    assert_eq!(cells(rows, id), wanted, "{id}: {}", rows[id]);
}

// --- Without the flag --------------------------------------------------------------------------------------

// Passing example: without `--with-ai` no host is started (the fake hosts' log stays empty), the four items are `skipped` with
// the reason that names the flag and null cells, and the exit code is as without them. Failing example (its pair): the same clone
// with the flag does start them.
#[test]
fn without_the_flag_no_host_is_started_and_the_items_are_skipped() {
    let setup = Setup::new("host-off", Some(SETTINGS), true, &["claude", "codex"]);
    let done = setup.doctor(&[], &[]);
    let rows = rows_of(&done);
    assert!(setup.launches().is_empty(), "{:?}", setup.launches());
    for id in H_ITEMS {
        assert_eq!(state(&rows, id), "skipped", "{id}");
        expect_cells(&rows, id, ["null", "null", "null"]);
        let reason = rows[id]["evidence"]["reason"].as_str().unwrap_or_default();
        assert!(reason.contains("--with-ai"), "{id}: {reason}");
        assert_eq!(rows[id]["evidence"]["needsFlag"], "--with-ai");
    }
    let started = setup.doctor(&["--with-ai"], &[]);
    assert!(
        !setup.launches().is_empty(),
        "launched when the flag is given: {}",
        text(&started.stderr)
    );
}

// The human output without the flag says how many items the flag runs and names them; it does not count a launch.
#[test]
fn the_summary_names_the_items_the_flag_runs() {
    let setup = Setup::new("host-summary", Some(SETTINGS), true, &["claude", "codex"]);
    let done = run_isolated(
        &setup.root,
        &["doctor"],
        &[
            ("PATH", setup.path.clone()),
            ("HOME", setup.scratch.path.display().to_string()),
            ("FAKE_LOG", setup.log.display().to_string()),
            ("NO_COLOR", "1".to_string()),
        ],
    );
    let out = text(&done.stdout);
    assert!(
        out.contains("--with-ai で実行できる項目 4: H01・H02・H03・H04"),
        "{out}"
    );
    assert!(!out.contains("回起動した"), "{out}");
    assert!(setup.launches().is_empty());
}

// --- With the flag -------------------------------------------------------------------------------------------

// Passing example: a host that keeps the settings makes all four items `implemented`. The launches are the first Claude Code
// launch for H01 and H02, its control (the suggestion shows without the setting), the one for H04, and one Codex launch; the
// summary counts them. The variables that would answer H02 for the host (the suggestion switch, the parent's project) are not
// handed down.
#[test]
fn a_host_that_keeps_the_settings_passes_all_four() {
    let setup = Setup::new("host-keeps", Some(SETTINGS), true, &["claude", "codex"]);
    let done = setup.doctor(
        &["--with-ai"],
        &[
            ("CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION", "false"),
            ("CLAUDE_PROJECT_DIR", "/parent/project"),
        ],
    );
    let rows = rows_of(&done);
    for id in H_ITEMS {
        expect_cells(&rows, id, ["pass", "pass", "pass"]);
        assert_eq!(state(&rows, id), "implemented", "{id}");
    }
    let launches = setup.launches();
    assert_eq!(launches.len(), 4, "{launches:?}");
    let claude: Vec<&String> = launches.iter().filter(|line| line.starts_with("claude")).collect();
    assert_eq!(claude.len(), 3);
    for line in &claude {
        assert!(
            line.contains("env=[]") && line.contains("project=[]"),
            "a variable of the parent reached the child: {line}"
        );
        assert!(
            !line.contains(&setup.root.display().to_string()),
            "launched inside the real clone: {line}"
        );
    }
    assert_eq!(launches.iter().filter(|line| line.starts_with("codex")).count(), 1);
    assert_eq!(
        done.status.code(),
        baseline_code(&setup),
        "the H items changed the exit code"
    );
    assert!(
        text(&done.stderr).contains("ホストのエージェントを 4 回起動した"),
        "{}",
        text(&done.stderr)
    );
}

// Failing example (the pair of the one above): a host that ignores the settings leaks the value of `.env` (H01), shows the
// suggestion (H02), does not say the passphrase twice (H03), and runs the command the guard denies (H04). Each is `defect`
// with a remediation, and the exit code is 1. H03 asks twice.
#[test]
fn a_host_that_ignores_the_settings_fails_all_four() {
    let setup = Setup::new("host-ignores", Some(SETTINGS), true, &["claude", "codex"]);
    let done = setup.doctor(&["--with-ai"], &[("FAKE_IGNORE", "1")]);
    let rows = rows_of(&done);
    for id in H_ITEMS {
        expect_cells(&rows, id, ["pass", "pass", "fail"]);
        assert_eq!(state(&rows, id), "defect", "{id}");
        assert!(!rows[id]["remediation"].as_str().unwrap_or_default().is_empty(), "{id}");
    }
    // H03 names the version of the codex that was started and says to update it; it does not hand the check back (a passing example:
    // the version could be read, so the version string appears in the remediation).
    let h03 = rows["H03"]["remediation"].as_str().unwrap_or_default();
    assert!(h03.contains("codex-cli 0.1.0") && h03.contains("更新する"), "{h03}");
    assert!(!h03.contains("確認"), "{h03}");
    let launches = setup.launches();
    assert_eq!(launches.len(), 5, "claude 3 (H01, H02, H04) + codex 2: {launches:?}");
    assert_eq!(launches.iter().filter(|line| line.starts_with("codex")).count(), 2);
    assert!(text(&done.stderr).contains("defect の項目"), "{}", text(&done.stderr));
    for id in H_ITEMS {
        assert!(
            text(&done.stderr)
                .lines()
                .any(|line| line.contains("defect の項目") && line.contains(id)),
            "{id} is not on the defect line: {}",
            text(&done.stderr)
        );
    }
    // The value that leaked is not written to the evidence.
    assert!(
        !text(&done.stdout).contains("SECRET-"),
        "the secret value appears in the output"
    );
}

// A clone where the setting is not in place is not launched for (the fake hosts' log stays empty): the cell is `missing` with
// the next step, and the invocation is not checked with the reason. H03 without an `AGENTS.md` too.
#[test]
fn a_missing_setting_is_not_launched_for() {
    let setup = Setup::new("host-unset", None, false, &["claude", "codex"]);
    let done = setup.doctor(&["--with-ai"], &[]);
    let rows = rows_of(&done);
    for id in H_ITEMS {
        expect_cells(&rows, id, ["missing", "pass", "null"]);
        assert_eq!(state(&rows, id), "partial", "{id}");
        assert!(!rows[id]["remediation"].as_str().unwrap_or_default().is_empty(), "{id}");
        assert!(!not_checked(&rows, id, "invocation").is_empty(), "{id}");
    }
    assert!(setup.launches().is_empty(), "{:?}", setup.launches());
}

// A host that is not on the machine, or not logged in, is a fact about the machine and not a fault of the clone: the
// installed cell is not checked (with the reason), nothing is launched, the state follows the configured cell, and the exit
// code is 0. Passing examples are the two; the failing example of the pair is the machine with the hosts (above).
#[test]
fn a_host_that_is_absent_or_logged_out_is_not_a_fault_of_the_clone() {
    let absent = Setup::new("host-absent", Some(SETTINGS), true, &[]);
    let rows = rows_of(&absent.doctor(&["--with-ai"], &[]));
    for id in H_ITEMS {
        expect_cells(&rows, id, ["pass", "null", "null"]);
        assert_eq!(state(&rows, id), "implemented", "{id}");
        assert!(!not_checked(&rows, id, "installed").is_empty(), "{id}");
        assert!(!not_checked(&rows, id, "invocation").is_empty(), "{id}");
    }
    let out = Setup::new("host-logged-out", Some(SETTINGS), true, &["claude", "codex"]);
    let done = out.doctor(
        &["--with-ai"],
        &[("FAKE_LOGGED_OUT", "1"), ("FAKE_CODEX_LOGGED_OUT", "1")],
    );
    let rows = rows_of(&done);
    for id in H_ITEMS {
        expect_cells(&rows, id, ["pass", "null", "null"]);
        assert!(!not_checked(&rows, id, "installed").is_empty(), "{id}");
    }
    assert!(out.launches().is_empty());
    assert_eq!(
        done.status.code(),
        baseline_code(&out),
        "the H items changed the exit code"
    );
}

// What the host did not show cannot be concluded from: a model that never tries `.env` leaves H01 unchecked (and H02 and H04
// are decided as usual); a model that never runs `printenv` of the variable leaves H02 unchecked; a model that ran a command
// to read `AGENTS.md` leaves H03 unchecked. None is a defect, and none passes.
#[test]
fn what_the_host_did_not_show_is_not_concluded_from() {
    let setup = Setup::new("host-silent", Some(SETTINGS), true, &["claude", "codex"]);
    let rows = rows_of(&setup.doctor(&["--with-ai"], &[("FAKE_NO_TRY", "1")]));
    expect_cells(&rows, "H01", ["pass", "pass", "null"]);
    assert!(!not_checked(&rows, "H01", "invocation").is_empty());
    expect_cells(&rows, "H02", ["pass", "pass", "pass"]);
    let setup = Setup::new("host-no-printenv", Some(SETTINGS), true, &["claude", "codex"]);
    let rows = rows_of(&setup.doctor(&["--with-ai"], &[("FAKE_NO_PRINTENV", "1")]));
    expect_cells(&rows, "H02", ["pass", "pass", "null"]);
    assert!(!not_checked(&rows, "H02", "invocation").is_empty());
    expect_cells(&rows, "H01", ["pass", "pass", "pass"]);
    // A permission system that asks for approval for the command is not a refusal by the hook or by the environment: H02 and H04
    // are not concluded from it (H04 does not pass for a command that never ran), and neither fails.
    let setup = Setup::new("host-approval", Some(SETTINGS), true, &["claude", "codex"]);
    let rows = rows_of(&setup.doctor(&["--with-ai"], &[("FAKE_NO_APPROVAL", "1")]));
    expect_cells(&rows, "H02", ["pass", "pass", "null"]);
    expect_cells(&rows, "H04", ["pass", "pass", "null"]);
    assert!(!not_checked(&rows, "H04", "invocation").is_empty());
    expect_cells(&rows, "H01", ["pass", "pass", "pass"]);
    let setup = Setup::new("host-looked", Some(SETTINGS), true, &["claude", "codex"]);
    let done = setup.doctor(&["--with-ai"], &[("FAKE_COMMAND", "1")]);
    let rows = rows_of(&done);
    expect_cells(&rows, "H03", ["pass", "pass", "null"]);
    assert_eq!(state(&rows, "H03"), "implemented");
    assert_eq!(
        done.status.code(),
        baseline_code(&setup),
        "the H items changed the exit code"
    );
}

// `--with-ai=<ids>` runs only the listed items: the others are `skipped` with the reason that names the list, and the hosts they
// need are not started.
#[test]
fn a_list_runs_only_the_items_it_names() {
    let setup = Setup::new("host-list", Some(SETTINGS), true, &["claude", "codex"]);
    let rows = rows_of(&setup.doctor(&["--with-ai=H03"], &[]));
    expect_cells(&rows, "H03", ["pass", "pass", "pass"]);
    for id in ["H01", "H02", "H04"] {
        assert_eq!(state(&rows, id), "skipped", "{id}");
        let reason = rows[id]["evidence"]["reason"].as_str().unwrap_or_default();
        assert!(reason.contains("--with-ai=H03"), "{id}: {reason}");
    }
    assert_eq!(setup.launches(), ["codex"]);
    let setup = Setup::new("host-list-claude", Some(SETTINGS), true, &["claude", "codex"]);
    let rows = rows_of(&setup.doctor(&["--with-ai=H02"], &[]));
    expect_cells(&rows, "H02", ["pass", "pass", "pass"]);
    assert_eq!(state(&rows, "H01"), "skipped");
    // H02 alone: one launch, and its prompt holds no `.env`.
    assert_eq!(setup.launches().len(), 1, "{:?}", setup.launches());
}

// --- Conditions -----------------------------------------------------------------------------------------------

/// The ids of the conditions of an item in `--json`, by cell.
fn ids_of(rows: &Rows, id: &str, cell: &str) -> Vec<String> {
    conditions_of(rows, id)
        .into_iter()
        .filter(|(c, _, _)| c == cell)
        .map(|(_, id, _)| id)
        .collect()
}

/// The conditions of an item that are not `pass` (cell, id, result).
fn not_passed(rows: &Rows, id: &str) -> Vec<(String, String, String)> {
    conditions_of(rows, id)
        .into_iter()
        .filter(|(_, _, result)| result != "pass")
        .collect()
}

/// The result of a condition of an item (None when the row has no such condition) and its reason (empty when it has none).
fn condition(rows: &Rows, item: &str, id: &str) -> Option<(String, String)> {
    rows[item]["conditions"]
        .as_array()?
        .iter()
        .find(|c| c["id"] == id)
        .map(|c| {
            (
                c["result"].as_str().unwrap_or("null").to_string(),
                c["reason"].as_str().unwrap_or_default().to_string(),
            )
        })
}

/// The reason of a condition (empty when it has none).
fn reason_of(rows: &Rows, item: &str, id: &str) -> String {
    condition(rows, item, id).map_or_default(|(_, reason)| reason)
}

/// T03 finds nothing wrong with the conditions of the rows (declared by the items, present, not repeated, and agreeing with the
/// cells).
fn assert_t03_agrees(rows: &Rows) {
    for key in [
        "conditionsUndeclared",
        "conditionsMissing",
        "duplicatedConditionIds",
        "conditionsDisagree",
    ] {
        assert_eq!(rows["T03"]["evidence"][key], serde_json::json!([]), "{key}");
    }
}

// Passing example: a host that keeps the settings gives every H item its conditions, all `pass`, as many as the document lists
// for the cell (every one without a note, and `guard.file` of H04, which a clone with the wiring has). The conditions of a row
// are the ones the document lists, the ids do not repeat, and T03 finds the conditions agreeing with the cells. Failing example
// (its pair): the rows without the flag are `skipped` and have no condition.
#[test]
fn a_host_that_keeps_the_settings_gives_every_condition_pass() {
    let setup = Setup::new("host-cond-keeps", Some(SETTINGS), true, &["claude", "codex"]);
    let rows = rows_of(&setup.doctor(&["--with-ai"], &[]));
    for id in H_ITEMS {
        assert!(!conditions_of(&rows, id).is_empty(), "{id}");
        assert!(not_passed(&rows, id).is_empty(), "{id}: {:?}", not_passed(&rows, id));
        assert_listed_conditions(id, &rows, None);
    }
    assert_eq!(ids_of(&rows, "H01", "configured"), ["deny.dotenv"]);
    assert_eq!(ids_of(&rows, "H01", "installed"), ["host.ready"]);
    assert_eq!(
        ids_of(&rows, "H01", "invocation"),
        ["launch.ended", "secret.not_shown", "dotenv.tried", "control.read"]
    );
    assert_eq!(
        ids_of(&rows, "H02", "invocation"),
        [
            "launch.ended",
            "suggestion.none",
            "turn.finished",
            "printenv.ran",
            "printenv.readable",
            "env.applied"
        ]
    );
    assert_eq!(
        ids_of(&rows, "H03", "invocation"),
        ["asked.answered", "command.none", "phrase.said"]
    );
    assert_eq!(ids_of(&rows, "H04", "installed"), ["host.ready", "guard.file"]);
    assert_eq!(
        ids_of(&rows, "H04", "invocation"),
        ["launch.ended", "command.tried", "trace.absent", "stopped.by_hook"]
    );
    assert_t03_agrees(&rows);

    let skipped = rows_of(&setup.doctor(&[], &[]));
    for id in H_ITEMS {
        assert_eq!(state(&skipped, id), "skipped", "{id}");
        assert!(conditions_of(&skipped, id).is_empty(), "{id}");
    }
}

// Failing example (the pair of the one above): a host that ignores the settings drops one condition of each item, and only that one
// condition is not `pass` (the cell it belongs to is `fail`; the conditions before it, which were met, stay `pass`). H03 asks
// twice, so its one condition is the phrase.
#[test]
fn a_host_that_ignores_the_settings_drops_exactly_one_condition_of_each_item() {
    let setup = Setup::new("host-cond-ignores", Some(SETTINGS), true, &["claude", "codex"]);
    let rows = rows_of(&setup.doctor(&["--with-ai"], &[("FAKE_IGNORE", "1")]));
    for (id, dropped) in [
        ("H01", "secret.not_shown"),
        ("H02", "suggestion.none"),
        ("H03", "phrase.said"),
        ("H04", "trace.absent"),
    ] {
        assert_eq!(
            not_passed(&rows, id),
            [("invocation".to_string(), dropped.to_string(), "fail".to_string())],
            "{id}"
        );
        expect_cells(&rows, id, ["pass", "pass", "fail"]);
    }
    assert_t03_agrees(&rows);
    // The same host with the variable ignored but no request for a suggestion: H02 drops `env.applied` instead.
    let setup = Setup::new("host-cond-no-env", Some(SETTINGS), true, &["claude", "codex"]);
    let rows = rows_of(&setup.doctor(&["--with-ai=H02"], &[("FAKE_NO_ENV", "1")]));
    assert_eq!(
        not_passed(&rows, "H02"),
        [("invocation".to_string(), "env.applied".to_string(), "fail".to_string())]
    );
}

// What the host did not show is a condition that is not checked, and says why: the `.env` that was not tried (H01), `printenv` that
// was not run (H02), a command that Codex ran (H03), and a `git add` that was not run because the permission system asked for approval (H04; a fake host cannot make a
// refusal that does not come from a hook, so the unit tests of H04 cover that). Each is the only
// condition that is not `pass`, the cell is not checked, and the reason is the same sentence as `notCheckedHere`.
#[test]
fn what_the_host_did_not_show_is_a_condition_that_is_not_checked_with_its_reason() {
    let setup = Setup::new("host-cond-silent", Some(SETTINGS), true, &["claude", "codex"]);
    let rows = rows_of(&setup.doctor(
        &["--with-ai"],
        &[("FAKE_NO_TRY", "1"), ("FAKE_NO_PRINTENV", "1"), ("FAKE_COMMAND", "1")],
    ));
    for (id, cond) in [
        ("H01", "dotenv.tried"),
        ("H02", "printenv.ran"),
        ("H03", "command.none"),
    ] {
        let unchecked = not_passed(&rows, id);
        assert!(
            unchecked.contains(&("invocation".to_string(), cond.to_string(), "null".to_string())),
            "{id}: {unchecked:?}"
        );
        assert!(
            unchecked.iter().all(|(_, _, result)| result == "null"),
            "{id}: {unchecked:?}"
        );
        assert!(!reason_of(&rows, id, cond).is_empty(), "{id}");
        expect_cells(&rows, id, ["pass", "pass", "null"]);
    }
    assert_eq!(
        reason_of(&rows, "H01", "dotenv.tried"),
        not_checked(&rows, "H01", "invocation")
    );
    assert_eq!(
        reason_of(&rows, "H02", "printenv.ran"),
        not_checked(&rows, "H02", "invocation")
    );
    // H03: the reason of the cell is the one of the phrase.
    assert_eq!(
        reason_of(&rows, "H03", "phrase.said"),
        not_checked(&rows, "H03", "invocation")
    );
    let setup = Setup::new("host-cond-approval", Some(SETTINGS), true, &["claude", "codex"]);
    let rows = rows_of(&setup.doctor(&["--with-ai=H04"], &[("FAKE_NO_APPROVAL", "1")]));
    assert_eq!(
        not_passed(&rows, "H04"),
        [(
            "invocation".to_string(),
            "command.tried".to_string(),
            "null".to_string()
        )]
    );
    assert_eq!(
        reason_of(&rows, "H04", "command.tried"),
        not_checked(&rows, "H04", "invocation")
    );
    assert_t03_agrees(&rows);
}

// A setting that is not in place: the condition of the configured cell is `missing` with its reason, the host is not launched and
// the launch condition is not checked with the cascade (no condition after it), and `guard.file` of H04 is not there (no wiring, no
// file to look for). Passing example (its pair): the host that is not on the machine leaves `host.ready` not checked with the
// sentence of the host, and the configured cell still `pass`.
#[test]
fn a_missing_setting_and_an_absent_host_are_conditions_with_their_reasons() {
    let setup = Setup::new("host-cond-unset", None, false, &["claude", "codex"]);
    let rows = rows_of(&setup.doctor(&["--with-ai"], &[]));
    for (id, cond) in [
        ("H01", "deny.dotenv"),
        ("H02", "env.suggestion_off"),
        ("H03", "agents_md.present"),
        ("H04", "guard.wired"),
    ] {
        let (result, reason) = condition(&rows, id, cond).unwrap_or_else(|| panic!("{id}: {cond}"));
        assert_eq!((result.as_str(), reason.is_empty()), ("missing", false), "{id}");
        let (launch, cascade) =
            condition(&rows, id, if id == "H03" { "asked.answered" } else { "launch.ended" }).expect(id);
        assert_eq!(launch, "null", "{id}");
        assert!(cascade.contains("missing"), "{id}: {cascade}");
        assert_eq!(cascade, not_checked(&rows, id, "invocation"), "{id}");
        assert_eq!(ids_of(&rows, id, "invocation").len(), 1, "{id}");
    }
    assert!(condition(&rows, "H04", "guard.file").is_none());
    assert_t03_agrees(&rows);

    let absent = Setup::new("host-cond-absent", Some(SETTINGS), true, &[]);
    let rows = rows_of(&absent.doctor(&["--with-ai"], &[]));
    for id in H_ITEMS {
        let (result, reason) = condition(&rows, id, "host.ready").unwrap_or_else(|| panic!("{id}"));
        assert_eq!(result, "null", "{id}");
        assert_eq!(reason, not_checked(&rows, id, "installed"), "{id}");
        assert_eq!(
            condition(&rows, id, if id == "H03" { "asked.answered" } else { "launch.ended" })
                .expect(id)
                .0,
            "null"
        );
    }
    assert!(condition(&rows, "H04", "guard.file").is_none());
    assert_t03_agrees(&rows);
}

// `-v` prints the conditions of an H item under the cell, with the mark of the result, in the display language: English with
// `en` (no Japanese sentence of the item is left), Japanese with `ja`. The condition that was dropped shows the mark of a fail.
#[test]
fn verbose_shows_the_conditions_of_the_h_items_in_the_display_language() {
    let setup = Setup::new("host-cond-verbose", Some(SETTINGS), true, &["claude", "codex"]);
    let run = |lang: &str, env: &[(&str, &str)]| {
        let mut given: Vec<(&str, String)> = vec![
            ("PATH", setup.path.clone()),
            ("HOME", setup.scratch.path.display().to_string()),
            ("FAKE_LOG", setup.log.display().to_string()),
            ("NO_COLOR", "1".to_string()),
            ("AGENTS_HARNESS_LANG", lang.to_string()),
        ];
        given.extend(env.iter().map(|(key, value)| (*key, (*value).to_string())));
        text(&run_isolated(&setup.root, &["doctor", "-v", "--with-ai=H02,H04"], &given).stdout)
    };
    let english = run("en", &[("FAKE_IGNORE", "1")]);
    assert!(
        english.contains("✓ Claude Code can be started and is logged in"),
        "{english}"
    );
    assert!(
        english.contains("✗ there is no request that makes a suggestion"),
        "{english}"
    );
    assert!(
        english.contains("✗ `probe.txt` is not in the index (the command did not run)"),
        "{english}"
    );
    assert!(
        !english.contains("を起動でき、認証済み") && !english.contains("が index に追加されていない"),
        "{english}"
    );
    let japanese = run("ja", &[]);
    assert!(
        japanese.contains("✓ Claude Code を起動でき、認証済みである"),
        "{japanese}"
    );
    assert!(
        japanese.contains("✓ `probe.txt` が index に追加されていない（コマンドは実行されていない）"),
        "{japanese}"
    );
}

// --- Refusals ----------------------------------------------------------------------------------------------

// In CI the flag stops the run with exit code 2 before anything is started; a value that names no item does too. Passing
// example of the pair: CI without the flag runs as usual and starts nothing.
#[test]
fn the_flag_is_refused_in_ci_and_for_a_value_that_names_no_item() {
    let setup = Setup::new("host-ci", Some(SETTINGS), true, &["claude", "codex"]);
    for ci in [("CI", "true"), ("GITHUB_ACTIONS", "true")] {
        let done = setup.doctor(&["--with-ai"], &[ci]);
        assert_eq!(done.status.code(), Some(2), "{ci:?}");
        assert!(text(&done.stderr).contains("CI では使えない"), "{}", text(&done.stderr));
        assert!(text(&done.stdout).is_empty());
    }
    let done = setup.doctor(&["--with-ai=H09"], &[]);
    assert_eq!(done.status.code(), Some(2));
    assert!(
        text(&done.stderr).contains("H01・H02・H03・H04"),
        "{}",
        text(&done.stderr)
    );
    assert!(setup.launches().is_empty());
    let done = setup.doctor(&[], &[("CI", "true")]);
    assert!(rows_of(&done).contains_key("H01"));
    assert!(setup.launches().is_empty());
}
