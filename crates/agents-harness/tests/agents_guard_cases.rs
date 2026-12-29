//! Decision table for `guard-cases` (→ docs/decisions/sync.md#mise-に置き場が在るときは-mise-install-を呼ばない). It holds failing examples and passing examples in pairs
//! (→ src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ).
//!
//! The decision table is a TOML file. Besides the rules, the cases cover a file that cannot be read as UTF-8 and a
//! substitution of an unknown key.
//!
//! Rule decisions are checked against the real guard (`hook guard` of the built binary). A
//! fake guard (sh) is used for only two groups of cases: forms the real guard cannot produce (the guard exits with a
//! failure, output that is not JSON, output that has only systemMessage), and the record of how the guard is launched
//! (arguments, cwd, CLAUDE_PROJECT_DIR, standard input, and the marker and settings of the temporary repository). The
//! fake guard is selected with `AGENTS_HARNESS_GUARD_CASES_EXE` (an override that only guard-cases reads, for the
//! decision table). The fake guard decides as follows, and records how it was launched on every call.
//!
//! - Contains deploy → ask on the Claude path, deny on the Codex path (agent=codex).
//! - Contains app.sqlite3 → deny if it is the owner (the settings' db_owner_marker is empty, or the repoRoot of
//!   `.git/<marker>` points to cwd).
//! - Contains GUARD_FAILS, BAD_OUTPUT or SYSTEM_ONLY → exit 3 with 300 characters of standard error output, output that
//!   is not JSON, or output that has only systemMessage.
//! - Otherwise outputs nothing (passes through).
//!
//! The child's environment is built from empty (`run_isolated`). Keeping the outer CLAUDE_PROJECT_DIR would change the
//! target clone. TMPDIR points inside the temporary directory, so that the test also checks that the temporary
//! repository of an owner row is removed.
mod common;

use std::fs;
use std::path::PathBuf;

use common::{Scratch, fake_bin, git_tree, run_isolated, text, write};

const CASES: &str = ".config/agent-harness-cases.toml";
const PYTHON_CASES: &str = ".config/agent-harness-cases.py";
const FILLED: &str = "[guard]\nname = \"probe\"\nirreversible_scripts = [\"deploy\"]\n";
const NAMELESS: &str = "[guard]\nirreversible_scripts = [\"deploy\"]\n";
const DEPLOY: &str = "mise exec -- npm run deploy";
const DB_TOML: &str = "[guard]\ndb_paths = [\"db\"]\ndb_owner_marker = \"db-owner.json\"\n";
const DB_FILE: &str = "git checkout -- db/app.sqlite3";

/// Content of the fake guard (`LOG` is replaced with the location of the record).
const FAKE_GUARD: &str = r#"log='LOG'
payload=$(cat)
here=$(pwd -P)
marker=$(sed -n 's/^db_owner_marker = "\(.*\)"$/\1/p' .config/agent-harness.toml 2>/dev/null)
{
  printf '%s\n' '--- call'
  printf 'args=%s\n' "$*"
  printf 'cwd=%s\n' "$here"
  printf 'project=%s\n' "${CLAUDE_PROJECT_DIR-<unset>}"
  printf 'payload=%s\n' "$payload"
  if [ -n "$marker" ] && [ -f ".git/$marker" ]; then
    printf 'marker=%s\n' "$(cat ".git/$marker")"
  else
    printf 'marker=<none>\n'
  fi
  printf 'config<<\n'
  cat .config/agent-harness.toml 2>/dev/null
  printf '>>config\n'
} >> "$log"
case "$payload" in
  *GUARD_FAILS*) printf '%300s\n' '' | tr ' ' e >&2; exit 3 ;;
  *BAD_OUTPUT*) printf 'not json\n'; exit 0 ;;
  *SYSTEM_ONLY*) printf '{"systemMessage":"probe"}\n'; exit 0 ;;
esac
decision=
case "$payload" in
  *deploy*)
    case " $* " in
      *" agent=codex "*) decision=deny ;;
      *) decision=ask ;;
    esac ;;
  *app.sqlite3*)
    if [ -z "$marker" ]; then
      decision=deny
    elif grep -qF "\"repoRoot\": \"$here\"}" ".git/$marker" 2>/dev/null; then
      decision=deny
    fi ;;
esac
if [ -n "$decision" ]; then
  printf '{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"%s"}}\n' "$decision"
fi
exit 0"#;

/// The clone on which guard-cases is launched (`<scratch>/repo`), and the locations of the fake guard, its record and
/// TMPDIR.
struct Tree {
    scratch: Scratch,
    root: PathBuf,
    fake: PathBuf,
    log: PathBuf,
    tmp: PathBuf,
}

/// Builds the clone. `harness` is `.config/agent-harness.toml`, and `cases` is the TOML of the decision table (not
/// placed if None).
fn tree(label: &str, harness: Option<&str>, cases: Option<&str>) -> Tree {
    let scratch = Scratch::new(label);
    let mut files = Vec::new();
    if let Some(body) = harness {
        files.push((".config/agent-harness.toml", body));
    }
    if let Some(body) = cases {
        files.push((CASES, body));
    }
    let root = git_tree(&scratch, &files);
    let log = scratch.path.join("guard.log");
    let fake = fake_bin(
        &scratch.path.join("fake"),
        "guard",
        &FAKE_GUARD.replace("LOG", &log.display().to_string()),
    );
    let tmp = scratch.path.join("tmp");
    fs::create_dir_all(&tmp).unwrap();
    fs::create_dir_all(scratch.path.join("home")).unwrap();
    Tree {
        scratch,
        root,
        fake,
        log,
        tmp,
    }
}

/// Launches guard-cases and returns (exit code, standard output and standard error output). If `fake` is true, it
/// points to the fake guard.
fn run_with(tree: &Tree, args: &[&str], fake: bool, extra: &[(&str, String)]) -> (i32, String) {
    let mut all = vec!["guard-cases"];
    all.extend_from_slice(args);
    let mut env: Vec<(&str, String)> = vec![
        (
            "PATH",
            std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin".to_string()),
        ),
        ("HOME", tree.scratch.path.join("home").display().to_string()),
        ("TMPDIR", tree.tmp.display().to_string()),
    ];
    if fake {
        env.push(("AGENTS_HARNESS_GUARD_CASES_EXE", tree.fake.display().to_string()));
    }
    env.extend(extra.iter().cloned());
    let done = run_isolated(&tree.root, &all, &env);
    (
        done.status.code().unwrap_or(-1),
        format!("{}{}", text(&done.stdout), text(&done.stderr)),
    )
}

/// Runs with the real guard.
fn run(tree: &Tree) -> (i32, String) {
    run_with(tree, &[], false, &[])
}

/// The record of calls to the fake guard (one per call).
fn calls(tree: &Tree) -> Vec<String> {
    fs::read_to_string(&tree.log)
        .unwrap_or_default()
        .split("--- call\n")
        .filter(|call| !call.is_empty())
        .map(str::to_string)
        .collect()
}

/// One field of the record (the rest of the line that starts with `name=`).
fn field(call: &str, name: &str) -> String {
    let prefix = format!("{name}=");
    call.lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .unwrap_or_else(|| panic!("{name} is not in the record: {call}"))
        .to_string()
}

/// The content of `.config/agent-harness.toml` of the recorded temporary repository (the clone of cwd).
fn logged_config(call: &str) -> String {
    let start = call.find("config<<\n").expect("the recorded settings") + "config<<\n".len();
    let end = call.find(">>config").expect("the end of the recorded settings");
    call[start..end].to_string()
}

/// The content of TMPDIR (to check whether the temporary repository of an owner row was removed).
fn leftovers(tree: &Tree) -> Vec<String> {
    fs::read_dir(&tree.tmp)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().to_string())
        .collect()
}

/// A TOML basic string (quoted the same way as a JSON string).
fn q(text: &str) -> String {
    serde_json::to_string(text).unwrap()
}

/// One row of `[[config]]` or `[[codex]]`.
fn bash(table: &str, expect: &str, command: &str) -> String {
    format!("[[{table}]]\nexpect = {}\ncommand = {}\n\n", q(expect), q(command))
}

/// One row of `[[owner]]`. `owner` is written as a TOML value as is (true, false, "other").
fn owner(expect: &str, owner: &str, config: Option<&str>, command: &str, description: &str) -> String {
    let config = config.map_or_default(|body| format!("config = {}\n", q(body)));
    format!(
        "[[owner]]\nexpect = {}\nowner = {owner}\n{config}command = {}\ndescription = {}\n\n",
        q(expect),
        q(command),
        q(description)
    )
}

/// A correct file whose values are taken from the settings (it does not contradict the decisions). The owner rows are
/// one that uses the top-level owner_config and one that has its own config.
fn passing() -> String {
    let scripted = "mise exec -- npm run ${guard.irreversible_scripts[0]}";
    format!(
        "owner_config = {}\n\n{}{}{}{}{}",
        q(DB_TOML),
        bash("config", "ask", scripted),
        bash("config", "allow", "echo hello"),
        bash("codex", "deny", scripted),
        owner("deny", "true", None, DB_FILE, "持ち主: ファイルを名指しした破棄"),
        owner(
            "allow",
            "false",
            Some(DB_TOML),
            DB_FILE,
            "持ち主でない: 名指しの破棄は許す"
        ),
    )
}

/// Runs with the real guard and checks the exit code and parts of the output. It also checks that the temporary
/// repository of an owner row was removed.
fn check(label: &str, harness: &str, cases: Option<&str>, want: i32, present: &[&str], absent: &[&str]) {
    let tree = tree("guard-cases", Some(harness), cases);
    let (code, output) = run(&tree);
    assert_eq!(code, want, "{label}: exit code\n{output}");
    for part in present {
        assert!(
            output.contains(part),
            "{label}: {part:?} is missing from the output\n{output}"
        );
    }
    for part in absent {
        assert!(
            !output.contains(part),
            "{label}: {part:?} is present in the output\n{output}"
        );
    }
    assert!(leftovers(&tree).is_empty(), "{label}: a temporary directory remains");
}

#[test]
fn python_cases_ported() {
    let mismatch = owner("allow", "true", Some(DB_TOML), DB_FILE, "わざと食い違う");
    let unknown_key = bash("config", "allow", "echo ${guard.no_such_module_probe}");
    let missing_parts = "[[owner]]\nexpect = \"deny\"\nowner = true\ncommand = \"x\"\n";
    // (description, TOML, content of the decision table, expected exit code, strings that must be in the output,
    // strings that must not be in the output)
    #[allow(clippy::type_complexity)]
    let cases: Vec<(&str, &str, Option<String>, i32, Vec<String>, Vec<String>)> = vec![
        // --- presence of the file ---
        (
            "a clone without the file gives 0 and says it was not run",
            FILLED,
            None,
            0,
            vec![format!(
                "0 config + 0 owner cases, 0 failures・{CASES} が無いので、固有の guard のテーブルテストは実行していない"
            )],
            vec!["Python 版の形".into()],
        ),
        (
            "a clone where the file exists and passes gives 0 and prints the number of rows run",
            FILLED,
            Some(passing()),
            0,
            vec![format!("3 config + 2 owner cases, 0 failures（{CASES}）\n")],
            vec!["expected=".into()],
        ),
        // --- broken files ---
        (
            "a TOML syntax error gives 1",
            FILLED,
            Some("[[config]\n".into()),
            1,
            vec![format!("{CASES} を読み込めない: "), "TOML の書き方が合わない（1 行 ".into()],
            vec![],
        ),
        (
            "a table shape error gives 1",
            FILLED,
            Some(bash("config", "maybe", "echo x")),
            1,
            vec![
                format!("{CASES} の表の形が違う: 1 件\n"),
                "  config[0] の expect が allow・ask・deny のどれでもない: \"maybe\"\n".into(),
            ],
            vec![],
        ),
        (
            "a shape error in the owner table gives 1",
            FILLED,
            Some(missing_parts.into()),
            1,
            vec![
                "の表の形が違う: 2 件\n".into(),
                "  owner[0] に description が無い\n".into(),
                "  owner[0] に config が無く、owner_config も無い\n".into(),
            ],
            vec![],
        ),
        (
            "a correct file with no rows gives 0",
            FILLED,
            Some(String::new()),
            0,
            vec![format!("0 config + 0 owner cases, 0 failures（{CASES}）\n")],
            vec!["が無いので".into()],
        ),
        // --- contradiction with the decision ---
        (
            "a deny row that disagrees with the decision gives 1",
            FILLED,
            Some(bash("config", "deny", "echo hello")),
            1,
            vec![
                "1 config + 0 owner cases, 1 failures".into(),
                "\n  expected=deny  actual=allow  echo hello\n".into(),
            ],
            vec![],
        ),
        (
            "an allow row that disagrees with the decision gives 1",
            FILLED,
            Some(bash("config", "allow", DEPLOY)),
            1,
            vec!["1 failures".into(), format!("\n  expected=allow actual=ask    {DEPLOY}\n")],
            vec![],
        ),
        (
            "0 if there is no disagreement",
            FILLED,
            Some(bash("config", "ask", DEPLOY) + &bash("config", "allow", "echo hello")),
            0,
            vec!["2 config + 0 owner cases, 0 failures".into()],
            vec!["expected=".into()],
        ),
        (
            "a disagreement in a Codex row gives 1",
            FILLED,
            Some(bash("codex", "ask", DEPLOY)),
            1,
            vec![format!("\n  expected=ask   actual=deny   codex: {DEPLOY}\n")],
            vec![],
        ),
        (
            "a disagreement in an owner row gives 1",
            FILLED,
            Some(mismatch.clone()),
            1,
            vec!["\n  expected=allow actual=deny   OWNER: わざと食い違う\n".into()],
            vec![],
        ),
        // --- names of substitutions (an unknown key is reported) ---
        (
            "an unknown placeholder key gives 1 and prints the key name",
            FILLED,
            Some(unknown_key),
            1,
            vec![
                "の表の形が違う: 1 件\n".into(),
                "  config[0] の command: ${guard.no_such_module_probe} の no_such_module_probe は [guard] のキーでない\n"
                    .into(),
            ],
            vec![],
        ),
        // --- guard.name is empty ---
        (
            "with an empty guard.name, config rows are not run and it gives 0",
            NAMELESS,
            Some(bash("config", "deny", "echo hello")),
            0,
            vec![format!(
                "0 config + 0 owner cases, 0 failures（{CASES}）・設定に依存する行は実行していない（TOML の guard.name が空）"
            )],
            vec!["expected=".into()],
        ),
        (
            "with an empty guard.name and no config rows, no reason is printed",
            NAMELESS,
            Some(String::new()),
            0,
            vec![format!("0 config + 0 owner cases, 0 failures（{CASES}）\n")],
            vec!["guard.name が空".into()],
        ),
        (
            "owner rows are run even with an empty guard.name",
            NAMELESS,
            Some(mismatch),
            1,
            vec![
                "0 config + 1 owner cases, 1 failures".into(),
                "OWNER: わざと食い違う".into(),
            ],
            vec![],
        ),
    ];
    for (label, harness, body, want, present, absent) in &cases {
        let present: Vec<&str> = present.iter().map(String::as_str).collect();
        let absent: Vec<&str> = absent.iter().map(String::as_str).collect();
        check(label, harness, body.as_deref(), *want, &present, &absent);
    }
}

#[test]
fn help_and_arguments() {
    let tree = tree("guard-cases-args", None, None);
    for flag in ["--help", "-h", "help"] {
        let (code, output) = run_with(&tree, &[flag], false, &[]);
        assert_eq!(code, 0, "{flag}: {output}");
        assert!(output.contains("    harness guard-cases\n"), "{flag}: {output}");
        assert!(output.contains("${guard.<キー>}"), "{flag}: {output}");
    }
    // Passing an argument gives 2.
    let (code, output) = run_with(&tree, &["extra", "two"], false, &[]);
    assert_eq!(code, 2, "{output}");
    assert_eq!(output, "引数は取らない: extra two\n");
}

#[test]
fn unreadable_file_is_one_and_readable_is_zero() {
    // Failing example: a file that cannot be read as UTF-8 (an error at the load stage).
    let tree = tree("guard-cases-bytes", Some(FILLED), None);
    fs::write(tree.root.join(CASES), b"\xff\xfe[[config]]\n").unwrap();
    let (code, output) = run(&tree);
    assert_eq!(code, 1, "{output}");
    assert!(output.starts_with(&format!("{CASES} を読み込めない: ")), "{output}");
    // Passing example: it can be read after rewriting it as UTF-8 lines (there are no rows, so 0).
    fs::write(tree.root.join(CASES), "# 行は無い\n").unwrap();
    let (code, output) = run(&tree);
    assert_eq!(code, 0, "{output}");
}

#[test]
fn python_cases_file_is_not_read() {
    // Failing example: a clone that has only .py is the same as a clone without the decision table: it outputs that
    // nothing was run and gives 0 (a derived repository may delete what is copied only once).
    let tree = tree("guard-cases-py", Some(FILLED), None);
    write(
        &tree.root,
        PYTHON_CASES,
        "CONFIG_CASES = [(\"deny\", \"echo hello\")]\n",
    );
    let (code, output) = run(&tree);
    assert_eq!(code, 0, "{output}");
    assert_eq!(
        output,
        format!(
            "0 config + 0 owner cases, 0 failures・{CASES} が無いので、固有の guard のテーブルテストは実行していない\n"
        )
    );
    // Passing example: a clone that has both reads the .toml.
    write(&tree.root, CASES, &bash("config", "ask", DEPLOY));
    let (code, output) = run(&tree);
    assert_eq!(code, 0, "{output}");
    assert!(
        output.starts_with(&format!("1 config + 0 owner cases, 0 failures（{CASES}）")),
        "{output}"
    );
}

#[test]
fn owner_rows_follow_the_marker() {
    // Passing example: a row whose marker points to this temporary repository is the owner (deny); a row with no marker
    // and a row that points to another worktree are not the owner (allow).
    let cases = format!(
        "owner_config = {}\n\n{}{}{}",
        q(DB_TOML),
        owner("deny", "true", None, DB_FILE, "持ち主"),
        owner("allow", "false", None, DB_FILE, "印が無い"),
        owner("allow", "\"other\"", None, DB_FILE, "別の作業ツリーを指す印"),
    );
    let tree = tree("guard-cases-owner", Some(FILLED), Some(&cases));
    let (code, output) = run(&tree);
    assert_eq!(code, 0, "{output}");
    assert!(
        output.starts_with(&format!("0 config + 3 owner cases, 0 failures（{CASES}）")),
        "{output}"
    );
    assert!(leftovers(&tree).is_empty(), "{:?}", leftovers(&tree));
    // Failing example: expecting a marker that points to another worktree to be the owner contradicts the decision.
    let wrong = format!(
        "owner_config = {}\n\n{}",
        q(DB_TOML),
        owner("deny", "\"other\"", None, DB_FILE, "持ち主のつもり")
    );
    let tree = self::tree("guard-cases-owner-other", Some(FILLED), Some(&wrong));
    let (code, output) = run(&tree);
    assert_eq!(code, 1, "{output}");
    assert!(
        output.contains("\n  expected=deny  actual=allow  OWNER: 持ち主のつもり\n"),
        "{output}"
    );
}

#[test]
fn placeholders_take_the_tree_values() {
    let harness = "[guard]\nname = \"probe\"\nirreversible_scripts = [\"deploy\", \"publish\"]\n\
                   db_paths = [\"db\", \"data/\\\"q\\\"\"]\ndb_owner_marker = \"db-owner.json\"\n";
    // The settings of an owner row are also built from the values of this clone (an array is written in TOML array
    // syntax).
    let owner_config = "[guard]\ndb_paths = ${guard.db_paths}\ndb_owner_marker = \"${guard.db_owner_marker}\"\n";
    let cases = format!(
        "owner_config = {}\n\n{}{}{}{}",
        q(owner_config),
        bash("config", "ask", "mise exec -- npm run ${guard.irreversible_scripts[1]}"),
        // Contradict on purpose, to see the command after replacement in the output. `$${` is a literal `${`, and `$$`
        // stays as is.
        bash("config", "deny", "echo ${guard.name} $${HOME} $$"),
        owner("deny", "true", None, DB_FILE, "持ち主"),
        owner("allow", "false", None, DB_FILE, "持ち主でない"),
    );
    let tree = tree("guard-cases-placeholders", Some(harness), Some(&cases));
    let (code, output) = run(&tree);
    assert_eq!(code, 1, "{output}");
    assert_eq!(
        output,
        format!(
            "2 config + 2 owner cases, 1 failures（{CASES}）\n  expected=deny  actual=allow  echo probe ${{HOME}} $$\n"
        )
    );

    // Failing example: a misspelled key in a substitution. It gives 1 as an error in the form of the table, and runs
    // nothing.
    let typo = format!(
        "owner_config = {}\n\n{}",
        q("[guard]\ndb_paths = ${guard.db_path}\n"),
        owner("deny", "true", None, DB_FILE, "持ち主")
    );
    let tree = self::tree("guard-cases-placeholders-typo", Some(harness), Some(&typo));
    let (code, output) = run(&tree);
    assert_eq!(code, 1, "{output}");
    assert_eq!(
        output,
        format!(
            "{CASES} の表の形が違う: 1 件\n  owner_config: ${{guard.db_path}} の db_path は [guard] のキーでない\n"
        )
    );
}

#[test]
fn shape_problems_name_the_row_and_run_nothing() {
    // For each failing example, the passing form is held by a row of passing() or placeholders_take_the_tree_values.
    let row_toml_broken = owner("deny", "true", Some("[guard\n"), DB_FILE, "x");
    let cases: Vec<(String, &str)> = vec![
        (
            bash("config", "allow", "echo ${guard.irreversible_scripts[1]}"),
            "  config[0] の command: ${guard.irreversible_scripts[1]} の番号が範囲の外（irreversible_scripts は 1 個）\n",
        ),
        (
            bash("codex", "allow", "echo ${guard.name[0]}"),
            "  codex[0] の command: ${guard.name[0]} の name は配列でない（[<番号>] を付けられない）\n",
        ),
        (
            bash("config", "allow", "echo ${guard.IRREVERSIBLE_SCRIPTS}"),
            "  config[0] の command: ${guard.IRREVERSIBLE_SCRIPTS} の IRREVERSIBLE_SCRIPTS は [guard] のキーでない\n",
        ),
        (
            bash("config", "allow", "echo ${HOME}"),
            "  config[0] の command: ${HOME} は差し込みの形でない（${guard.<キー>} か ${guard.<キー>[<番号>]}。文字どおりの ${ は $${ と書く）\n",
        ),
        (
            bash("config", "allow", "echo ${guard.name"),
            "  config[0] の command: ${ の後に } が無い（文字どおりの ${ は $${ と書く）\n",
        ),
        (
            bash("configs", "allow", "echo hello"),
            "  configs は知らないキー（owner_config・config・codex・owner のどれか）\n",
        ),
        (
            "[config]\nexpect = \"allow\"\ncommand = \"echo hello\"\n".into(),
            "  config が表の配列（[[config]]）でない: ",
        ),
        (
            "config = [\"echo hello\"]\n".into(),
            "  config[0] が表でない: \"echo hello\"\n",
        ),
        (
            "[[config]]\ncommand = \"echo hello\"\n".into(),
            "  config[0] に expect が無い\n",
        ),
        (
            "[[config]]\nexpect = \"allow\"\ncommand = 3\n".into(),
            "  config[0] の command が文字列でない: 3\n",
        ),
        (
            "[[config]]\nexpect = \"allow\"\ncommand = \"echo hello\"\nnote = \"x\"\n".into(),
            "  config[0] の note は知らないキー（expect・command のどれか）\n",
        ),
        (
            format!(
                "owner_config = {}\n\n{}",
                q(DB_TOML),
                owner("deny", "\"maybe\"", None, DB_FILE, "x")
            ),
            "  owner[0] の owner が true・false・\"other\" のどれでもない: \"maybe\"\n",
        ),
        (
            format!(
                "owner_config = {}\n\n[[owner]]\nexpect = \"deny\"\nowner = true\nconfg = \"x\"\ncommand = \"x\"\ndescription = \"x\"\n",
                q(DB_TOML)
            ),
            "  owner[0] の confg は知らないキー（expect・owner・command・description・config のどれか）\n",
        ),
        (
            format!(
                "owner_config = {}\n\n{}",
                q("[guard\n"),
                owner("deny", "true", None, DB_FILE, "x")
            ),
            "  owner_config を TOML として読めない: ",
        ),
        (row_toml_broken, "  owner[0] の config を TOML として読めない: "),
        ("owner_config = 3\n".into(), "  owner_config が文字列でない: 3\n"),
    ];
    for (body, part) in &cases {
        // Even if guard.name is empty, the form of the table is checked (before running).
        for harness in [FILLED, NAMELESS] {
            let tree = tree("guard-cases-shape", Some(harness), Some(body));
            let (code, output) = run(&tree);
            assert_eq!(code, 1, "{body}\n{output}");
            assert!(
                output.starts_with(&format!("{CASES} の表の形が違う: ")),
                "{body}\n{output}"
            );
            assert!(
                output.contains(part),
                "{body}\n{part:?} is missing from the output\n{output}"
            );
            assert!(
                !output.contains(" owner cases, "),
                "{body}: ran despite the shape error\n{output}"
            );
        }
    }
    // All errors are counted (it does not stop at one row).
    let two = bash("config", "maybe", "echo x") + &bash("codex", "deny", "echo ${HOME}");
    let tree = tree("guard-cases-shape-count", Some(FILLED), Some(&two));
    let (code, output) = run(&tree);
    assert_eq!(code, 1, "{output}");
    assert!(
        output.starts_with(&format!("{CASES} の表の形が違う: 2 件\n  config[0] ")),
        "{output}"
    );
    assert!(output.contains("\n  codex[0] の command: ${HOME} "), "{output}");
}

#[test]
fn guard_is_started_as_agreed() {
    // Record how the guard is launched with the fake guard (the real guard's decision does not show how
    // CLAUDE_PROJECT_DIR is handled or the form of the payload).
    let cases = format!(
        "owner_config = {}\n\n{}{}{}{}{}",
        q(DB_TOML),
        bash("config", "ask", DEPLOY),
        bash("codex", "deny", DEPLOY),
        owner("deny", "true", None, DB_FILE, "持ち主"),
        owner("allow", "false", None, DB_FILE, "印が無い"),
        owner("allow", "\"other\"", None, DB_FILE, "別の作業ツリーを指す印"),
    );
    let tree = tree("guard-cases-started", Some(FILLED), Some(&cases));
    // Pass a CLAUDE_PROJECT_DIR that points to another worktree from outside.
    let other = tree.scratch.path.join("other");
    fs::create_dir_all(other.join(".git")).unwrap();
    let (code, output) = run_with(&tree, &[], true, &[("CLAUDE_PROJECT_DIR", other.display().to_string())]);
    assert_eq!(code, 0, "{output}");
    assert!(
        output.starts_with(&format!("2 config + 3 owner cases, 0 failures（{CASES}）")),
        "{output}"
    );
    let calls = calls(&tree);
    assert_eq!(calls.len(), 5, "{calls:?}");
    let root = tree.root.display().to_string();
    // [[config]] and [[codex]]: cwd is the clone to be decided, and CLAUDE_PROJECT_DIR is removed. The Claude path does
    // not pass agent, and the Codex path passes agent=codex. The payload has no cwd.
    assert_eq!(field(&calls[0], "args"), "hook guard");
    assert_eq!(field(&calls[1], "args"), "hook guard agent=codex");
    for call in &calls[..2] {
        assert_eq!(field(call, "cwd"), root);
        assert_eq!(field(call, "project"), "<unset>");
        let payload: serde_json::Value = serde_json::from_str(&field(call, "payload")).unwrap();
        assert_eq!(
            payload,
            serde_json::json!({"tool_name": "Bash", "tool_input": {"command": DEPLOY}})
        );
    }
    // [[owner]]: each row runs in a new temporary repository under TMPDIR, and CLAUDE_PROJECT_DIR points there too.
    // The payload has cwd. The temporary repository has the settings of owner_config and a marker as the row specifies.
    let tmp = tree.tmp.display().to_string();
    let mut seen: Vec<String> = Vec::new();
    for call in &calls[2..] {
        let cwd = field(call, "cwd");
        assert!(cwd.starts_with(&tmp), "{cwd}");
        assert!(!seen.contains(&cwd), "reused a temporary repository: {cwd}");
        assert_eq!(field(call, "args"), "hook guard");
        assert_eq!(field(call, "project"), cwd);
        let payload: serde_json::Value = serde_json::from_str(&field(call, "payload")).unwrap();
        assert_eq!(
            payload,
            serde_json::json!({"cwd": cwd, "tool_name": "Bash", "tool_input": {"command": DB_FILE}})
        );
        assert_eq!(logged_config(call), DB_TOML);
        seen.push(cwd);
    }
    assert_eq!(field(&calls[2], "marker"), format!("{{\"repoRoot\": {}}}", q(&seen[0])));
    assert_eq!(field(&calls[3], "marker"), "<none>");
    assert_eq!(
        field(&calls[4], "marker"),
        format!("{{\"repoRoot\": {}}}", q(&format!("{}/elsewhere", seen[2])))
    );
    // The temporary repository and the standard input file are removed.
    assert!(leftovers(&tree).is_empty(), "{:?}", leftovers(&tree));
}

#[test]
fn guard_errors_and_outputs_follow_python() {
    // Forms that only the fake guard can produce (ending in failure, output that is not JSON, output that has only
    // systemMessage).
    let cases = format!(
        "owner_config = {}\n\n{}{}{}{}",
        q(DB_TOML),
        bash("config", "allow", "echo GUARD_FAILS"),
        bash("config", "allow", "echo BAD_OUTPUT"),
        bash("config", "allow", "echo SYSTEM_ONLY"),
        owner("allow", "true", None, "echo GUARD_FAILS", "失敗する guard"),
    );
    let tree = tree("guard-cases-errors", Some(FILLED), Some(&cases));
    let (code, output) = run_with(&tree, &[], true, &[]);
    assert_eq!(code, 1, "{output}");
    // A failed guard gives the exit code and the head of the standard error output (200 characters for a config row,
    // 120 characters for an owner row). Output that is not JSON is bad-output. Output that has only systemMessage
    // passes through (no contradiction).
    let config_error = format!("error(3): {}", "e".repeat(200));
    let owner_error = format!("error(3): {}", "e".repeat(120));
    assert!(
        output.starts_with(&format!("3 config + 1 owner cases, 3 failures（{CASES}）\n")),
        "{output}"
    );
    assert!(
        output.contains(&format!("\n  expected=allow actual={config_error}  echo GUARD_FAILS\n")),
        "{output}"
    );
    assert!(output.contains("\n  expected=allow actual=bad-output: "), "{output}");
    assert!(!output.contains("SYSTEM_ONLY"), "{output}");
    assert!(
        output.contains(&format!(
            "\n  expected=allow actual={owner_error}  OWNER: 失敗する guard\n"
        )),
        "{output}"
    );
}
