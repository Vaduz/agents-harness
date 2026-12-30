//! Decision table for `sync` (→ docs/decisions/sync.md#mise-に置き場が在るときは-mise-install-を呼ばない). Each table holds failing and passing examples in pairs
//! (→ src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ).
//!
//! It makes an empty git clone in a temporary directory, launches the sync of the built executable, and looks at
//! standard output, standard error output, the exit code, and the changes to the clone. The child's environment is
//! cleared and then rebuilt (PATH is /usr/bin:/bin, HOME is outside the clone, and the user's git settings are not
//! read). The `sync --to` groups are built with a closed mise (`ClosedMise` in common) and launch the executable in the
//! location directly (the delivered bootstrap is not launched. The behavior of bootstrap is checked by
//! tests/bootstrap.rs and tests/hook_wiring.rs, and the checks and commit groups that go through bootstrap are held by
//! tests/doctor.rs and tests/harness_only.rs). On a machine without mise, those groups print one line and are
//! skipped.
//!
//! Where the groups that are not here live:
//! - Of the 7 cases of the list, the pairs for the executable-permission declaration, the git mode, and
//!   permissions.allow are in tests/lib_delivery.rs.
//! - The pairs for the 4 cases of the always-included kinds are in tests/lib_delivery.rs (here they are looked at again
//!   on a synced clone).
//! - The named-reference rewriting (4 documents and 16 rules of this clone) and the rest of the named references in a
//!   synced clone are in the unit tests of src/delivery/rewrite/references.rs.
//! - The 3 cases of the union of lists and the identification of hooks are in the unit tests of
//!   src/agents/sync/merge.rs.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use common::tree::snapshot;
use common::{ClosedMise, Scratch, bin, pin_line, repo_root, text, write};
use regex::Regex;
use serde_json::{Value, json};

const RECORD: &str = ".agents/harness/harness-pin.toml";
const CONF_D: &str = ".config/mise/conf.d/agents-harness.toml";
const SETTINGS: &str = ".claude/settings.json";
const ENTRY: &str = ".agents/harness/bin/bootstrap";
const HARNESS_ENTRY: &str = "src/agents_harness/bin/bootstrap";
/// The path of the previous version's bootstrap. v1.1.0 and v1.2.0 delivered a forwarding sh here, and allow
/// rules in the form called by this path.
const PREVIOUS_ENTRY: &str = ".agents/harness/bin/harness";
/// The forwarding sh that v1.1.0 and v1.2.0 delivered to the previous path (the body without the comments).
const FORWARDER: &str = "#!/bin/sh\nexec \"$(dirname \"$0\")/bootstrap\" \"$@\"\n";

/// Turns the bootstrap path of the wiring in the derived form into the path of this repository's location.
fn to_harness_paths(text: &str) -> String {
    text.replace(ENTRY, HARNESS_ENTRY)
}
const HOOKS_DIR: &str = ".agents/harness/githooks";
const CODEX_HOOKS: &str = ".codex/hooks.json";
const CODEX_NOTICE: &str = "フックの review で信頼し直す";
const HARNESS_CARGO: &str = "[package]\nname = \"agents-harness\"\nversion = \"0\"\n";
const CONFIG: &str = ".config/agent-harness.toml";
/// Settings with the repository language set to ja (written by `Tree::synced`).
const JA_CONFIG: &str = "[language]\nrepository = \"ja\"\n";

// --- Parts -----------------------------------------------------------------------------------------------------------

/// A clone that has only had git init (`<scratch>/tree`) and a HOME outside the clone (`<scratch>/home`).
struct Tree {
    scratch: Scratch,
    root: PathBuf,
}

impl Tree {
    fn new(label: &str) -> Tree {
        let scratch = Scratch::new(label);
        let root = scratch.path.join("tree");
        fs::create_dir_all(&root).expect("clone");
        fs::create_dir_all(scratch.path.join("home")).expect("HOME");
        common::git(&root, &["init", "-q", "."]);
        Tree { scratch, root }
    }

    /// Launches the built executable from the clone root in an environment without mise.
    fn harness(&self, args: &[&str]) -> Output {
        let home = self.scratch.path.join("home").display().to_string();
        let env = vec![
            ("PATH".to_string(), "/usr/bin:/bin".to_string()),
            ("HOME".to_string(), home),
            ("GIT_CONFIG_NOSYSTEM".to_string(), "1".to_string()),
            ("GIT_CONFIG_GLOBAL".to_string(), "/dev/null".to_string()),
        ];
        run_env(&self.root, &bin(), &env, args)
    }

    fn sync(&self, args: &[&str]) -> Output {
        let mut full = vec!["sync"];
        full.extend_from_slice(args);
        self.harness(&full)
    }

    /// Writes `[language] repository = "ja"` in the settings, syncs once, and checks that it succeeded. A derived
    /// repository has repository written by init, so the clone built here writes it too. A clone with no key is built
    /// explicitly by the groups that look at it.
    fn synced(label: &str) -> Tree {
        let tree = Tree::new(label);
        write(&tree.root, CONFIG, JA_CONFIG);
        let done = tree.sync(&[]);
        assert_eq!(done.status.code(), Some(0), "sync failed: {}", text(&done.stderr));
        tree
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    fn read(&self, rel: &str) -> String {
        fs::read_to_string(self.path(rel)).unwrap_or_else(|err| panic!("{rel}: {err}"))
    }

    fn git(&self, args: &[&str]) -> String {
        text(&common::git(&self.root, args).stdout)
    }

    /// Commits the whole temporary clone (the delivered hooks are not launched).
    fn commit_all(&self) {
        self.git(&["add", "--", "."]);
        self.git(&[
            "-c",
            "user.email=probe@example.invalid",
            "-c",
            "user.name=probe",
            "-c",
            "core.hooksPath=/dev/null",
            "commit",
            "-q",
            "-m",
            "probe",
        ]);
    }

    /// The paths of `git status --porcelain -uall`.
    fn status_paths(&self) -> BTreeSet<String> {
        self.git(&["status", "--porcelain", "-uall", "-z"])
            .split('\0')
            .filter(|row| row.len() > 3)
            .map(|row| row[3..].to_string())
            .collect()
    }

    /// The paths staged in the index (a deleted path is listed too).
    fn staged(&self) -> BTreeSet<String> {
        self.git(&["diff", "--cached", "--name-only", "-z"])
            .split('\0')
            .filter(|row| !row.is_empty())
            .map(str::to_string)
            .collect()
    }

    /// The paths that differ from the index in the working tree (edits that are not staged, and files that are not tracked).
    fn unstaged(&self) -> BTreeSet<String> {
        self.git(&["status", "--porcelain", "-uall", "-z"])
            .split('\0')
            .filter(|row| row.len() > 3 && &row[1..2] != " ")
            .map(|row| row[3..].to_string())
            .collect()
    }

    /// The list of files to deliver (the answer of the hidden subcommand `__delivery ledger`).
    fn ledger(&self) -> Ledger {
        let done = self.harness(&["__delivery", "ledger"]);
        assert!(done.status.success(), "{}", text(&done.stderr));
        Ledger(common::json_of(&done))
    }
}

/// Launches `program` at `root` with only the environment passed in (standard input is closed).
fn run_env(root: &Path, program: &Path, env: &[(String, String)], args: &[&str]) -> Output {
    let mut command = Command::new(program);
    command
        .args(args)
        .current_dir(root)
        .stdin(Stdio::null())
        .env_clear()
        .envs(crate::common::profile_env())
        .env(common::MARKER_ENV, "1")
        .env(common::LANG_ENV, common::LANG_JA);
    for (key, value) in env {
        command.env(key, value);
    }
    command.output().expect("cannot start")
}

struct Ledger(Value);

impl Ledger {
    fn files(&self) -> Vec<String> {
        self.0["files"].as_object().unwrap().keys().cloned().collect()
    }

    fn source(&self, dest: &str) -> String {
        self.0["files"][dest].as_str().unwrap().to_string()
    }

    fn links(&self) -> Vec<String> {
        self.0["symlinks"].as_object().unwrap().keys().cloned().collect()
    }

    fn link(&self, rel: &str) -> String {
        self.0["symlinks"][rel].as_str().unwrap().to_string()
    }

    fn merged(&self) -> Vec<String> {
        self.0["merge"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["to"].as_str().unwrap().to_string())
            .collect()
    }

    fn executable(&self) -> Vec<String> {
        let mut out: Vec<String> = self.0["executable"]
            .as_array()
            .unwrap()
            .iter()
            .map(|rel| rel.as_str().unwrap().to_string())
            .collect();
        out.sort();
        out
    }
}

fn stdout(done: &Output) -> String {
    text(&done.stdout)
}

fn is_executable(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|meta| meta.permissions().mode() & 0o111 != 0)
}

fn wiring() -> Value {
    serde_json::from_str(
        &fs::read_to_string(repo_root().join("src/agents_harness/wiring/claude-settings.json")).unwrap(),
    )
    .unwrap()
}

/// The value of a key of the form `a.b`.
fn dig<'a>(data: &'a Value, key: &str) -> Option<&'a Value> {
    key.split('.').try_fold(data, |node, part| node.get(part))
}

// --- The list and this clone (what is not in tests/lib_delivery.rs) ---------------------------------------------------

/// Points where the list disagrees with this clone. `files` is the destination → the path inside the package.
fn ledger_failures(
    files: &BTreeMap<String, String>,
    executable: &[String],
    modes: &BTreeMap<String, String>,
) -> Vec<String> {
    let mut out = Vec::new();
    for (dest, source) in files {
        let rel = format!("src/agents_harness/{source}");
        let Some(mode) = modes.get(&rel) else {
            out.push(format!("the source file of a delivered file is not tracked: {rel}"));
            continue;
        };
        if (mode == "100755") != executable.contains(dest) {
            out.push(format!(
                "the executable-permission declaration differs from the git mode ({mode}): {dest}"
            ));
        }
    }
    for dest in executable {
        if !files.contains_key(dest) {
            out.push(format!("a file declared executable is not delivered: {dest}"));
        }
    }
    out
}

#[test]
fn broken_ledgers_are_caught() {
    let tree = Tree::new("sync-ledger");
    let ledger = tree.ledger();
    let files: BTreeMap<String, String> = ledger
        .files()
        .into_iter()
        .map(|dest| (dest.clone(), ledger.source(&dest)))
        .collect();
    let staged = text(&common::git(&repo_root(), &["ls-files", "-s", "--", "src/agents_harness"]).stdout);
    let modes: BTreeMap<String, String> = staged
        .lines()
        .filter_map(|line| {
            let (head, path) = line.split_once('\t')?;
            Some((path.to_string(), head.split(' ').next()?.to_string()))
        })
        .collect();
    let runnable = ledger.executable();
    // Passing example: this clone's list (the pair is also in tests/lib_delivery.rs).
    assert_eq!(ledger_failures(&files, &runnable, &modes), Vec::<String>::new());
    // Failing examples: the executable-permission declaration removed, a declaration on a file that is not delivered,
    // and an untracked entity named.
    assert!(
        !ledger_failures(&files, &runnable[1..], &modes).is_empty(),
        "removed an executable-permission declaration"
    );
    let mut extra = runnable.clone();
    extra.push(".agents/nothing.py".to_string());
    assert!(
        !ledger_failures(&files, &extra, &modes).is_empty(),
        "declared executable permission on a file that is not delivered"
    );
    let mut untracked = files.clone();
    untracked.insert("x.txt".to_string(), "no-such.txt".to_string());
    assert!(
        !ledger_failures(&untracked, &runnable, &modes).is_empty(),
        "named an untracked source file"
    );
}

/// Points where the wiring in the derived form does not match this repository's own wiring apart from the difference in
/// the entry path.
fn wiring_failures(own: &Value, keys: &[String]) -> Vec<String> {
    let want = wiring();
    let mut out = Vec::new();
    for key in keys {
        let Some(value) = dig(&want, key) else {
            out.push(format!("the wiring lacks the listed key {key}"));
            continue;
        };
        let translated: Value = serde_json::from_str(&to_harness_paths(&value.to_string())).unwrap();
        if dig(own, key) != Some(&translated) {
            out.push(format!(
                "{key} of {SETTINGS} differs from the wiring in more than the entry path"
            ));
        }
    }
    out
}

#[test]
fn own_wiring_matches_the_delivered_wiring() {
    let tree = Tree::new("sync-wiring");
    let ledger = tree.ledger();
    let keys: Vec<String> = ledger.0["merge"][0]["keys"]
        .as_array()
        .unwrap()
        .iter()
        .map(|key| key.as_str().unwrap().to_string())
        .collect();
    let own: Value = serde_json::from_str(&fs::read_to_string(repo_root().join(SETTINGS)).unwrap()).unwrap();
    // Passing example: this repository's own wiring.
    assert_eq!(wiring_failures(&own, &keys), Vec::<String>::new());
    // Failing example: one harness rule removed from its own wiring.
    let mut broken = own.clone();
    broken["permissions"]["allow"].as_array_mut().unwrap().pop();
    assert_eq!(wiring_failures(&broken, &keys).len(), 1);
    // The Codex wiring is also the same apart from the difference in the entry path.
    let codex = fs::read_to_string(repo_root().join("src/agents_harness/wiring/codex-hooks.json")).unwrap();
    let mine = fs::read_to_string(repo_root().join(".agents/hooks.json")).unwrap();
    assert_eq!(
        to_harness_paths(&codex),
        mine,
        ".agents/hooks.json differs from the delivered wiring in more than the entry path"
    );
}

// --- --check and agreement -------------------------------------------------------------------------------------------

#[test]
fn check_writes_nothing_and_sync_matches() {
    let tree = Tree::new("sync-check");
    let ledger = tree.ledger();
    let before = snapshot(&tree.root);
    let done = tree.sync(&["--check"]);
    assert_eq!(
        done.status.code(),
        Some(1),
        "--check on an empty clone reports no difference: {}",
        text(&done.stderr)
    );
    assert!(
        stdout(&done).contains(&format!("新しく置く: {} 件", ledger.files().len())),
        "--check on an empty clone does not list all files to deliver: {}",
        stdout(&done)
    );
    assert!(stdout(&done).ends_with("\n--check なので何も書いていない。\n"));
    assert!(
        snapshot(&tree.root) == before,
        "--check wrote to the clone or inside .git"
    );
    let done = tree.sync(&[]);
    assert_eq!(done.status.code(), Some(0), "sync failed: {}", text(&done.stderr));
    let want: BTreeSet<String> = ledger
        .files()
        .into_iter()
        .chain(ledger.links())
        .chain(ledger.merged())
        .chain([RECORD.to_string()])
        .collect();
    assert_eq!(
        tree.status_paths(),
        want,
        "git status after sync differs from what is delivered"
    );
    let done = tree.sync(&["--check"]);
    assert_eq!(
        done.status.code(),
        Some(0),
        "--check reports a difference on a synced clone: {}",
        stdout(&done)
    );
    let settings: Value = serde_json::from_str(&tree.read(SETTINGS)).unwrap();
    assert_eq!(settings["autoMemoryEnabled"], json!(false));
    assert_eq!(settings["permissions"]["deny"], wiring()["permissions"]["deny"]);
    // The written wiring has the same form as Python's json.dumps(indent=2) (missing files are placed in the order of
    // the keys of the list. Indent 2, newline at the end).
    let raw = tree.read(SETTINGS);
    assert!(
        raw.starts_with("{\n  \"hooks\": {\n    \"PreToolUse\": [\n      {\n        \"matcher\": "),
        "{raw}"
    );
    assert!(raw.ends_with("\n  }\n}\n"));
    let order: Vec<usize> = ["\"hooks\"", "\"env\"", "\"autoMemoryEnabled\"", "\"permissions\""]
        .iter()
        .map(|key| raw.find(key).unwrap())
        .collect();
    assert!(
        order.windows(2).all(|pair| pair[0] < pair[1]),
        "not placed in the order of the listed keys: {raw}"
    );
}

// --- core.hooksPath --------------------------------------------------------------------------------------------------

#[test]
fn hooks_path_is_shown_but_not_counted() {
    let tree = Tree::synced("sync-hooks-path");
    tree.git(&["config", "--unset", "core.hooksPath"]);
    let before = snapshot(&tree.root);
    let done = tree.sync(&["--check"]);
    // Passing example: --check on a clone where only core.hooksPath does not point there (the form of a new clone) is 0.
    assert_eq!(done.status.code(), Some(0), "{}", stdout(&done));
    assert!(
        stdout(&done).contains(
            "  git のフックの場所: この clone の core.hooksPath を .agents/harness/githooks にする\n    \
             （clone ごとの設定なので --check の終了コードには数えない。向いているかは点検の C12 が見る）\n"
        ),
        "{}",
        stdout(&done)
    );
    assert!(
        snapshot(&tree.root) == before,
        "--check wrote to the clone or inside .git"
    );
    // Failing example: if the delivered files differ, it is 1.
    let ledger = tree.ledger();
    let edited = ledger.files()[0].clone();
    write(&tree.root, &edited, "書き換えた\n");
    assert_eq!(tree.sync(&["--check"]).status.code(), Some(1));
    // The writing sync points it as before.
    let done = tree.sync(&[]);
    assert!(stdout(&done).contains("  core.hooksPath を .agents/harness/githooks にした（この clone だけ）\n"));
    assert_eq!(tree.git(&["config", "--get", "core.hooksPath"]).trim(), HOOKS_DIR);
}

// --- Executable permission -------------------------------------------------------------------------------------------

#[test]
fn mode_only_differences_are_found_and_restored() {
    let tree = Tree::synced("sync-mode");
    let ledger = tree.ledger();
    let runnable = ledger.executable();
    let mut files = ledger.files();
    files.sort();
    let plain = files.iter().find(|rel| !runnable.contains(rel)).unwrap().clone();
    let other = files
        .iter()
        .find(|rel| !runnable.contains(rel) && **rel != plain)
        .unwrap()
        .clone();
    fs::set_permissions(tree.path(&runnable[0]), fs::Permissions::from_mode(0o644)).unwrap();
    fs::set_permissions(tree.path(&plain), fs::Permissions::from_mode(0o755)).unwrap();
    // What changes the content is another file. This must not be described as a difference in executable permission
    // only.
    write(&tree.root, &other, "書き換えた\n");
    let done = tree.sync(&["--check"]);
    for rel in [&runnable[0], &plain] {
        assert!(
            stdout(&done).contains(&format!("    {rel}（実行権限だけが違う）\n")),
            "does not catch a difference only in executable permission: {rel}"
        );
    }
    assert!(
        stdout(&done).contains(&format!("    {other}\n")),
        "does not report a content difference as a content difference: {other}"
    );
    assert!(!stdout(&done).contains(&format!("{other}（実行権限だけが違う）")));
    tree.sync(&[]);
    assert!(
        is_executable(&tree.path(&runnable[0])) && !is_executable(&tree.path(&plain)),
        "sync does not restore the executable permission"
    );
    assert_eq!(
        fs::metadata(tree.path(&plain)).unwrap().permissions().mode() & 0o777,
        0o644
    );
    assert_eq!(
        tree.sync(&["--check"]).status.code(),
        Some(0),
        "a difference remains after restoring the executable permission"
    );
}

/// The 4 cases of a delivered file that exists: only the content differs, only the executable bit differs, both differ,
/// and neither. For each, the result written (content and executable bit) and the display.
#[test]
fn overwrite_in_the_four_cases_of_content_and_executable_bit() {
    let tree = Tree::synced("sync-four-cases");
    let ledger = tree.ledger();
    let runnable = ledger.executable();
    let mut files = ledger.files();
    files.sort();
    let plain: Vec<String> = files
        .iter()
        .filter(|rel| !runnable.contains(rel) && !rel.ends_with(".json"))
        .take(4)
        .cloned()
        .collect();
    let (content_only, both, untouched) = (&plain[0], &plain[1], &plain[2]);
    let mode_only = &runnable[0];
    let mut original = BTreeMap::new();
    for rel in [content_only, both, untouched, mode_only] {
        original.insert(rel.clone(), tree.read(rel));
    }
    let mode_of = |rel: &str| fs::metadata(tree.path(rel)).unwrap().permissions().mode() & 0o777;
    let before = BTreeMap::from([
        (content_only.clone(), mode_of(content_only)),
        (both.clone(), mode_of(both)),
        (untouched.clone(), mode_of(untouched)),
        (mode_only.clone(), mode_of(mode_only)),
    ]);
    tree.commit_all();
    write(&tree.root, content_only, "書き換えた 1\n");
    write(&tree.root, both, "書き換えた 2\n");
    fs::set_permissions(tree.path(both), fs::Permissions::from_mode(0o755)).unwrap();
    fs::set_permissions(tree.path(mode_only), fs::Permissions::from_mode(0o644)).unwrap();

    // Display: the section lists the three that differ; only the mode-only one says so.
    let out = stdout(&tree.sync(&["--check"]));
    assert!(out.contains(&format!("    {content_only}\n")), "{out}");
    assert!(out.contains(&format!("    {both}\n")), "{out}");
    assert!(
        out.contains(&format!("    {mode_only}（実行権限だけが違う）\n")),
        "{out}"
    );
    assert!(!out.contains(&format!("    {untouched}")), "{out}");
    assert!(!out.contains(&format!("{content_only}（実行権限")) && !out.contains(&format!("{both}（実行権限")));

    // Written result: the content is back where it differed, the executable bit is back everywhere, and a file with no
    // difference is not touched.
    tree.sync(&[]);
    for (rel, body) in &original {
        assert_eq!(&tree.read(rel), body, "the content is not restored: {rel}");
        assert_eq!(
            mode_of(rel),
            before[rel],
            "the executable permission is not restored: {rel}"
        );
    }
    assert_eq!(tree.sync(&["--check"]).status.code(), Some(0));
}

/// The Codex notice for the wiring follows the same cases: it is shown when the content differs (with or without the
/// executable bit), and not when only the executable bit differs.
#[test]
fn codex_notice_follows_content_not_executable_bit_in_all_cases() {
    let wiring = ".agents/hooks.json";
    // (rewrite the content, set the executable bit, expect the notice)
    for (content, mode, notice) in [(true, false, true), (false, true, false), (true, true, true)] {
        let tree = Tree::synced("sync-codex-cases");
        let body = tree.read(wiring);
        if content {
            write(&tree.root, wiring, &format!("{body} \n"));
        }
        if mode {
            fs::set_permissions(tree.path(wiring), fs::Permissions::from_mode(0o755)).unwrap();
        }
        let out = stdout(&tree.sync(&[]));
        assert_eq!(
            out.contains(CODEX_NOTICE),
            notice,
            "content={content} mode={mode}: {out}"
        );
        assert_eq!(tree.read(wiring), body);
        assert_eq!(
            fs::metadata(tree.path(wiring)).unwrap().permissions().mode() & 0o777,
            0o644
        );
    }
    // No difference: nothing is shown.
    let tree = Tree::synced("sync-codex-none");
    assert!(!stdout(&tree.sync(&[])).contains(CODEX_NOTICE));
}

// --- Deleting --------------------------------------------------------------------------------------------------------

#[test]
fn retired_files_are_deleted_and_others_kept() {
    let tree = Tree::synced("sync-retire");
    let stale = ".agents/harness/docs/retired.md";
    let mine = ".agents/harness/docs/mine.md";
    let outside = tree.scratch.path.join("outside.txt");
    fs::write(&outside, "clone の外\n").unwrap();
    let record = tree.read(RECORD).replace(
        "delivered = [\n",
        &format!("delivered = [\n  \"{stale}\",\n  \"../outside.txt\",\n"),
    );
    write(&tree.root, RECORD, &record);
    for rel in [stale, mine] {
        write(&tree.root, rel, "x\n");
    }
    let out = stdout(&tree.sync(&["--check"]));
    assert!(
        out.split("新しく置く")
            .next()
            .unwrap()
            .contains(&format!("    {stale}\n")),
        "a file that is in the record and not delivered is not listed for removal: {out}"
    );
    assert!(
        out.contains("  記録にあるが削除しないもの（絶対パス・.. ・.git の中）: 1 件\n    ../outside.txt\n"),
        "a path containing .. in the record is not listed as one not to be removed: {out}"
    );
    assert!(
        out.contains(&format!(
            "  配布先のディレクトリにある、配布していないもの（削除しない）: 1 件\n    {mine}\n"
        )),
        "a file that is in a delivery directory but not delivered is not listed: {out}"
    );
    tree.sync(&[]);
    assert!(
        !tree.path(stale).exists(),
        "does not remove a file that is in the record and not delivered"
    );
    assert!(
        tree.path(mine).exists(),
        "removed even a file that is not in the record"
    );
    assert!(outside.exists(), "removed a path containing .. in the record");
    assert!(
        !tree.read(RECORD).contains(stale),
        "the removed path remains in the record after removal"
    );
}

/// Runs sync on a synced clone whose record still lists `.agents/prompts/worker.md` (the place the role prompts left) and
/// whose file exists, with `.config/tmuxp.yaml` as given (None: no file). Returns the output.
fn sync_deleting_worker_prompt(label: &str, tmuxp: Option<&str>) -> String {
    let tree = Tree::synced(label);
    let stale = ".agents/prompts/worker.md";
    let record = tree
        .read(RECORD)
        .replace("delivered = [\n", &format!("delivered = [\n  \"{stale}\",\n"));
    write(&tree.root, RECORD, &record);
    write(&tree.root, stale, "x\n");
    if let Some(body) = tmuxp {
        write(&tree.root, ".config/tmuxp.yaml", body);
    }
    let done = tree.sync(&[]);
    assert_eq!(done.status.code(), Some(0), "sync failed: {}", text(&done.stderr));
    assert!(!tree.path(stale).exists(), "a file that should be removed remains");
    stdout(&done)
}

/// Decision table of the item that tells to fix `.config/tmuxp.yaml` after sync deleted a file it names (→
/// docs/decisions/sync.md#sync-が消したファイルを-tmuxpyaml-の起動の行が名指すときは次にすることに直す旨を出す). The failing example
/// (the launch line names the deleted file) and the passing examples (the new place, no file) are in pairs.
#[test]
fn next_steps_tell_to_fix_the_launch_file_that_names_a_deleted_file() {
    let notice = "の起動の行が、sync が削除したファイルを指定している";
    let old = "session_name: x\nwindows:\n  - panes:\n      - shell_command: claude --append-system-prompt \"$(cat .agents/prompts/worker.md)\"\n";
    let out = sync_deleting_worker_prompt("sync-launch-old", Some(old));
    assert!(
        out.contains(&format!(
            "  3. .config/tmuxp.yaml {notice}: .agents/prompts/worker.md（新しい配布先は .agents/harness/prompts/worker.md）。"
        )),
        "a launch line that points to the old location is not reported in `次にすること`: {out}"
    );
    let new = old.replace(".agents/prompts/", ".agents/harness/prompts/");
    let out = sync_deleting_worker_prompt("sync-launch-new", Some(&new));
    assert!(
        !out.contains(notice),
        "reported a launch line that points to the new location: {out}"
    );
    let out = sync_deleting_worker_prompt("sync-launch-none", None);
    assert!(
        !out.contains(notice),
        "reported it on a clone without tmuxp.yaml: {out}"
    );
}

#[test]
fn emptied_directories_are_pruned() {
    // Parent directories that become empty because of the deleted files are removed, and non-empty ones remain.
    let tree = Tree::synced("sync-prune");
    for rel in [".agents/old/deep/a.txt", ".agents/kept/b.txt", ".agents/kept/own.txt"] {
        write(&tree.root, rel, "x\n");
    }
    let record = tree.read(RECORD).replace(
        "delivered = [\n",
        "delivered = [\n  \".agents/old/deep/a.txt\",\n  \".agents/kept/b.txt\",\n",
    );
    write(&tree.root, RECORD, &record);
    let done = tree.sync(&[]);
    assert!(stdout(&done).contains("  削除した: 2 件\n"), "{}", stdout(&done));
    assert!(
        !tree.path(".agents/old").exists(),
        "does not remove the directory that became empty"
    );
    assert!(tree.path(".agents/kept/own.txt").exists() && !tree.path(".agents/kept/b.txt").exists());
}

// --- Record ----------------------------------------------------------------------------------------------------------

#[test]
fn record_rewrites_only_the_delivered_block() {
    let tree = Tree::new("sync-record");
    write(&tree.root, CONFIG, JA_CONFIG);
    write(
        &tree.root,
        RECORD,
        "# 手で書いた説明\nnote = \"v9.9.9\"\n\ndelivered = [\n  \"a.txt\",\n]\n\nextra = \"x\"\n",
    );
    tree.sync(&[]);
    let text = tree.read(RECORD);
    for kept in ["# 手で書いた説明\n", "note = \"v9.9.9\"\n", "extra = \"x\"\n"] {
        assert!(
            text.contains(kept),
            "does not keep the other lines of the record: {kept}"
        );
    }
    assert!(
        !text.contains("\"a.txt\""),
        "delivered in the record is not what this version delivers"
    );
    assert!(!text.contains(&format!("\"{RECORD}\"")));
    assert!(text.contains(&format!("  \"{ENTRY}\",\n")));
    // The line for the language of the delivered documents is added before the delivered block (the settings language).
    assert!(
        text.contains("note = \"v9.9.9\"\n\nlanguage = \"ja\"\ndelivered = [\n"),
        "the language line was not added to the record: {text}"
    );
    // A record written for the first time has a comment at its head.
    let fresh = Tree::synced("sync-record-fresh");
    assert!(
        fresh.read(RECORD).starts_with(
            "# ハーネスが前に配布した一覧（delivered）と、配布した文書の言語（language）。sync が書く。\n"
        )
    );
}

#[test]
fn unreadable_records_and_settings_stop() {
    // (description, file to place, content, standard error output). It stops with 1 without writing anything.
    let rows = [
        (
            "delivered in the record is not an array",
            RECORD,
            "delivered = \"x\"\n",
            ".agents/harness/harness-pin.toml の delivered が配列でない（削除する対象を決められないので終了する）\n"
                .to_string(),
        ),
        (
            "the wiring cannot be read as JSON",
            SETTINGS,
            "{\"a\": 1,}",
            ".claude/settings.json が JSON として読めない: プロパティ名は二重引用符で囲む必要がある（1 行 9 列）\n"
                .to_string(),
        ),
        (
            "the top level of the wiring is not a table",
            SETTINGS,
            "[]",
            ".claude/settings.json の最上位が JSON のオブジェクトでない\n".to_string(),
        ),
    ];
    for (label, rel, body, want) in rows {
        let tree = Tree::new("sync-unreadable");
        write(&tree.root, rel, body);
        let before = snapshot(&tree.root);
        let done = tree.sync(&[]);
        assert_eq!(done.status.code(), Some(1), "{label}");
        assert_eq!(text(&done.stderr), want, "{label}");
        assert_eq!(stdout(&done), "", "{label}: stops before step 1");
        assert!(snapshot(&tree.root) == before, "{label}: wrote something");
    }
    // For an unreadable TOML, what comes before and after the reader's text (the wording of the toml crate, which is
    // not compared) is fixed.
    let tree = Tree::new("sync-unreadable-toml");
    write(&tree.root, RECORD, "delivered = [\n");
    let done = tree.sync(&[]);
    let err = text(&done.stderr);
    assert_eq!(done.status.code(), Some(1));
    assert!(
        err.starts_with(".agents/harness/harness-pin.toml を読めない: ")
            && err.ends_with("（削除する対象を決められないので終了する）\n"),
        "{err}"
    );
    // Passing example: even if the way of writing outside the block differs, a block in the form that sync writes can
    // be read (a record with no language line was delivered in ja, so ja is written in the settings to match it).
    let tree = Tree::new("sync-readable-record");
    write(&tree.root, CONFIG, JA_CONFIG);
    write(&tree.root, RECORD, "note = 1\ndelivered = []\n");
    assert_eq!(tree.sync(&[]).status.code(), Some(0));
}

// --- symlink ---------------------------------------------------------------------------------------------------------
//
// --- symlink ------------------------------------------------------------------------------------------------------

#[test]
fn symlinks_are_relinked_and_real_dirs_kept() {
    let tree = Tree::new("sync-symlink");
    let ledger = tree.ledger();
    fs::create_dir_all(tree.path(".codex")).unwrap();
    symlink("elsewhere", tree.path(CODEX_HOOKS)).unwrap();
    write(&tree.root, ".claude/skills/own.md", "派生の中身\n");
    let done = tree.sync(&[]);
    assert_eq!(
        fs::read_link(tree.path(CODEX_HOOKS)).unwrap(),
        PathBuf::from(ledger.link(CODEX_HOOKS)),
        "does not re-create a symlink that points elsewhere"
    );
    assert!(
        tree.path(".claude/skills/own.md").is_file(),
        "removed the real directory at the place where a symlink is made"
    );
    assert_eq!(done.status.code(), Some(1));
    let out = stdout(&done);
    assert!(
        out.contains("  書けないもの（実体があるか、親が symlink。中身は削除しない）: 1 件\n    .claude/skills\n"),
        "{out}"
    );
    assert!(
        out.ends_with("  書けなかったもの 1 件は、上の一覧を確認して手動で片付ける（sync は中身を削除しない）\n"),
        "{out}"
    );
}

// --- Replacing symlinks delivered earlier ----------------------------------------------------------------------------

#[test]
fn retired_symlink_is_replaced_in_one_run() {
    for recorded in [true, false] {
        let label = if recorded { "recorded" } else { "not recorded" };
        let tree = Tree::synced("sync-codex-dir");
        let ledger = tree.ledger();
        fs::remove_dir_all(tree.path(".codex")).unwrap();
        symlink(".agents", tree.path(".codex")).unwrap();
        let mut record = tree.read(RECORD).replace(&format!("  \"{CODEX_HOOKS}\",\n"), "");
        if recorded {
            record = record.replace("delivered = [\n", "delivered = [\n  \".codex\",\n");
        }
        write(&tree.root, RECORD, &record);
        let wiring = fs::read(tree.path(".agents/hooks.json")).unwrap();
        let done = tree.sync(&[]);
        let codex = tree.path(".codex");
        let wiring_link = fs::symlink_metadata(tree.path(".agents/hooks.json"))
            .unwrap()
            .file_type()
            .is_symlink();
        if recorded {
            let meta = fs::symlink_metadata(&codex).unwrap();
            assert!(
                meta.is_dir() && !meta.file_type().is_symlink(),
                "{label}: .codex does not become a real directory in one sync"
            );
            assert_eq!(
                fs::read_link(tree.path(CODEX_HOOKS)).ok(),
                Some(PathBuf::from(ledger.link(CODEX_HOOKS))),
                "{label}: does not create the .codex/hooks.json symlink"
            );
            assert!(
                !wiring_link && fs::read(tree.path(".agents/hooks.json")).unwrap() == wiring,
                "{label}: rewrote the actual file of the Codex wiring"
            );
            assert_eq!(done.status.code(), Some(0), "{label}: {}", stdout(&done));
            assert_eq!(
                tree.sync(&["--check"]).status.code(),
                Some(0),
                "{label}: --check after one sync is not 0"
            );
        } else {
            assert!(
                fs::symlink_metadata(&codex).unwrap().file_type().is_symlink(),
                "{label}: removed a .codex symlink that was not delivered"
            );
            assert!(
                !wiring_link,
                "{label}: turned the actual file of the Codex wiring into a symlink through the symlink"
            );
            assert_eq!(done.status.code(), Some(1), "{label}");
            assert!(
                stdout(&done)
                    .split("書けないもの")
                    .last()
                    .unwrap()
                    .contains(CODEX_HOOKS),
                "{label}: does not report .codex/hooks.json as one that cannot be written"
            );
        }
    }
}

// --- Wiring ----------------------------------------------------------------------------------------------------------

#[test]
fn wiring_merge_keeps_derived_items() {
    let harness = wiring();
    let harness_deny = harness["permissions"]["deny"].as_array().unwrap().clone();
    let harness_allow = harness["permissions"]["allow"].as_array().unwrap().clone();
    let local = json!({
        "statusLine": {"type": "command", "command": "echo mine"},
        "autoMemoryEnabled": true,
        "permissions": {"deny": ["Read(./secret.txt)"], "allow": ["Bash(ls)", harness_allow[0]], "ask": ["Bash(rm:*)"]},
        "env": {"MINE": "1"},
        "hooks": {
            "PreToolUse": [{"matcher": "Bash", "hooks": [
                // The harness's entry (launches bootstrap). It is replaced by the current entry of the wiring.
                {"type": "command", "command": format!("\"$CLAUDE_PROJECT_DIR/{ENTRY}\" hook stale")},
                {"type": "command", "command": "echo mine"},
            ]}],
        },
    });
    let tree = Tree::new("sync-merge");
    // serde_json writes keys in sorted order, so the order at hand (the order of the keys of the input) is
    // written in the body.
    let body = format!(
        "{{\"statusLine\": {}, \"autoMemoryEnabled\": true, \"permissions\": {}, \"env\": {}, \"hooks\": {}}}",
        local["statusLine"], local["permissions"], local["env"], local["hooks"]
    );
    write(&tree.root, SETTINGS, &body);
    tree.sync(&[]);
    let got: Value = serde_json::from_str(&tree.read(SETTINGS)).unwrap();
    let commands: Vec<String> = got["hooks"]
        .as_object()
        .unwrap()
        .values()
        .flat_map(|groups| groups.as_array().unwrap().iter())
        .flat_map(|group| group["hooks"].as_array().unwrap().iter())
        .map(|entry| entry["command"].as_str().unwrap_or("").to_string())
        .collect();
    assert_eq!(
        got["statusLine"], local["statusLine"],
        "rewrote a key that is not merged"
    );
    let mut deny = vec![json!("Read(./secret.txt)")];
    deny.extend(harness_deny);
    assert_eq!(
        got["permissions"]["deny"],
        Value::Array(deny),
        "permissions.deny is not a union"
    );
    let mut allow = vec![json!("Bash(ls)")];
    allow.extend(harness_allow);
    assert_eq!(
        got["permissions"]["allow"],
        Value::Array(allow),
        "permissions.allow is not a union"
    );
    assert_eq!(
        got["permissions"]["ask"],
        json!(["Bash(rm:*)"]),
        "rewrote another key of permissions (ask)"
    );
    assert_eq!(
        got["autoMemoryEnabled"],
        json!(false),
        "autoMemoryEnabled is not set back to false"
    );
    assert_eq!(
        tree.sync(&["--check"]).status.code(),
        Some(0),
        "--check reports a difference on a clone after the merge"
    );
    assert!(
        got["env"]["MINE"] == json!("1") && got["env"].get("CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION").is_some(),
        "env is not merged item by item: {}",
        got["env"]
    );
    assert!(
        commands.iter().any(|command| command == "echo mine"),
        "removed a hook that the derived repository added"
    );
    assert!(
        !commands.iter().any(|command| command.contains("hook stale")),
        "a harness item that should be replaced remains"
    );
    assert!(
        commands
            .iter()
            .any(|command| command.contains(&format!("{ENTRY}\" hook guard"))),
        "the guard is not wired through the entry path"
    );
    // The key order stays as at hand (mixed keys stay at the original position, and added keys go at the end).
    let raw = tree.read(SETTINGS);
    let order: Vec<usize> = [
        "\"statusLine\"",
        "\"autoMemoryEnabled\"",
        "\"permissions\"",
        "\"env\"",
        "\"hooks\"",
    ]
    .iter()
    .map(|key| raw.find(key).unwrap())
    .collect();
    assert!(
        order.windows(2).all(|pair| pair[0] < pair[1]),
        "changed the order of local keys: {raw}"
    );
}

#[test]
fn reordered_but_equal_wiring_is_not_a_difference() {
    // Passing example: a wiring where only the order was changed by hand (the order of tables is not compared). Failing
    // example: a wiring with a changed value.
    let tree = Tree::synced("sync-reorder");
    let mut data: Value = serde_json::from_str(&tree.read(SETTINGS)).unwrap();
    // serde_json writes the keys of a table in sorted order (the order differs from that of the wiring).
    write(&tree.root, SETTINGS, &serde_json::to_string_pretty(&data).unwrap());
    assert_eq!(tree.sync(&["--check"]).status.code(), Some(0));
    data["env"]["CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION"] = json!("true");
    write(&tree.root, SETTINGS, &data.to_string());
    let done = tree.sync(&["--check"]);
    assert_eq!(done.status.code(), Some(1));
    assert!(
        stdout(&done).contains("    .claude/settings.json の env\n"),
        "{}",
        stdout(&done)
    );
}

/// The rules for CLI names that the previous wiring had (the 11 rules).
const OLD_ALLOW: [&str; 11] = [
    "install",
    "sync",
    "version",
    "restart",
    "doctor",
    "docs",
    "markup",
    "claims",
    "drift",
    "lint",
    "ts-syntax",
];

#[test]
fn sync_withdraws_the_old_name_allow_rules() {
    // A clone where the rules of the previous wiring (the 11 of the names) remain. sync withdraws those 11 by name and
    // keeps the rules the user added by hand. The withdrawal counts as a difference in --check,
    // and sync after the withdrawal shows no difference.
    let tree = Tree::synced("sync-retired-allow");
    let mut data: Value = serde_json::from_str(&tree.read(SETTINGS)).unwrap();
    let current = data["permissions"]["allow"].as_array().unwrap().clone();
    let old: Vec<Value> = OLD_ALLOW
        .iter()
        .map(|name| json!(format!("Bash(agents-harness {name}:*)")))
        .collect();
    let mut allow = vec![json!("Bash(mine:*)")];
    allow.extend(old.iter().cloned());
    allow.push(json!("Bash(agents-harness my-own:*)"));
    allow.extend(current.iter().cloned());
    data["permissions"]["allow"] = Value::Array(allow);
    write(&tree.root, SETTINGS, &serde_json::to_string_pretty(&data).unwrap());
    tree.commit_all();

    let done = tree.sync(&["--check"]);
    assert_eq!(
        done.status.code(),
        Some(1),
        "the withdrawal is not counted as a --check difference: {}",
        stdout(&done)
    );
    assert!(
        stdout(&done).contains("    .claude/settings.json の permissions.allow\n"),
        "{}",
        stdout(&done)
    );
    assert!(
        tree.status_paths().is_empty(),
        "--check wrote to the clone: {:?}",
        tree.status_paths()
    );

    let done = tree.sync(&[]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    let got: Value = serde_json::from_str(&tree.read(SETTINGS)).unwrap();
    let mut want = vec![json!("Bash(mine:*)"), json!("Bash(agents-harness my-own:*)")];
    want.extend(current.iter().cloned());
    assert_eq!(
        got["permissions"]["allow"],
        Value::Array(want),
        "does not withdraw the 11 with the previous name, or broke the user rules or the wiring rules"
    );

    // After the withdrawal there is no difference (the second sync writes nothing).
    assert_eq!(
        tree.sync(&["--check"]).status.code(),
        Some(0),
        "a difference remains after the withdrawal"
    );
    let before = tree.read(SETTINGS);
    assert_eq!(tree.sync(&[]).status.code(), Some(0));
    assert_eq!(tree.read(SETTINGS), before, "the second sync rewrote the wiring");
}

// --- Kinds that must always be included (the pair is also in tests/lib_delivery.rs) ----------------------------------

#[test]
fn synced_tree_lacks_no_merged_wiring() {
    type Change = fn(&mut Value);

    let tree = Tree::synced("sync-missing");
    let missing = |tree: &Tree| -> Vec<String> {
        let done = tree.harness(&["__delivery", "missing"]);
        serde_json::from_slice::<Vec<String>>(&done.stdout).unwrap()
    };
    let wired: Vec<String> = missing(&tree)
        .into_iter()
        .filter(|line| line.contains("マージする設定"))
        .collect();
    assert_eq!(
        wired,
        Vec::<String>::new(),
        "on a synced clone, the merged wiring was reported as missing"
    );
    let base: Value = serde_json::from_str(&tree.read(SETTINGS)).unwrap();
    let rows: [(&str, &str, Change); 3] = [
        ("remove autoMemoryEnabled", "autoMemoryEnabled", |data| {
            data.as_object_mut().unwrap().remove("autoMemoryEnabled");
        }),
        ("remove one harness item from deny", "permissions.deny", |data| {
            data["permissions"]["deny"].as_array_mut().unwrap().pop();
        }),
        ("remove one harness rule from allow", "permissions.allow", |data| {
            data["permissions"]["allow"].as_array_mut().unwrap().pop();
        }),
    ];
    for (label, key, change) in rows {
        let mut data = base.clone();
        change(&mut data);
        write(&tree.root, SETTINGS, &data.to_string());
        assert!(
            missing(&tree).iter().any(|line| line.contains(key)),
            "{label}: not reported as missing from the kinds that must be included"
        );
    }
}

// --- The harness repository and arguments ----------------------------------------------------------------------------

#[test]
fn harness_repo_is_refused() {
    for args in [&[][..], &["--check"][..], &["--to", "v9.9.9"][..]] {
        let tree = Tree::new("sync-refuse");
        write(&tree.root, common::HARNESS_MARKER, HARNESS_CARGO);
        let before = snapshot(&tree.root);
        let done = tree.sync(args);
        assert_eq!(done.status.code(), Some(2), "{args:?}");
        assert_eq!(
            text(&done.stderr),
            format!(
                "{} はハーネスのリポジトリ（配布元）なので、sync は何も書かない\n",
                tree.root.display()
            )
        );
        assert!(
            snapshot(&tree.root) == before,
            "{args:?}: wrote something in the harness repository"
        );
    }
    // Passing example: if the distribution name differs, it is treated as a destination.
    let tree = Tree::new("sync-refuse-other");
    write(&tree.root, common::HARNESS_MARKER, "[package]\nname = \"other\"\n");
    assert_eq!(tree.sync(&["--check"]).status.code(), Some(1));
}

#[test]
fn unknown_arguments_are_refused() {
    let tree = Tree::new("sync-args");
    for (args, shown) in [
        (&["--force"][..], "--force"),
        (&["--to", "a", "b"][..], "--to a b"),
        (&["x", "--to"][..], "x --to"),
    ] {
        let done = tree.sync(args);
        assert_eq!(done.status.code(), Some(2), "{args:?}");
        assert_eq!(
            text(&done.stderr),
            format!("知らない引数: {shown}（使い方: sync [--check] [--to [<tag>|latest]]）\n")
        );
    }
    assert!(
        snapshot(&tree.root).keys().all(|rel| rel.starts_with(".git")),
        "wrote something with an unknown argument"
    );
    // Passing example: --check may be placed anywhere.
    assert_eq!(tree.sync(&["--check", "--check"]).status.code(), Some(1));
}

// --- Words of the fragment -------------------------------------------------------------------------------------------

#[test]
fn fragment_comment_uses_the_heading_word() {
    let tree = Tree::synced("sync-fragment");
    let ledger = tree.ledger();
    let to = ledger
        .files()
        .into_iter()
        .find(|dest| ledger.source(dest) == "package.fragment.json")
        .unwrap();
    let fragment: Value = serde_json::from_str(
        &fs::read_to_string(repo_root().join("src/agents_harness/package.fragment.json")).unwrap(),
    )
    .unwrap();
    let comment: Vec<&str> = fragment["_comment"]
        .as_array()
        .unwrap()
        .iter()
        .map(|line| line.as_str().unwrap())
        .collect();
    let comment = comment.join("\n");
    write(&tree.root, &to, "{}\n");
    let out = stdout(&tree.sync(&["--check"]));
    let mut heading = None;
    for line in out.lines() {
        if line.starts_with("  ") && !line.starts_with("    ") && line.contains(": ") {
            heading = Some(
                line.trim()
                    .split(':')
                    .next()
                    .unwrap()
                    .split('（')
                    .next()
                    .unwrap()
                    .to_string(),
            );
        } else if line.trim() == to {
            break;
        }
    }
    let heading = heading.expect("does not list the fragments");
    assert_eq!(heading, "上書きする");
    assert!(
        comment.contains(&format!("「{heading}」")),
        "the _comment of the fragment is not written with the words of the sync heading ({heading})"
    );
}

// --- Named-reference rewriting (synced clone) -------------------------------------------------------------------------

/// The range of inline code in a line (closed by a run of backticks of the same length).
fn inline_code(line: &str) -> Vec<(usize, usize)> {
    let bytes = line.as_bytes();
    let mut out = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] != b'`' {
            at += 1;
            continue;
        }
        let start = at;
        while at < bytes.len() && bytes[at] == b'`' {
            at += 1;
        }
        let run = at - start;
        let mut probe = at;
        let mut closed = None;
        while probe < bytes.len() {
            if bytes[probe] == b'`' {
                let begin = probe;
                while probe < bytes.len() && bytes[probe] == b'`' {
                    probe += 1;
                }
                if probe - begin == run {
                    closed = Some(probe);
                    break;
                }
            } else {
                probe += 1;
            }
        }
        if let Some(end) = closed {
            out.push((start, end));
            at = end;
        }
    }
    out
}

#[test]
fn delivered_docs_open_in_the_synced_tree() {
    let tree = Tree::synced("sync-rewrite");
    let ledger = tree.ledger();
    let link = Regex::new(r"\]\(([^()\s]+)\)").unwrap();
    // Only documents that have an exception (KEEP_SECTIONS, KEEP_SPOTS) may keep named references after rewriting.
    let keeps = [
        ".agents/harness/docs/layout.md",
        ".agents/harness/docs/checks.md",
        ".agents/harness/docs/documentation.md",
        ".agents/harness/docs/languages.md",
    ];
    for dest in ledger.files() {
        // The delivered content is the same as the bundled content after rewriting (the rules themselves are in the
        // unit tests of src/delivery/rewrite/references.rs).
        let want = tree.harness(&["__delivery", "content", &dest]).stdout;
        assert!(
            fs::read(tree.path(&dest)).unwrap() == want,
            "{dest} differs from the bundled content"
        );
        if !dest.ends_with(".md") {
            continue;
        }
        let body = tree.read(&dest);
        if !keeps.contains(&dest.as_str()) {
            assert!(
                !body.contains("src/agents_harness"),
                "a reference outside the exceptions remains in {dest} of the synced clone"
            );
        }
        let dir = Path::new(&dest).parent().unwrap();
        let mut fenced = false;
        for line in body.lines() {
            let trimmed = line.trim_start_matches(' ');
            if line.len() - trimmed.len() <= 3 && (trimmed.starts_with("```") || trimmed.starts_with("~~~")) {
                fenced = !fenced;
                continue;
            }
            if fenced {
                continue;
            }
            let code = inline_code(line);
            for found in link.captures_iter(line) {
                let group = found.get(1).unwrap();
                let path = group.as_str().split('#').next().unwrap();
                let inside = code
                    .iter()
                    .any(|(start, end)| *start <= group.start() && group.end() <= *end);
                if inside || path.is_empty() || path.contains("://") {
                    continue;
                }
                assert!(
                    tree.root.join(dir).join(path).exists(),
                    "the link does not resolve at the delivered place: {} ({dest})",
                    group.as_str()
                );
            }
        }
    }
    let worker = tree.read(".agents/harness/prompts/worker.md");
    assert!(
        worker.contains("`.agents/harness/docs/multi-agent.md`")
            && tree.path(".agents/harness/docs/multi-agent.md").is_file(),
        "the role prompt worker.md does not point to the delivered operations document by that path"
    );
    assert_eq!(
        tree.sync(&["--check"]).status.code(),
        Some(0),
        "--check right after rewriting and delivering reports a difference"
    );
}

// --- Staging of the record -------------------------------------------------------------------------------------------

#[test]
fn uncommitted_records_are_staged() {
    type Change = fn(&Tree);

    let tree = Tree::synced("sync-stage");
    tree.commit_all();
    let done = tree.sync(&[]);
    assert!(
        stdout(&done).ends_with("\n差は無かった。\n") && !stdout(&done).contains("git add"),
        "printed a git add line on a clone with no difference and no record change: {}",
        stdout(&done)
    );
    let rows: [(&str, Change); 2] = [
        (RECORD, |tree| {
            let body = format!("# 手で足した説明\n{}", tree.read(RECORD));
            write(&tree.root, RECORD, &body);
        }),
        // The pin is set to this build's version (with a pin of a different version, a plain sync stops at the version
        // check).
        (CONF_D, |tree| write(&tree.root, CONF_D, &pin_line(&common::running()))),
    ];
    for (rel, change) in rows {
        change(&tree);
        let done = tree.sync(&[]);
        assert_eq!(done.status.code(), Some(0));
        let out = stdout(&done);
        assert!(
            out.contains(&format!(
                "\nハーネスのファイルとフックの設定に差は無かった。{rel} に commit していない変更がある。\n\n次にすること:\n"
            )),
            "{out}"
        );
        assert!(
            out.contains("sync が git add でステージした（1 個のファイル。commit はしていない。")
                && !out.contains("git add --"),
            "on a clone where only {rel} changed, does not say the number staged: {out}"
        );
        assert_eq!(
            tree.staged(),
            BTreeSet::from([rel.to_string()]),
            "on a clone where only {rel} changed, {rel} is not staged"
        );
        assert_eq!(
            tree.status_paths(),
            BTreeSet::from([rel.to_string()]),
            "on a clone where only {rel} changed, sync wrote other things"
        );
        tree.commit_all();
    }
}

// --- Seeds that are behind --------------------------------------------------------------------------------------------

/// The command that "next steps" names when the seeds are behind. The automatic upgrade of an older version looks for
/// this exact text, so it is written here and not read from the code.
const APPLY_STEP: &str = "`.agents/harness/bin/bootstrap template apply`";
const TEMPLATE_RECORD: &str = ".config/agent-harness-template.toml";
const SEED: &str = "docs/directories.md";

/// The seeds of the clone against the bundle: what "next steps" says about them, in every state. The whole output is
/// read, so that no other line names `APPLY_STEP`. In each row sync has one file to write (the removed bootstrap).
#[test]
fn next_steps_name_template_apply_only_when_the_seeds_are_behind() {
    let tree = Tree::synced("sync-seeds");
    write(&tree.root, CONF_D, &pin_line(&common::running()));
    // The settings file as init places it, which `template apply` replaces with the seed.
    let scaffold = tree.harness(&["__config", "scaffold"]);
    assert!(scaffold.status.success(), "{}", text(&scaffold.stderr));
    write(&tree.root, CONFIG, &stdout(&scaffold));
    let next = || {
        fs::remove_file(tree.path(ENTRY)).expect("cannot remove");
        let done = tree.sync(&[]);
        assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
        stdout(&done)
    };
    let apply = |args: &[&str]| {
        let mut full = vec!["template", "apply"];
        full.extend_from_slice(args);
        tree.harness(&full)
    };
    // Drops the entry of `SEED` from the record, so that the file as it is now has no base.
    let forget = || {
        let record = tree.read(TEMPLATE_RECORD);
        let kept: Vec<&str> = record.lines().filter(|line| !line.contains(SEED)).collect();
        assert_ne!(kept.len(), record.lines().count(), "{record}");
        write(&tree.root, TEMPLATE_RECORD, &format!("{}\n", kept.join("\n")));
    };

    // Failing example: a clone without a record of seeds gets no line about them.
    let out = next();
    assert!(!out.contains("template apply") && !out.contains("seed"), "{out}");

    // Failing example: seeds that are current.
    let done = apply(&[]);
    assert_eq!(done.status.code(), Some(0), "{}", stdout(&done));
    tree.commit_all();
    let out = next();
    assert!(!out.contains("template apply") && !out.contains("seed"), "{out}");

    // Passing example: `template apply` has a file to write. The item comes before the commit, and following it leaves
    // nothing behind.
    fs::remove_file(tree.path(SEED)).expect("cannot remove");
    forget();
    let out = next();
    let (step, commit) = (out.find(APPLY_STEP), out.find("git diff --cached"));
    assert!(step.is_some() && step < commit, "{out}");
    assert_eq!(apply(&[]).status.code(), Some(0));
    assert_eq!(apply(&["--check"]).status.code(), Some(0));
    assert_eq!(
        tree.status_paths(),
        BTreeSet::new(),
        "the steps do not end where the clone was"
    );

    // The same item when no delivered file differs and only a record is uncommitted.
    fs::remove_file(tree.path(SEED)).expect("cannot remove");
    forget();
    write(
        &tree.root,
        CONF_D,
        &format!("# a note\n{}", pin_line(&common::running())),
    );
    let done = tree.sync(&[]);
    assert!(stdout(&done).contains(APPLY_STEP), "{}", stdout(&done));
    assert_eq!(apply(&[]).status.code(), Some(0));
    tree.commit_all();

    // Failing example: only a file that cannot be applied. It is named, and the command is not offered as the way on.
    fs::remove_file(tree.path(SEED)).expect("cannot remove");
    symlink("adr/README.md", tree.path(SEED)).expect("symlink");
    let out = next();
    assert!(!out.contains(APPLY_STEP) && out.contains(SEED), "{out}");
    // It sends the reader to `template apply`, which writes the results to look at and says how to correct each file.
    assert!(
        out.contains(".agents/harness/bin/bootstrap template apply を実行すると"),
        "{out}"
    );

    // With another file to write, both are said.
    fs::remove_file(tree.path("docs/adr/README.md")).expect("cannot remove");
    let record = tree.read(TEMPLATE_RECORD);
    let kept: Vec<&str> = record
        .lines()
        .filter(|line| !line.contains("docs/adr/README.md"))
        .collect();
    write(&tree.root, TEMPLATE_RECORD, &format!("{}\n", kept.join("\n")));
    let out = next();
    assert!(out.contains(APPLY_STEP) && out.contains(SEED), "{out}");

    // Failing example: a unit that the clone declined.
    assert_eq!(
        apply(&["directories", "--decline", "directories"]).status.code(),
        Some(0)
    );
    assert_eq!(apply(&[]).status.code(), Some(0));
    let out = next();
    assert!(!out.contains("template apply") && !out.contains("seed"), "{out}");
}

/// A clone committed with one delivered document edited and another removed, so that sync has two things to write (an
/// overwrite and a new placement) that differ from HEAD, with a change staged outside sync (`notes/staged.txt`), an edit that is not staged
/// (`notes/edit.txt`) and a file that is not tracked (`notes/new.txt`).
fn tree_with_work_around_sync(label: &str) -> Tree {
    let tree = Tree::synced(label);
    write(&tree.root, "notes/edit.txt", "before\n");
    write(&tree.root, CHANGED_DOC, "手で書き換えた\n");
    fs::remove_file(tree.path(REMOVED_DOC)).unwrap();
    tree.commit_all();
    write(&tree.root, "notes/staged.txt", "staged\n");
    tree.git(&["add", "--", "notes/staged.txt"]);
    write(&tree.root, "notes/edit.txt", "after\n");
    write(&tree.root, "notes/new.txt", "new\n");
    tree
}

const CHANGED_DOC: &str = ".agents/harness/docs/checks.md";
const REMOVED_DOC: &str = ".agents/harness/docs/hooks.md";

#[test]
fn sync_stages_what_it_wrote_and_leaves_other_changes() {
    // Failing example (before sync): nothing that sync will write is staged. Passing example (after): the two files are staged,
    // the count in "next steps" is theirs only, and the change staged outside sync, the edit that is not staged and the
    // file that is not tracked stay as they were. It does not commit.
    let tree = tree_with_work_around_sync("sync-stage-written");
    let head = tree.git(&["rev-parse", "HEAD"]);
    assert_eq!(tree.staged(), BTreeSet::from(["notes/staged.txt".to_string()]));
    let done = tree.sync(&[]);
    assert_eq!(done.status.code(), Some(0), "{}{}", stdout(&done), text(&done.stderr));
    let out = stdout(&done);
    assert_eq!(
        tree.staged(),
        BTreeSet::from([
            CHANGED_DOC.to_string(),
            REMOVED_DOC.to_string(),
            "notes/staged.txt".to_string()
        ]),
        "{out}"
    );
    assert_eq!(
        tree.unstaged(),
        BTreeSet::from(["notes/edit.txt".to_string(), "notes/new.txt".to_string()]),
        "sync touched an unstaged edit or an untracked file, or did not stage what it wrote: {out}"
    );
    assert!(
        out.contains("sync が git add でステージした（2 個のファイル。commit はしていない。")
            && !out.contains("git add --"),
        "{out}"
    );
    assert_eq!(tree.git(&["rev-parse", "HEAD"]), head, "sync committed");
}

#[test]
fn sync_check_stages_nothing_and_lists_the_paths_it_would_stage() {
    // Passing example: with --check the index is byte-for-byte the same, the exit code is 1 (there is a difference), and the
    // paths a run without --check would stage are listed before the note. Failing example: the same clone without --check
    // stages them (the previous test).
    let tree = tree_with_work_around_sync("sync-stage-check");
    let index = || fs::read(tree.path(".git/index")).unwrap();
    let before = index();
    let done = tree.sync(&["--check"]);
    assert_eq!(done.status.code(), Some(1), "{}{}", stdout(&done), text(&done.stderr));
    assert!(index() == before, "--check changed the index");
    assert_eq!(tree.staged(), BTreeSet::from(["notes/staged.txt".to_string()]));
    let out = stdout(&done);
    assert!(
        out.contains("\n--check を付けずに実行すると、配布・書き換え・削除するファイルを、sync が次のパスで git add してステージする（commit はしない）:\n")
            && out.contains("\n  .agents/harness/docs\n\n--check なので何も書いていない。\n"),
        "{out}"
    );
}

#[test]
fn sync_hands_the_git_add_line_to_the_user_when_its_own_git_add_fails() {
    // Failing example: with .git/index.lock present, git add fails; the exit code stays 0 (the other stages decide), nothing
    // is staged, and "next steps" gives the reason and the git add line. Passing example: once the lock is removed, the same
    // line run by hand stages the files.
    let tree = tree_with_work_around_sync("sync-stage-lock");
    let lock = tree.path(".git/index.lock");
    fs::write(&lock, "").unwrap();
    let done = tree.sync(&[]);
    assert_eq!(done.status.code(), Some(0), "{}{}", stdout(&done), text(&done.stderr));
    let out = stdout(&done);
    assert!(
        out.contains("sync の git add が失敗した（") && out.contains("\n     git add -- .agents/harness/docs"),
        "{out}"
    );
    assert!(!out.contains("sync が git add でステージした"), "{out}");
    fs::remove_file(&lock).unwrap();
    assert_eq!(tree.staged(), BTreeSet::from(["notes/staged.txt".to_string()]));
    tree.git(&["add", "--", ".agents/harness/docs"]);
    assert!(tree.staged().contains(CHANGED_DOC) && tree.staged().contains(REMOVED_DOC));
}

#[test]
fn next_steps_name_the_root_when_run_below_it() {
    // If cwd is not the clone root, the root is added to "what to do next".
    let tree = Tree::new("sync-below");
    fs::create_dir_all(tree.path("sub")).unwrap();
    let home = tree.scratch.path.join("home").display().to_string();
    let env = vec![
        ("PATH".to_string(), "/usr/bin:/bin".to_string()),
        ("HOME".to_string(), home),
        ("GIT_CONFIG_GLOBAL".to_string(), "/dev/null".to_string()),
    ];
    let done = run_env(&tree.path("sub"), &bin(), &env, &["sync"]);
    assert!(
        stdout(&done).contains(&format!("\n次にすること（{} で実行する）:\n", tree.root.display())),
        "{}",
        stdout(&done)
    );
    assert!(tree.path(ENTRY).is_file(), "not delivered to the root");
    // Passing example: if launched at the root, it is not added.
    tree.commit_all();
    write(&tree.root, RECORD, &format!("# x\n{}", tree.read(RECORD)));
    assert!(stdout(&tree.sync(&[])).contains("\n次にすること:\n"));
}

// --- Codex trust -----------------------------------------------------------------------------------------------------

#[test]
fn codex_notice_only_when_wiring_changes() {
    let tree = Tree::new("sync-codex");
    assert!(
        stdout(&tree.sync(&[])).contains(CODEX_NOTICE),
        "a sync that placed the Codex wiring does not say to trust the hooks again"
    );
    let doc = ".agents/harness/docs/checks.md";
    let body = format!("{}\n書き換えた行。\n", tree.read(doc));
    write(&tree.root, doc, &body);
    assert!(
        !stdout(&tree.sync(&[])).contains(CODEX_NOTICE),
        "a sync that does not rewrite the Codex wiring said to trust the hooks again"
    );
    // It is not shown when only the executable permission differs either (the content is the same, so the trust hash
    // does not change).
    fs::set_permissions(tree.path(".agents/hooks.json"), fs::Permissions::from_mode(0o755)).unwrap();
    let out = stdout(&tree.sync(&[]));
    assert!(
        out.contains(".agents/hooks.json（実行権限だけが違う）") && !out.contains(CODEX_NOTICE),
        "{out}"
    );
}

// --- Unreadable names ------------------------------------------------------------------------------------------------

#[test]
fn unreadable_names_are_listed() {
    use std::os::unix::ffi::OsStrExt;
    let tree = Tree::new("sync-unreadable-names");
    let bad = std::ffi::OsStr::from_bytes(b".agents/harness/docs/bad\xff.md");
    let other = std::ffi::OsStr::from_bytes(b".agents/harness/docs/other\xfe.md");
    write(&tree.root, ".agents/harness/docs/ok.md", "x\n");
    for name in [bad, other] {
        fs::write(tree.root.join(name), "x\n").unwrap();
    }
    let done = Command::new("git")
        .args(["add", "--", ".agents/harness/docs/ok.md"])
        .arg(bad)
        .current_dir(&tree.root)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .unwrap();
    assert!(done.status.success());
    let out = stdout(&tree.sync(&["--check"]));
    assert!(
        out.contains(
            "  配布先のディレクトリにある、配布していないもの（削除しない）: 3 件\n    .agents/harness/docs/bad\u{fffd}.md\n    \
             .agents/harness/docs/ok.md\n    .agents/harness/docs/other\u{fffd}.md\n"
        ),
        "unreadable names, both tracked and not yet tracked, in a delivery directory are not listed among the leftovers: {out}"
    );
    // The list of tracked paths (which decides what to stage) also does not stop on a clone with unreadable names.
    let done = tree.sync(&[]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    assert!(
        tree.staged().contains(".agents/harness/bin/bootstrap") && !stdout(&done).contains("git add --"),
        "{}",
        stdout(&done)
    );
}

// --- sync --to (closed mise) -----------------------------------------------------------------------------------------

/// Makes the executable in the location a symlink to the built executable. `pin::exe::runs_from` compares by the resolved
/// path, so it delivers on the spot without handing over to this location.
fn self_install(mise: &ClosedMise, version: &str) -> PathBuf {
    let place = mise.place(version);
    fs::create_dir_all(&place).unwrap();
    fs::write(
        place.parent().unwrap().join(".mise.backend.toml"),
        format!("short = \"{0}\"\nfull = \"{0}\"\nexplicit_backend = true", common::TOOL),
    )
    .unwrap();
    let placed = place.join("harness");
    let _ = fs::remove_file(&placed);
    common::built::remember_built();
    symlink(bin(), &placed).unwrap();
    placed
}

/// The pinned version in conf.d (the value of `"<tool>" = "<version>"`).
fn pinned(tree: &Tree) -> String {
    common::pinned_version_strict(&tree.root)
}

fn sync_in(tree: &Tree, mise: &ClosedMise, args: &[&str]) -> Output {
    let mut full = vec!["sync"];
    full.extend_from_slice(args);
    run_env(&tree.root, &bin(), &mise.env, &full)
}

#[test]
fn to_refuses_a_prerelease() {
    // Failing example: a prerelease version cannot be used for pinning (the location of mise install and the way conf.d
    // is resolved disagree). Even with --check, and even if the location exists, it prints the
    // reason and ends with 1, writes nothing to the clone, and does not hand over to the version in the location.
    let Some(mise) = ClosedMise::new("sync-to-prerelease") else {
        eprintln!("no mise, so the sync --to prerelease set is not run");
        return;
    };
    let tree = Tree::synced("sync-to-prerelease-tree");
    self_install(&mise, "v0.0.1");
    write(&tree.root, CONF_D, &pin_line("v0.0.1"));
    tree.commit_all();
    mise.fake_install("v1.0.0-rc.1", "");
    let before = snapshot(&tree.root);
    for args in [&["--to", "v1.0.0-rc.1"][..], &["--to", "v1.0.0-rc.1", "--check"][..]] {
        let done = sync_in(&tree, &mise, args);
        assert_eq!(done.status.code(), Some(1), "{args:?}: {}", stdout(&done));
        assert_eq!(
            text(&done.stderr),
            "v1.0.0-rc.1 は prerelease のバージョンで、固定に使えない（mise は、インストール先のディレクトリと conf.d の値を別の名前に対応付けるので、配布した bootstrap が harness を起動できない）（何も書いていない）\n"
        );
        assert_eq!(stdout(&done), "", "{args:?}");
    }
    assert!(
        snapshot(&tree.root) == before,
        "sync --to a prerelease version wrote something"
    );
    assert!(
        mise.calls().is_empty(),
        "handed over to the location of a prerelease version: {:?}",
        mise.calls()
    );
    // Passing example: --check to the current version that is not a prerelease has 0 differences (the pair that hands
    // over to a different version is `to_installs_writes_and_hands_over`).
    let done = sync_in(&tree, &mise, &["--to", "v0.0.1", "--check"]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
}

#[test]
fn to_installs_writes_and_hands_over() {
    let Some(mise) = ClosedMise::new("sync-to") else {
        eprintln!("no mise, so the sync --to set is not run");
        return;
    };
    let tree = Tree::synced("sync-to-tree");
    self_install(&mise, "v0.0.1");
    write(&tree.root, CONF_D, &pin_line("v0.0.1"));
    tree.commit_all();
    let done = sync_in(&tree, &mise, &["--check"]);
    assert_eq!(
        done.status.code(),
        Some(0),
        "--check on a pinned and delivered clone does not give 0 differences: {}",
        stdout(&done)
    );
    // Failing example: with a version that is not installed (a closed mise does not go out to fetch), it stops without
    // writing anything.
    let before = snapshot(&tree.root);
    let done = sync_in(&tree, &mise, &["--to", "v0.0.9"]);
    assert_eq!(done.status.code(), Some(1), "{}", stdout(&done));
    assert!(
        text(&done.stderr).starts_with("github:Vaduz/agents-harness@v0.0.9 を mise でインストールできない: ")
            && text(&done.stderr).ends_with("（何も書いていない）\n"),
        "{}",
        text(&done.stderr)
    );
    assert!(
        snapshot(&tree.root) == before,
        "sync --to a version that cannot be installed wrote something"
    );
    // For a version in a different location, it writes conf.d and then hands over to the sync of that version. --check
    // writes nothing.
    mise.fake_install("v0.0.2", "");
    let done = sync_in(&tree, &mise, &["--to", "v0.0.2", "--check"]);
    assert_eq!(done.status.code(), Some(1));
    assert_eq!(
        stdout(&done),
        format!(
            "バージョンの固定\n  {CONF_D}: v0.0.1 → v0.0.2\n  github:Vaduz/agents-harness@v0.0.2 を mise でインストールしてから、そのバージョンでハーネスのファイルとフックの設定を一致させる\n\n--check なので何も書いていない。\n"
        )
    );
    assert!(
        snapshot(&tree.root) == before && mise.calls().is_empty(),
        "--check of sync --to wrote something or handed over"
    );
    // Passing example: --check with the same version as the pin is 0.
    assert_eq!(
        sync_in(&tree, &mise, &["--to", "v0.0.1", "--check"]).status.code(),
        Some(0)
    );
    let done = sync_in(&tree, &mise, &["--to", "v0.0.2"]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    assert_eq!(pinned(&tree), "v0.0.2");
    assert_eq!(
        mise.calls(),
        vec!["v0.0.2 sync".to_string()],
        "does not hand over to the sync of the pinned version"
    );
    assert_eq!(
        text(&done.stderr),
        "固定したバージョン（0.0.2）の sync で、ハーネスのファイルとフックの設定を一致させる\n"
    );
    // For a version in the same location (the running executable), it aligns on the spot without handing over, and
    // stages conf.d.
    self_install(&mise, "v0.0.3");
    let done = sync_in(&tree, &mise, &["--to", "v0.0.3"]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    assert_eq!(mise.calls().len(), 1, "handed over to the same location");
    assert_eq!(tree.staged(), BTreeSet::from([CONF_D.to_string()]), "{}", stdout(&done));
    assert!(
        !text(&done.stderr).contains("の sync で、ハーネスのファイルとフックの設定を一致させる"),
        "{}",
        text(&done.stderr)
    );
    assert_eq!(pinned(&tree), "v0.0.3");
}

/// Replaces the fake version in the location with an executable that runs `body` in the clone (the clone root is the working
/// directory of the sync it is handed over to).
fn handed_over_script(mise: &ClosedMise, version: &str, body: &str) {
    let placed = mise.fake_install(version, "");
    common::write_exec(&placed, &format!("#!/bin/sh\n{body}\n"));
}

/// A synced clone pinned to v0.0.1 (the running executable's location) and committed.
fn pinned_tree_with_work(mise: &ClosedMise, label: &str) -> Tree {
    self_install(mise, "v0.0.1");
    let tree = Tree::synced(label);
    write(&tree.root, CONF_D, &pin_line("v0.0.1"));
    tree.commit_all();
    tree
}

#[test]
fn to_stages_what_an_older_sync_it_handed_over_to_wrote() {
    // The sync handed over to may be an older version that does not stage. Failing example (what such a child leaves): the files
    // it rewrote and removed and conf.d are not staged. Passing example: the parent stages them by the record and conf.d, and not the
    // change staged outside, the edit that is not staged, nor the file that is not tracked. A path in the record that exists
    // neither in the working tree nor in the index does not make git add fail.
    let Some(mise) = ClosedMise::new("sync-to-stage-old") else {
        eprintln!("no mise, so the sync --to set is not run");
        return;
    };
    let tree = pinned_tree_with_work(&mise, "sync-to-stage-old-tree");
    let ghost = ".agents/harness/docs/ghost.md";
    let record = tree.read(RECORD).replace(
        &format!("  \"{CHANGED_DOC}\",\n"),
        &format!("  \"{CHANGED_DOC}\",\n  \"{ghost}\",\n"),
    );
    write(&tree.root, RECORD, &record);
    write(&tree.root, "notes/edit.txt", "before\n");
    tree.commit_all();
    write(&tree.root, "notes/staged.txt", "staged\n");
    tree.git(&["add", "--", "notes/staged.txt"]);
    write(&tree.root, "notes/edit.txt", "after\n");
    write(&tree.root, "notes/new.txt", "new\n");
    let lacking = Command::new("git")
        .args(["add", "--", ghost])
        .current_dir(&tree.root)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .unwrap();
    assert!(
        !lacking.status.success(),
        "git add of a path that does not exist succeeds: there would be no reason to exclude that path"
    );
    handed_over_script(
        &mise,
        "v0.0.2",
        &format!("echo rewritten > {CHANGED_DOC}\nrm {REMOVED_DOC}\nexit 0"),
    );
    let head = tree.git(&["rev-parse", "HEAD"]);
    let done = sync_in(&tree, &mise, &["--to", "v0.0.2"]);
    let out = stdout(&done);
    assert_eq!(done.status.code(), Some(0), "{out}{}", text(&done.stderr));
    assert_eq!(
        tree.staged(),
        BTreeSet::from([
            CONF_D.to_string(),
            CHANGED_DOC.to_string(),
            REMOVED_DOC.to_string(),
            "notes/staged.txt".to_string()
        ]),
        "{out}"
    );
    assert_eq!(
        tree.unstaged(),
        BTreeSet::from(["notes/edit.txt".to_string(), "notes/new.txt".to_string()]),
        "{out}"
    );
    assert!(
        out.contains("sync --to が git add でステージした（3 個のファイル。") && !out.contains("失敗した"),
        "{out}"
    );
    assert_eq!(tree.git(&["rev-parse", "HEAD"]), head, "sync --to committed");
}

#[test]
fn to_does_not_stage_an_edit_in_a_merge_target_the_sync_it_handed_over_to_did_not_write() {
    // Failing example: the user has an edit that is not staged in .claude/settings.json (a file the sync merges keys into), and the
    // sync handed over to merges nothing: the edit stays unstaged (the file is not named, though it is on this version's list
    // of merge targets). Passing example: when the sync handed over to writes the file, it is staged. The limit is that the whole
    // file is staged then, with the user's edit in it, as a sync that merges does by itself.
    let Some(mise) = ClosedMise::new("sync-to-stage-merge") else {
        eprintln!("no mise, so the sync --to set is not run");
        return;
    };
    let tree = pinned_tree_with_work(&mise, "sync-to-stage-merge-tree");
    let edited = format!("{}\n", tree.read(SETTINGS));
    write(&tree.root, SETTINGS, &edited);
    handed_over_script(&mise, "v0.0.2", &format!("echo rewritten > {CHANGED_DOC}"));
    let done = sync_in(&tree, &mise, &["--to", "v0.0.2"]);
    assert_eq!(done.status.code(), Some(0), "{}{}", stdout(&done), text(&done.stderr));
    assert_eq!(
        tree.staged(),
        BTreeSet::from([CONF_D.to_string(), CHANGED_DOC.to_string()]),
        "{}",
        stdout(&done)
    );
    assert_eq!(tree.unstaged(), BTreeSet::from([SETTINGS.to_string()]));
    // The same clone, but the sync handed over to merges into the file.
    handed_over_script(
        &mise,
        "v0.0.3",
        &format!("echo rewritten > {CHANGED_DOC}\necho '{{}}' > {SETTINGS}"),
    );
    self_install(&mise, "v0.0.1");
    write(&tree.root, CONF_D, &pin_line("v0.0.1"));
    tree.git(&["reset", "-q", "--", "."]);
    write(&tree.root, SETTINGS, &edited);
    let done = sync_in(&tree, &mise, &["--to", "v0.0.3"]);
    assert_eq!(done.status.code(), Some(0), "{}{}", stdout(&done), text(&done.stderr));
    assert!(tree.staged().contains(SETTINGS), "{}", stdout(&done));
}

#[test]
fn to_leaves_the_staging_to_the_sync_it_handed_over_to_when_that_failed() {
    // Failing example: the sync handed over to rewrote a file and ended with 3. The parent does not stage (it does not know what
    // was written, and the record may list files that were not), and the exit code stays the child's. Passing example: the
    // same child ending with 0 is staged (the test above).
    let Some(mise) = ClosedMise::new("sync-to-stage-failed") else {
        eprintln!("no mise, so the sync --to set is not run");
        return;
    };
    let tree = pinned_tree_with_work(&mise, "sync-to-stage-failed-tree");
    handed_over_script(&mise, "v0.0.2", &format!("echo rewritten > {CHANGED_DOC}\nexit 3"));
    let done = sync_in(&tree, &mise, &["--to", "v0.0.2"]);
    assert_eq!(done.status.code(), Some(3), "{}{}", stdout(&done), text(&done.stderr));
    assert_eq!(tree.staged(), BTreeSet::new(), "{}", stdout(&done));
    assert!(!stdout(&done).contains("git add でステージした"), "{}", stdout(&done));
}

#[test]
fn to_hands_the_git_add_line_to_the_user_when_its_own_git_add_fails() {
    // Failing example: the lock of the index exists when the parent stages, so git add fails; the exit code stays 0 (the child's),
    // and the reason and the git add line are printed. Passing example: the paths of the line include the file the child
    // rewrote and conf.d.
    let Some(mise) = ClosedMise::new("sync-to-stage-lock") else {
        eprintln!("no mise, so the sync --to set is not run");
        return;
    };
    let tree = pinned_tree_with_work(&mise, "sync-to-stage-lock-tree");
    handed_over_script(
        &mise,
        "v0.0.2",
        &format!("echo rewritten > {CHANGED_DOC}\n: > .git/index.lock\nexit 0"),
    );
    let done = sync_in(&tree, &mise, &["--to", "v0.0.2"]);
    let out = stdout(&done);
    assert_eq!(done.status.code(), Some(0), "{out}{}", text(&done.stderr));
    assert!(
        out.contains("sync --to の git add が失敗した（") && out.contains(CHANGED_DOC) && out.contains(CONF_D),
        "{out}"
    );
    fs::remove_file(tree.path(".git/index.lock")).unwrap();
    assert_eq!(tree.staged(), BTreeSet::new());
}

#[test]
fn to_says_the_count_once_when_the_sync_it_handed_over_to_staged_by_itself() {
    // The sync handed over to is the built executable (an sh that execs it, in the location of another version), which stages
    // by itself. Passing example: the count is said once, by the child, and the parent says nothing more. Failing example (the
    // old child above): the parent says it.
    let Some(mise) = ClosedMise::new("sync-to-stage-new") else {
        eprintln!("no mise, so the sync --to set is not run");
        return;
    };
    let tree = pinned_tree_with_work(&mise, "sync-to-stage-new-tree");
    write(&tree.root, CHANGED_DOC, "手で書き換えた\n");
    tree.commit_all();
    handed_over_script(&mise, "v0.0.2", &format!("exec {} \"$@\"", bin().display()));
    let done = sync_in(&tree, &mise, &["--to", "v0.0.2"]);
    let out = stdout(&done);
    assert_eq!(done.status.code(), Some(0), "{out}{}", text(&done.stderr));
    assert_eq!(
        tree.staged(),
        BTreeSet::from([CONF_D.to_string(), CHANGED_DOC.to_string()]),
        "{out}"
    );
    assert_eq!(out.matches("git add でステージした").count(), 1, "{out}");
    assert!(!out.contains("sync --to が git add でステージした"), "{out}");
}

/// The heads of the pin file and conf.d. (settings language, display language, head of the pin
/// file, head of conf.d).
const HEADS: [(&str, &str, &str, &str); 2] = [
    (
        "en",
        "ja",
        "# The list of files the harness distributed last time (delivered) and the language of the distributed documents \
         (language). Written by sync.\n\
         # The version pin is in .config/mise/conf.d/agents-harness.toml.\n",
        "# Version pin of agents-harness. Only agents-harness's init and sync --to write this file \
         (the guard stops other writes).\n\
         # The package holds the tool name; only the version (tag) is read from here.\n",
    ),
    (
        "ja",
        "en",
        "# ハーネスが前に配布した一覧（delivered）と、配布した文書の言語（language）。sync が書く。\n# バージョンの固定は .config/mise/conf.d/agents-harness.toml にある。\n",
        "# agents-harness のバージョンの固定。書くのは agents-harness の init と sync --to だけ（guard が止める）。\n# ツールの名前は package が持ち、ここからはバージョン（tag）だけを読む。\n",
    ),
];

#[test]
fn heads_follow_the_repository_language() {
    // The note at the head of the pin file that sync newly creates and of the conf.d that sync
    // --to writes is drawn in the language of the target clone's settings and does not change with the display language.
    // The key lines do not change with the language.
    let Some(mise) = ClosedMise::new("sync-heads") else {
        eprintln!("no mise, so the set for the language of the header comment is not run");
        return;
    };
    self_install(&mise, "v0.0.1");
    for (lang, shown, pin_head, conf_head) in HEADS {
        let tree = Tree::new(&format!("sync-heads-{lang}"));
        write(&tree.root, CONFIG, &format!("[language]\nrepository = \"{lang}\"\n"));
        let mut env = mise.env.clone();
        env.push((common::LANG_ENV.to_string(), shown.to_string()));
        let done = run_env(&tree.root, &bin(), &env, &["sync"]);
        assert_eq!(done.status.code(), Some(0), "{lang}: {}", text(&done.stderr));
        let record = tree.read(RECORD);
        assert!(
            record.starts_with(&format!("{pin_head}language = \"{lang}\"\ndelivered = [\n")),
            "{lang}: {record}"
        );
        let done = run_env(&tree.root, &bin(), &env, &["sync", "--to", "v0.0.1"]);
        assert_eq!(done.status.code(), Some(0), "{lang}: {}", text(&done.stderr));
        assert_eq!(
            tree.read(CONF_D),
            format!("{conf_head}{}", pin_line("v0.0.1")),
            "{lang}"
        );
    }
}

// --- Verification against the pinned version ---------------------------------------------------

/// The standard error output when a plain sync stops at the version verification.
fn other_version_refusal(fixed: &str) -> String {
    let running = common::running();
    format!(
        "実行中のバージョン（{running}）が固定したバージョン（{fixed}）と違うので、何も書かない（違うバージョンのファイルを配布すると、固定したバージョンの sync --check で差が出る）。固定したバージョンで配布するなら harness sync --to {fixed}、固定するバージョンを実行中のものに替えるなら harness sync --to {running} を実行する\n"
    )
}

#[test]
fn plain_sync_refuses_another_version() {
    // Failing example: sync and sync --check of an executable that claims a version different from the pin (the built
    // executable) stop with 2 without writing anything, and point to sync --to that delivers at the pinned version and
    // sync --to that updates to the version running now (the form of running an executable newer than the pin directly
    // in a derived clone). Without mise the location cannot be looked up, so it is decided by the version string alone.
    let tree = Tree::synced("sync-other-version");
    write(&tree.root, CONF_D, &pin_line("v0.0.1"));
    tree.commit_all();
    let before = snapshot(&tree.root);
    for args in [&[][..], &["--check"][..]] {
        let done = tree.sync(args);
        assert_eq!(done.status.code(), Some(2), "{args:?}: {}", stdout(&done));
        assert_eq!(stdout(&done), "", "{args:?}");
        assert_eq!(text(&done.stderr), other_version_refusal("v0.0.1"), "{args:?}");
    }
    assert!(
        snapshot(&tree.root) == before,
        "a plain sync with a version different from the pinned one wrote something"
    );
    // Passing example: if the pin is this build's version, it passes. A pin written without v is also compared after
    // aligning it to the tag form.
    let running = common::running();
    for fixed in [running.as_str(), running.trim_start_matches('v')] {
        write(&tree.root, CONF_D, &pin_line(fixed));
        let done = tree.sync(&["--check"]);
        assert_eq!(done.status.code(), Some(0), "{fixed}: {}", text(&done.stderr));
    }
    // Passing example: a clone with no pin (no conf.d, or no version line) is not verified.
    write(&tree.root, CONF_D, "[tools]\n");
    assert_eq!(tree.sync(&["--check"]).status.code(), Some(0));
    fs::remove_file(tree.path(CONF_D)).unwrap();
    assert_eq!(tree.sync(&["--check"]).status.code(), Some(0));
}

#[test]
fn plain_sync_passes_from_the_pinned_place() {
    // Passing example: even if the version string in conf.d differs, it passes if the executable in the pinned
    // version's location (what bootstrap launches) claims the version running now. The forms: launching what `install`
    // placed in the location directly, the location being a symlink to the built executable, and the location being an sh that hands
    // off to the built executable with exec (the harness-only --package-dir form).
    let Some(mise) = ClosedMise::new("sync-pinned-place") else {
        eprintln!("no mise, so the set of a plain sync started from the pinned version's install directory is not run");
        return;
    };
    let tree = Tree::synced("sync-pinned-place-tree");
    write(&tree.root, CONF_D, &pin_line("v0.0.1"));
    tree.commit_all();
    let placed = mise.install("v0.0.1");
    for args in [&["sync", "--check"][..], &["sync"][..]] {
        let done = run_env(&tree.root, &placed, &mise.env, args);
        assert_eq!(done.status.code(), Some(0), "{args:?}: {}", text(&done.stderr));
    }
    // The built executable also passes, because the executable in the location claims the version running now.
    assert_eq!(sync_in(&tree, &mise, &["--check"]).status.code(), Some(0));
    self_install(&mise, "v0.0.1");
    let done = sync_in(&tree, &mise, &["--check"]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    common::write_exec(&placed, &format!("#!/bin/sh\nexec \"{}\" \"$@\"\n", bin().display()));
    let done = run_env(&tree.root, &placed, &mise.env, &["sync", "--check"]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    // Failing example: it stops if the executable in the location claims another version (a fake version claims
    // nothing). The executable in the location is launched only to ask its version, and sync is not passed to it.
    mise.fake_install("v0.0.1", "");
    let before = snapshot(&tree.root);
    let done = sync_in(&tree, &mise, &[]);
    assert_eq!(done.status.code(), Some(2), "{}", stdout(&done));
    assert_eq!(text(&done.stderr), other_version_refusal("v0.0.1"));
    assert!(
        snapshot(&tree.root) == before,
        "on a clone whose location has a fake version, a plain sync of the built executable wrote"
    );
    assert_eq!(mise.calls(), vec!["v0.0.1 --version".to_string()]);
    // Passing example: the handover of sync --to (the automatic update takes the same path). The destination is the
    // executable in the pinned version's location, and it delivers after passing the version verification.
    mise.install("v0.0.2");
    let done = sync_in(&tree, &mise, &["--to", "v0.0.2"]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    assert_eq!(pinned(&tree), "v0.0.2");
    assert_eq!(
        text(&done.stderr),
        "固定したバージョン（0.0.2）の sync で、ハーネスのファイルとフックの設定を一致させる\n"
    );
}

#[test]
fn to_moves_a_tree_at_the_previous_path_to_bootstrap() {
    // When sync --to is applied to a derived repository wired with the previous version's bootstrap path
    // (.agents/harness/bin/harness; before v1.1.0), the hook wiring, the git hook, the Codex wiring, and the fragment
    // come to launch the current bootstrap, hooks do not become duplicated, and the allow rule for the current path
    // goes in (the check for that rename. check-derived now builds by applying the bundled seeds to an empty clone and no
    // longer builds a clone with the previous path, so it is run here). The previous path's bootstrap disappears
    // from the record, and the rules for the previous path are withdrawn by name.
    let Some(mise) = ClosedMise::new("sync-to-previous-path") else {
        eprintln!("no mise, so the set of sync --to into a clone with the previous paths is not run");
        return;
    };
    let fresh = Tree::synced("sync-to-previous-path-fresh");
    let tree = Tree::synced("sync-to-previous-path-tree");
    // Return to the previous version's form: the body of bootstrap is at the previous path, every wiring launches the
    // previous path, and the record does not deliver the current path.
    let body = tree.read(ENTRY);
    fs::remove_file(tree.path(ENTRY)).unwrap();
    write(&tree.root, PREVIOUS_ENTRY, &body);
    fs::set_permissions(tree.path(PREVIOUS_ENTRY), fs::Permissions::from_mode(0o755)).unwrap();
    let wired = [
        SETTINGS,
        ".agents/hooks.json",
        ".agents/harness/githooks/pre-commit",
        ".agents/harness/package.fragment.json",
    ];
    for rel in wired {
        // Make the launch target (the current path, and ../bin/bootstrap of the git hook) and the harness repository's
        // path in the comment into the previous name.
        write(&tree.root, rel, &tree.read(rel).replace("bin/bootstrap", "bin/harness"));
    }
    // The replacement makes the rules for the current path overlap with those for the previous path, so each is made
    // single, as in the previous version's wiring.
    //
    // Subcommands added after v1.2.0 (`sessions`, `terms`, `workers`, `message` and `doc-search`) never had a rule at the previous path, so the previous
    // version's form does not hold one (the same reason as in `to_removes_the_forwarder_at_the_previous_path`).
    let mut data: Value = serde_json::from_str(&tree.read(SETTINGS)).unwrap();
    let mut seen = BTreeSet::new();
    let never_previous = [
        format!("Bash({PREVIOUS_ENTRY} sessions:*)"),
        format!("Bash({PREVIOUS_ENTRY} terms:*)"),
        format!("Bash({PREVIOUS_ENTRY} workers:*)"),
        format!("Bash({PREVIOUS_ENTRY} message:*)"),
        format!("Bash({PREVIOUS_ENTRY} doc-search:*)"),
    ];
    data["permissions"]["allow"].as_array_mut().unwrap().retain(|rule| {
        !never_previous.iter().any(|never| rule.as_str() == Some(never.as_str())) && seen.insert(rule.to_string())
    });
    write(&tree.root, SETTINGS, &serde_json::to_string_pretty(&data).unwrap());
    let record = tree.read(RECORD);
    let previous_record = record.replace(&format!("  \"{ENTRY}\",\n"), &format!("  \"{PREVIOUS_ENTRY}\",\n"));
    assert_ne!(
        previous_record, record,
        "delivered in the record has no line for the current path"
    );
    write(&tree.root, RECORD, &previous_record);
    write(&tree.root, CONF_D, &pin_line("v0.0.0"));
    tree.commit_all();
    for rel in wired {
        assert!(
            !tree.read(rel).contains("bin/bootstrap"),
            "not put back into the form of the previous version: {rel}"
        );
    }
    assert!(
        tree.read(SETTINGS).contains(&format!("Bash({PREVIOUS_ENTRY} sync:*)")),
        "the form of the previous version has no rule for the previous path"
    );

    self_install(&mise, "v0.0.1");
    let done = sync_in(&tree, &mise, &["--to", "v0.0.1"]);
    assert_eq!(done.status.code(), Some(0), "{}{}", stdout(&done), text(&done.stderr));
    assert_eq!(pinned(&tree), "v0.0.1");
    let got: Value = serde_json::from_str(&tree.read(SETTINGS)).unwrap();
    let want: Value = serde_json::from_str(&fresh.read(SETTINGS)).unwrap();
    assert_eq!(
        got["hooks"], want["hooks"],
        "a hook item of the previous path remains, or is duplicated with the item of the current path"
    );
    let rules = |data: &Value| -> BTreeSet<String> {
        data["permissions"]["allow"]
            .as_array()
            .unwrap()
            .iter()
            .map(|rule| rule.as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(
        rules(&got),
        rules(&want),
        "the allow rules differ from those of a newly delivered clone"
    );
    assert!(
        rules(&got).contains(&format!("Bash({ENTRY} sync:*)")),
        "the rule for the current path is not there"
    );
    for rel in wired.iter().skip(1).chain([&ENTRY]) {
        assert_eq!(
            tree.read(rel),
            fresh.read(rel),
            "{rel} differs from a newly delivered clone"
        );
    }
    assert!(
        is_executable(&tree.path(ENTRY)),
        "bootstrap has no executable permission"
    );
    assert_previous_path_gone(&tree);
    // Passing example: after the move there is no difference.
    let done = sync_in(&tree, &mise, &["--check"]);
    assert_eq!(
        done.status.code(),
        Some(0),
        "a difference remains after the move: {}",
        stdout(&done)
    );
}

/// That the files of the previous version's bootstrap path and the rules called by that path no longer remain,
/// that bootstrap is in delivered in the record, and that the previous path is not.
fn assert_previous_path_gone(tree: &Tree) {
    assert!(
        !tree.path(PREVIOUS_ENTRY).exists(),
        "a file of the previous path remains"
    );
    let got: Value = serde_json::from_str(&tree.read(SETTINGS)).unwrap();
    let left: Vec<&str> = got["permissions"]["allow"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .filter(|rule| rule.contains(PREVIOUS_ENTRY))
        .collect();
    assert!(left.is_empty(), "a rule for the previous path remains: {left:?}");
    let record = tree.read(RECORD);
    assert!(
        record.contains(&format!("  \"{ENTRY}\",\n")) && !record.contains(PREVIOUS_ENTRY),
        "delivered in the record lacks bootstrap, or the previous path remains: {record}"
    );
}

#[test]
fn to_removes_the_forwarder_at_the_previous_path() {
    // When sync --to is applied to a clone in the form of v1.1.0 and v1.2.0 (bootstrap and the previous path's
    // forwarding sh side by side, and the allow rules having three kinds: the name, the current path, and the previous
    // path), the forwarding sh disappears, the 12 of the previous path are withdrawn, and the rules the user
    // added remain.
    let Some(mise) = ClosedMise::new("sync-to-forwarder") else {
        eprintln!("no mise, so the set of sync --to that removes the forwarding sh is not run");
        return;
    };
    let fresh = Tree::synced("sync-to-forwarder-fresh");
    let tree = Tree::synced("sync-to-forwarder-tree");
    write(&tree.root, PREVIOUS_ENTRY, FORWARDER);
    fs::set_permissions(tree.path(PREVIOUS_ENTRY), fs::Permissions::from_mode(0o755)).unwrap();
    // The rules for the previous path were held for the same subcommands as the rules called by the current path (the
    // form of the v1.1.0 wiring).
    let mut data: Value = serde_json::from_str(&tree.read(SETTINGS)).unwrap();
    let allow = data["permissions"]["allow"].as_array_mut().unwrap();
    // Subcommands added after v1.2.0 (`sessions`, `terms`, `workers`, `message` and `doc-search`) never had a rule at the previous path, so they are left
    // out: the 12 withdrawn are exactly the ones the v1.1.0 wiring held.
    let previous: Vec<Value> = allow
        .iter()
        .filter_map(Value::as_str)
        .filter_map(|rule| rule.strip_prefix(&format!("Bash({ENTRY} ")))
        .filter(|rest| {
            !["sessions", "terms", "workers", "message", "doc-search"]
                .iter()
                .any(|name| rest.starts_with(name))
        })
        .map(|rest| json!(format!("Bash({PREVIOUS_ENTRY} {rest}")))
        .collect();
    assert_eq!(
        previous.len(),
        12,
        "the number of rules that call by the current path differs from the v1.1.0 wiring"
    );
    allow.push(json!("Bash(mine:*)"));
    allow.extend(previous);
    write(&tree.root, SETTINGS, &serde_json::to_string_pretty(&data).unwrap());
    let record = tree.read(RECORD);
    let with_forwarder = record.replace(
        &format!("  \"{ENTRY}\",\n"),
        &format!("  \"{ENTRY}\",\n  \"{PREVIOUS_ENTRY}\",\n"),
    );
    assert_ne!(
        with_forwarder, record,
        "delivered in the record has no line for the current path"
    );
    write(&tree.root, RECORD, &with_forwarder);
    write(&tree.root, CONF_D, &pin_line("v0.0.0"));
    tree.commit_all();

    self_install(&mise, "v0.0.1");
    let done = sync_in(&tree, &mise, &["--to", "v0.0.1"]);
    assert_eq!(done.status.code(), Some(0), "{}{}", stdout(&done), text(&done.stderr));
    assert_previous_path_gone(&tree);
    // The deleted path is staged too (so that the commit of the automatic update includes the deletion).
    assert!(
        tree.staged().contains(PREVIOUS_ENTRY),
        "the removed forwarding sh is not in the stage: {}",
        stdout(&done)
    );
    let got: Value = serde_json::from_str(&tree.read(SETTINGS)).unwrap();
    let want: Value = serde_json::from_str(&fresh.read(SETTINGS)).unwrap();
    let mut rules = want["permissions"]["allow"].as_array().unwrap().clone();
    rules.push(json!("Bash(mine:*)"));
    assert_eq!(
        got["permissions"]["allow"],
        Value::Array(rules),
        "does not withdraw the rules of the previous path, or broke the user rules or the wiring rules"
    );
    assert_eq!(
        got["hooks"], want["hooks"],
        "the hook wiring differs from a newly delivered clone"
    );
    assert_eq!(
        tree.read(ENTRY),
        fresh.read(ENTRY),
        "bootstrap differs from a newly delivered clone"
    );
    // Passing example: after removal there is no difference.
    let done = sync_in(&tree, &mise, &["--check"]);
    assert_eq!(
        done.status.code(),
        Some(0),
        "a difference remains after removal: {}",
        stdout(&done)
    );
}

#[test]
fn handover_returns_the_exit_code_after_our_output() {
    let Some(mise) = ClosedMise::new("sync-handover") else {
        eprintln!("no mise, so the sync --to set is not run");
        return;
    };
    let tree = Tree::synced("sync-handover-tree");
    write(&tree.root, CONF_D, &pin_line("v0.0.1"));
    let script = mise.scratch.path.join("failing.sh");
    fs::write(&script, "#!/bin/sh\necho \"渡し直した先 $*\"\nexit 3\n").unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    mise.install_exe("v0.0.4", &script);
    let done = sync_in(&tree, &mise, &["--to", "v0.0.4"]);
    // It returns the exit code of the handover target as it is. Its own first stage is printed before the handover
    // target's output.
    assert_eq!(done.status.code(), Some(3));
    assert_eq!(
        stdout(&done),
        format!(
            "バージョンの固定\n  {CONF_D}: v0.0.1 → v0.0.4\n  github:Vaduz/agents-harness@v0.0.4 を mise でインストールしてから、そのバージョンでハーネスのファイルとフックの設定を一致させる\n渡し直した先 sync\n"
        )
    );
    assert_eq!(pinned(&tree), "v0.0.4");
}

#[test]
fn handover_target_that_dies_or_cannot_start_is_a_failure() {
    let Some(mise) = ClosedMise::new("sync-handover-dies") else {
        eprintln!("no mise, so the sync --to set is not run");
        return;
    };
    // Failing example: the handover target is killed by a signal (it has no exit code), so sync --to returns 1, not 0.
    // The pin was written before the handover and stays.
    let tree = Tree::synced("sync-handover-dies-tree");
    write(&tree.root, CONF_D, &pin_line("v0.0.1"));
    let script = mise.scratch.path.join("dies.sh");
    fs::write(&script, "#!/bin/sh\necho \"渡し直した先\"\nkill -9 $$\n").unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    mise.install_exe("v0.0.4", &script);
    let done = sync_in(&tree, &mise, &["--to", "v0.0.4"]);
    assert_eq!(
        done.status.code(),
        Some(1),
        "treated a handover target killed by a signal as a success: {}{}",
        stdout(&done),
        String::from_utf8_lossy(&done.stderr)
    );
    assert_eq!(pinned(&tree), "v0.0.4");
    // Failing example: the executable in the location cannot be started (its interpreter does not exist). sync --to says
    // so and returns 1.
    let tree = Tree::synced("sync-handover-nostart-tree");
    write(&tree.root, CONF_D, &pin_line("v0.0.1"));
    let script = mise.scratch.path.join("nostart.sh");
    fs::write(&script, "#!/nonexistent/interpreter\n").unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    mise.install_exe("v0.0.5", &script);
    let done = sync_in(&tree, &mise, &["--to", "v0.0.5"]);
    let stderr = String::from_utf8_lossy(&done.stderr).to_string();
    assert_eq!(done.status.code(), Some(1), "{}{stderr}", stdout(&done));
    assert!(
        stderr.contains("固定したバージョンの sync を起動できない: "),
        "does not report a handover target that cannot be started: {stderr}"
    );
    assert_eq!(pinned(&tree), "v0.0.5");
}

#[test]
fn to_latest_follows_the_newest_release() {
    let Some(mut mise) = ClosedMise::new("sync-latest") else {
        eprintln!("no mise, so the sync --to latest set is not run");
        return;
    };
    let tree = Tree::synced("sync-latest-tree");
    for version in ["v0.0.1", "v0.0.2", "v0.0.3"] {
        self_install(&mise, version);
    }
    write(&tree.root, CONF_D, &pin_line("v0.0.1"));
    tree.commit_all();
    // mise latest answers with the leading v removed. The pin is written in the form of the tag name (with v). The pair with an answer that has v is v0.0.3 below.
    mise.fake_latest("0.0.2");
    let done = sync_in(&tree, &mise, &["--to"]);
    assert_eq!(
        done.status.code(),
        Some(0),
        "sync --to without a tag does not upgrade to the latest: {}",
        text(&done.stderr)
    );
    assert!(
        stdout(&done).starts_with("最新の Release: v0.0.2\nバージョンの固定\n"),
        "{}",
        stdout(&done)
    );
    assert_eq!(pinned(&tree), "v0.0.2");
    mise.fake_latest("v0.0.3");
    let done = sync_in(&tree, &mise, &["--to", "latest"]);
    assert_eq!(
        done.status.code(),
        Some(0),
        "sync --to latest does not upgrade to the latest: {}",
        text(&done.stderr)
    );
    assert_eq!(pinned(&tree), "v0.0.3");
    tree.commit_all();
    let before = snapshot(&tree.root);
    mise.fake_latest("");
    let done = sync_in(&tree, &mise, &["--to"]);
    assert_eq!(done.status.code(), Some(1));
    assert_eq!(
        text(&done.stderr),
        "最新の Release を確認できない（mise ERROR probe: latest is unknown）。何も書いていない。mise が使えなければ、先に mise を使えるようにする。使えるなら、sync --to <tag> でバージョンを指定する\n"
    );
    assert_eq!(stdout(&done), "");
    assert!(
        snapshot(&tree.root) == before,
        "wrote something although the latest is unknown"
    );
}

#[test]
fn to_writes_the_tag_form() {
    // The way the pin is written is aligned to the same byte string in the tag-name form (with v) for any of `sync --to
    // <tag>`, `sync --to <version without v>`, and `sync --to` (mise latest's answer without v).
    // The pair for init is `version_is_written_in_the_tag_form` in tests/agents_init.rs, and the pair for the automatic
    // update is tests/agents_auto_update.rs.
    let Some(mut mise) = ClosedMise::new("sync-tag-form") else {
        eprintln!("no mise, so the set for the written forms of sync --to is not run");
        return;
    };
    let tree = Tree::synced("sync-tag-form-tree");
    for version in ["v0.0.1", "v0.0.2"] {
        self_install(&mise, version);
    }
    // A pin written without v by the automatic update of the previous version (the form of 1.0.2).
    write(&tree.root, CONF_D, &pin_line("0.0.1"));
    tree.commit_all();
    // Failing example: even for the same version, if the way of writing differs, --check is 1 and it rewrites.
    let done = sync_in(&tree, &mise, &["--to", "v0.0.1", "--check"]);
    assert_eq!(done.status.code(), Some(1), "{}", stdout(&done));
    assert!(
        stdout(&done).starts_with(&format!("バージョンの固定\n  {CONF_D}: 0.0.1 → v0.0.1\n")),
        "{}",
        stdout(&done)
    );
    let done = sync_in(&tree, &mise, &["--to", "v0.0.1"]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    let tagged = tree.read(CONF_D);
    assert_eq!(pinned(&tree), "v0.0.1");
    assert_eq!(tree.staged(), BTreeSet::from([CONF_D.to_string()]), "{}", stdout(&done));
    // Passing example: even if a tag without v is passed, --check on a pin with v has 0 differences, and what is
    // written is the same byte string.
    let done = sync_in(&tree, &mise, &["--to", "0.0.1", "--check"]);
    assert_eq!(done.status.code(), Some(0), "{}", stdout(&done));
    assert!(
        stdout(&done).starts_with(&format!("バージョンの固定\n  {CONF_D}: v0.0.1 → v0.0.1\n")),
        "{}",
        stdout(&done)
    );
    let done = sync_in(&tree, &mise, &["--to", "0.0.1"]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    assert_eq!(
        tree.read(CONF_D),
        tagged,
        "a tag without v wrote bytes different from those with v"
    );
    // Passing example: an update to mise latest's answer without v also writes the same byte string as an update passed
    // a tag with v.
    mise.fake_latest("0.0.2");
    let done = sync_in(&tree, &mise, &["--to"]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    let latest = tree.read(CONF_D);
    write(&tree.root, CONF_D, &tagged);
    let done = sync_in(&tree, &mise, &["--to", "v0.0.2"]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    assert_eq!(
        tree.read(CONF_D),
        latest,
        "the automatic upgrade path and sync --to <tag> write different bytes"
    );
    assert_eq!(pinned(&tree), "v0.0.2");
}

/// The copy of `.github/dependabot.yml` that `template apply` placed (the seed of v2.26.1, which the ledger keeps as the
/// head of the versions of a retired seed).
const OLD_DEPENDABOT: &str = include_str!("fixtures/retired_seeds/dependabot.yml");

// The copies of the seeds that left the units (→ docs/decisions/sync.md#外した-seed-の写しは手を入れていなければ消す).
// Passing examples: a copy that equals a past version is deleted by sync, and the deletion is staged; the delivered workflow
// `harness-checks.yml` is placed beside the repository's own `checks.yml`. Failing examples: an edited copy
// (`dependency-audit.yml`) and the repository's own `checks.yml` are neither rewritten nor deleted, and are listed with the
// managed file in their place; `--check` counts the deletion (exit 1) but not the listed copies.
#[test]
fn retired_seed_copies_are_deleted_only_when_nobody_edited_them() {
    let tree = Tree::synced("sync-retired-seeds");
    let (dependabot, audit, checks) = (
        ".github/dependabot.yml",
        ".github/workflows/dependency-audit.yml",
        ".github/workflows/checks.yml",
    );
    write(&tree.root, dependabot, OLD_DEPENDABOT);
    write(&tree.root, audit, "name: my own audit\n");
    write(&tree.root, checks, "name: my own ci\non: workflow_call\n");
    tree.commit_all();
    assert!(tree.path(".github/workflows/harness-checks.yml").is_file());

    let check = tree.sync(&["--check"]);
    let out = stdout(&check);
    assert_eq!(
        check.status.code(),
        Some(1),
        "treated as no difference although there is a copy to delete: {out}"
    );
    assert!(
        out.contains(&format!(
            "  削除する（前に配布して、このバージョンでは配布しないもの）: 1 件\n    {dependabot}\n"
        )),
        "an unedited copy is not listed for removal: {out}"
    );
    assert!(
        out.contains(
            "前の seed のコピーで、編集してあるか、単位を断ってあるもの（削除しない。要らなければ手動で削除する）: 2 件"
        ),
        "does not report an edited copy: {out}"
    );
    assert!(
        out.contains(&format!("    {audit}\n"))
            && out.contains(&format!(
                "    {checks}（ハーネスが管理するファイル: .github/workflows/harness-checks.yml）\n"
            )),
        "does not add the managed file that replaces it: {out}"
    );

    let done = tree.sync(&[]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    assert!(!tree.path(dependabot).exists(), "does not delete an unedited copy");
    assert_eq!(tree.read(audit), "name: my own audit\n", "rewrote an edited copy");
    assert_eq!(
        tree.read(checks),
        "name: my own ci\non: workflow_call\n",
        "rewrote the repository's own checks.yml"
    );
    assert!(
        tree.staged().contains(dependabot),
        "does not stage the deletion: {:?}",
        tree.staged()
    );
    // Nothing is left to do, and the listed copies do not make the next --check fail.
    let again = tree.sync(&["--check"]);
    assert_eq!(again.status.code(), Some(0), "{}", stdout(&again));
}

// `[github] workflows = false` is how a repository declines the managed CI workflow (→
// docs/decisions/sync.md#管理下の-workflow-は-github-workflows-で断る). Passing example: with the default the workflow is
// placed, and with true written it is the same. Failing example: with false written, a sync deletes the workflow that an
// earlier sync delivered, and does not place it again; turning it back to true places it again.
#[test]
fn the_managed_workflow_is_declined_with_the_github_setting() {
    let tree = Tree::synced("sync-workflow-switch");
    let managed = ".github/workflows/harness-checks.yml";
    assert!(tree.path(managed).is_file(), "not placed by default");
    write(&tree.root, CONFIG, &format!("{JA_CONFIG}[github]\nworkflows = true\n"));
    assert_eq!(tree.sync(&["--check"]).status.code(), Some(0));
    write(&tree.root, CONFIG, &format!("{JA_CONFIG}[github]\nworkflows = false\n"));
    let check = tree.sync(&["--check"]);
    assert_eq!(check.status.code(), Some(1));
    assert!(
        stdout(&check).contains(&format!("    {managed}\n")),
        "{}",
        stdout(&check)
    );
    assert_eq!(tree.sync(&[]).status.code(), Some(0));
    assert!(
        !tree.path(managed).exists(),
        "the workflow remains although it was declined"
    );
    assert_eq!(
        tree.sync(&["--check"]).status.code(),
        Some(0),
        "a clone that declined is treated as having a difference"
    );
    write(&tree.root, CONFIG, &format!("{JA_CONFIG}[github]\nworkflows = true\n"));
    assert_eq!(tree.sync(&[]).status.code(), Some(0));
    assert!(tree.path(managed).is_file(), "not placed although turned back on");
}

/// The copies of `.config/tmuxp.yaml` that `template apply` placed: the seed of v2.25.1 (names four Worker panes) and the seed of v2.26.1 (names none
/// and has a `watch` window), both kept as past versions by the ledger.
const TMUXP_V2_25_1: &str = include_str!("fixtures/retired_seeds/tmuxp-v2.25.1.yaml");
const TMUXP_V2_26_1: &str = include_str!("fixtures/retired_seeds/tmuxp-v2.26.1.yaml");

// The seed `.config/tmuxp.yaml` became a file the harness manages, `.agents/harness/tmuxp.yaml` (→
// docs/decisions/restart.md#tmux-の配置はハーネスの持ち物にする). Passing examples: an untouched copy of either past version (the form that names
// four Worker panes, and the form without any) is deleted by sync with the deletion staged, and the managed layout is placed. Failing examples: a copy of the
// Worker-naming form with one line edited, and a copy with a pane added, are neither rewritten nor deleted; they are listed with the managed
// layout in their place, and `harness start` reads them as the repository's own layout.
#[test]
fn the_seed_tmuxp_copy_is_deleted_only_when_nobody_edited_it() {
    let layout = ".config/tmuxp.yaml";
    let managed = ".agents/harness/tmuxp.yaml";
    let edited_workers = TMUXP_V2_25_1.replace(
        "claude ${AGENT_WORKER_FLAGS}",
        "claude --model mine ${AGENT_WORKER_FLAGS}",
    );
    let added_pane =
        format!("{TMUXP_V2_26_1}\n  - window_name: logs\n    panes:\n      - shell_command: tail -f log/x\n");
    assert_ne!(edited_workers, TMUXP_V2_25_1, "not in an edited form");
    let rows: [(&str, &str, bool); 4] = [
        ("a copy of v2.26.1 (not edited)", TMUXP_V2_26_1, false),
        (
            "a copy of v2.25.1 (names Worker panes; not edited)",
            TMUXP_V2_25_1,
            false,
        ),
        (
            "an edited copy of the form that names Worker panes",
            &edited_workers,
            true,
        ),
        ("a copy with a pane added", &added_pane, true),
    ];
    for (index, (label, body, kept)) in rows.into_iter().enumerate() {
        let tree = Tree::synced(&format!("sync-retired-tmuxp-{index}"));
        assert!(
            tree.path(managed).is_file(),
            "{label}: does not place the managed layout"
        );
        write(&tree.root, layout, body);
        tree.commit_all();
        let done = tree.sync(&[]);
        assert_eq!(done.status.code(), Some(0), "{label}: {}", text(&done.stderr));
        if kept {
            assert_eq!(tree.read(layout), body, "{label}: rewrote an edited copy");
            assert!(
                stdout(&done).contains(&format!("    {layout}（ハーネスが管理するファイル: {managed}）\n")),
                "{label}: does not report it with the managed layout that replaces it: {}",
                stdout(&done)
            );
        } else {
            assert!(!tree.path(layout).exists(), "{label}: does not delete an unedited copy");
            assert!(
                tree.staged().contains(layout),
                "{label}: does not stage the deletion: {:?}",
                tree.staged()
            );
        }
        assert!(tree.path(managed).is_file(), "{label}: the managed layout disappeared");
    }
}

// A repository that declined the unit of a retired seed keeps the file under that path, even when its contents equal a past
// version (→ docs/decisions/sync.md#外した-seed-の写しは手を入れていなければ消す). Failing example: the unit is in `declined` of the
// template record, so the copy is listed and not deleted. Passing example: without it the same copy is deleted.
#[test]
fn a_retired_seed_of_a_declined_unit_is_kept() {
    let tree = Tree::synced("sync-retired-declined");
    let dependabot = ".github/dependabot.yml";
    write(&tree.root, dependabot, OLD_DEPENDABOT);
    write(
        &tree.root,
        ".config/agent-harness-template.toml",
        "declined = [\"github-deps\"]\n",
    );
    tree.commit_all();
    let done = tree.sync(&[]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    assert_eq!(
        tree.read(dependabot),
        OLD_DEPENDABOT,
        "deleted a copy of a declined unit"
    );
    assert!(
        stdout(&done).contains(&format!("    {dependabot}\n")),
        "does not report: {}",
        stdout(&done)
    );
    write(&tree.root, ".config/agent-harness-template.toml", "declined = []\n");
    assert_eq!(tree.sync(&[]).status.code(), Some(0));
    assert!(
        !tree.path(dependabot).exists(),
        "does not delete a copy that is not declined"
    );
}
