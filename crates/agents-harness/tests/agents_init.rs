//! Decision table for `init` (→ docs/decisions/sync.md#mise-に置き場が在るときは-mise-install-を呼ばない). It holds failing and passing examples in pairs (→
//! src/agents_harness/docs/checks.md#判定表は落ちる例と落ちない例を対で持つ).
//!
//! It builds a mise confined to a temporary directory (common's `ClosedMise`) and a git clone, launches the built
//! executable's init, and observes standard output, standard error output, the exit code, and changes to the clone
//! (including inside `.git`). At the location of the version to pin, it places either a symlink to the built executable
//! (`self_install`; delivers in place without handing over) or a fake version that only records the arguments it was
//! called with (`fake_install`; observes what was handed over). The delivered bootstrap is not launched here
//! (bootstrap's behavior is covered by tests/bootstrap.rs and tests/hook_wiring.rs, and the checks that go through
//! bootstrap and the commit cases are in tests/doctor.rs and tests/harness_only.rs).
//! On a machine without mise, each group reports one line and is skipped (→
//! src/agents_harness/docs/languages.md#道具が無いマシンで赤くしない).
//!
//! The child's environment is cleared and rebuilt (the closed mise's environment, plus a setting that keeps the user's
//! git system config from being read). git is not allowed any way of fetching other than file (GIT_ALLOW_PROTOCOL),
//! because the decision tables stay off the network. The seed is the one bundled in the executable, and neither a
//! template checkout nor a URL is passed.
//!
//! The groups and their case counts are as follows. The count per group is verified by counting at the end of each group.
//!
//! - Settings template — the 3 cases (all lines commented, values equal to the defaults, section headings for table
//!   keys) are in tests/lib_config.rs (`template_round_trips_to_defaults`). That init and doctor read the list of
//!   sections from the same single place is settled by `config::template()` and the check both calling
//!   `config::defaults::section_defaults()`; here we check that the template init places equals the answer of
//!   `__config scaffold` (the `__config template` with only the `repository` line of `[language]` enabled) (the 8th
//!   case of the empty clone).
//! - Empty clone 15, handover 1, output order 2, bundled seed 17, and --target default 6.
//!
//! The following are checked in addition: the wording of errors in arguments and the target clone
//! (`usage_and_target_errors`), the first step's "(now <version>)" note and `--dry` for a bootstrap-only difference
//! and a core.hooksPath-only difference (`version_change_and_hooks_path_are_counted`), the exit code when the
//! handed-over sync fails (`failing_handover_makes_init_fail`), and common's `DerivedTree::init` itself
//! (`derived_tree_init_builds_a_committed_tree`), that init stages by itself
//! (`init_stages_what_it_placed_and_nothing_else`), and what init and C21 say in a repository with documents of its own
//! (`init_reports_the_documents_that_do_not_pass_and_changes_no_setting`).

mod common;

use std::collections::BTreeSet;
use std::fs;
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use common::tree::snapshot;
use common::{Bundle, ClosedMise, DerivedTree, bin, git_as, named, run_isolated, text, write};

const PIN: &str = ".agents/harness/harness-pin.toml";
const CONF_D: &str = common::CONF_D;
const TOOL: &str = common::TOOL;
const CONFIG: &str = ".config/agent-harness.toml";
/// Record of the template having been applied.
const RECORD: &str = ".config/agent-harness-template.toml";
const HOOKS_DIR: &str = ".agents/harness/githooks";
/// The version placed in the closed mise as the built executable.
const V1: &str = "v0.0.1";
const V2: &str = "v0.0.2";
/// A version not in the closed mise (cannot be installed).
const MISSING: &str = "v0.0.99";
/// The user name of the commits this table makes through `common::git_as`. That git does not launch git hooks (init points
/// core.hooksPath at the delivered hooks, so a plain commit would have a hook go through bootstrap and try to fetch the
/// pinned version with the user's mise).
const WHO: &str = "init-cases";
/// What the pre-existing clone holds (none of it matches any version of the template). CLAUDE.md is a form that does not
/// satisfy C01.
const EXISTING: &[(&str, &str)] = &[
    ("README.md", "# 前からある README\n"),
    ("AGENTS.md", "# 前からある指示\n"),
    ("CLAUDE.md", "前からある指示を書き足した\n"),
    (".gitignore", "node_modules/\n"),
];

// // --- Parts  ---------------------------------------------------------------------------

/// Per-group checks. They collect the differences between expected and actual and fail at the end together with the
/// counts (they do not stop at the first difference).
struct Checks {
    group: &'static str,
    count: usize,
    failures: Vec<String>,
}

impl Checks {
    fn new(group: &'static str) -> Checks {
        Checks {
            group,
            count: 0,
            failures: Vec::new(),
        }
    }

    fn check(&mut self, ok: bool, failure: String) {
        self.count += 1;
        if !ok {
            self.failures.push(format!("  {failure}"));
        }
    }

    /// The count equals the expected count of the group and there are no differences.
    fn done(self, expected: usize) {
        assert!(
            self.failures.is_empty(),
            "{}: {} mismatches\n{}",
            self.group,
            self.failures.len(),
            self.failures.join("\n")
        );
        assert_eq!(
            self.count, expected,
            "the count of {} differs from the expected one",
            self.group
        );
    }
}

/// The closed mise and the clone built in its temporary directory. It places `V1`, `V2`, and the version now being
/// launched (the bundled template's version) as the built executable.
struct Lab {
    mise: ClosedMise,
    base: PathBuf,
}

impl Lab {
    /// None if mise is absent (the caller reports one line and skips).
    fn new(label: &str) -> Option<Lab> {
        let mut mise = ClosedMise::new(label)?;
        // Resolving the latest Release needs a network, so every group sees the running version as the latest unless it
        // says otherwise (the groups of the latest Release replace this with `fake_latest`).
        mise.fake_latest(&common::running());
        mise.self_install(V1);
        mise.self_install(V2);
        mise.self_install(&common::running());
        let base = mise.scratch.path.clone();
        Some(Lab { mise, base })
    }

    /// A clone with only git init done (`<base>/<name>`).
    fn tree(&self, name: &str) -> PathBuf {
        let root = self.base.join(name);
        fs::create_dir_all(&root).expect("clone");
        git_as(&root, WHO, &["init", "-q", "."]);
        root
    }

    /// The child's environment. If `with_mise` is false, an environment where mise cannot be found (neither on PATH nor
    /// under HOME). `extra` is layered on last.
    fn env(&self, with_mise: bool, extra: &[(String, String)]) -> Vec<(String, String)> {
        let mut env = if with_mise {
            self.mise.env.clone()
        } else {
            vec![
                ("PATH".to_string(), "/usr/bin:/bin".to_string()),
                ("HOME".to_string(), self.base.join("home").display().to_string()),
            ]
        };
        env.push(("GIT_CONFIG_NOSYSTEM".to_string(), "1".to_string()));
        env.push(("GIT_ALLOW_PROTOCOL".to_string(), "file".to_string()));
        env.extend(extra.iter().cloned());
        env
    }

    /// Launches the built executable from `cwd` in the closed mise's environment.
    fn run(&self, cwd: &Path, args: &[&str], extra: &[(String, String)]) -> Output {
        run_env(cwd, &bin(), &self.env(true, extra), args)
    }

    /// Receives standard output and standard error output through one pipe (to see the output order with a destination
    /// that is not a terminal).
    fn run_merged(&self, cwd: &Path, args: &[&str]) -> String {
        let (mut reader, writer) = std::io::pipe().expect("pipe");
        let mut command = Command::new(bin());
        command
            .args(args)
            .current_dir(cwd)
            .stdin(Stdio::null())
            .stdout(writer.try_clone().expect("pipe"))
            .stderr(writer)
            .env_clear()
            .envs(crate::common::profile_env())
            .env(common::MARKER_ENV, "1")
            .env(common::LANG_ENV, common::LANG_JA);
        for (key, value) in self.env(true, &[]) {
            command.env(key, value);
        }
        let mut child = command.spawn().expect("cannot start");
        // Close the writer's end (if the command kept it, reading would never finish).
        drop(command);
        let mut out = String::new();
        reader.read_to_string(&mut out).expect("cannot read");
        child.wait().expect("cannot wait");
        out
    }
}

/// Launches `program` in `cwd` with only the environment passed (standard input is closed).
fn run_env(cwd: &Path, program: &Path, env: &[(String, String)], args: &[&str]) -> Output {
    let mut command = Command::new(program);
    command
        .args(args)
        .current_dir(cwd)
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

/// Writes `files` and commits the whole clone.
fn commit_all(repo: &Path, files: &[(&str, &str)], message: &str) {
    for (rel, body) in files {
        write(repo, rel, body);
    }
    git_as(repo, WHO, &["add", "--all"]);
    git_as(repo, WHO, &["commit", "-q", "--no-verify", "-m", message]);
}

/// The body of conf.d (the answer of the hidden subcommand `__pin`).
struct PinTexts {
    conf_sample: String,
}

impl PinTexts {
    /// The body of conf.d that pins `version`.
    fn conf(&self, version: &str) -> String {
        self.conf_sample.replace("\"v0.0.0\"", &format!("\"{version}\""))
    }
}

fn pin_texts(base: &Path) -> PinTexts {
    let done = run_isolated(base, &["__pin"], &[]);
    let data = common::json_of(&done);
    PinTexts {
        conf_sample: data["conf_text"].as_str().expect("conf_text").to_string(),
    }
}

/// The list of delivered files (the answer of the hidden subcommand `__delivery ledger`). Returns (delivered files,
/// symlinks to create).
fn ledger(base: &Path) -> (Vec<String>, Vec<String>) {
    let data = common::json_of(&run_isolated(base, &["__delivery", "ledger"], &[]));
    let keys = |key: &str| -> Vec<String> { data[key].as_object().expect(key).keys().cloned().collect() };
    (keys("files"), keys("symlinks"))
}

/// The settings template (the answer of the hidden subcommand `__config template`).
fn config_template(base: &Path) -> String {
    let done = run_isolated(base, &["__config", "template"], &[]);
    assert!(done.status.success(), "{}", text(&done.stderr));
    text(&done.stdout)
}

/// The settings template init places (the answer of the hidden subcommand `__config scaffold`; only the `repository`
/// line of `[language]` is enabled). The language is the language of `base`'s settings.
fn config_scaffold(base: &Path) -> String {
    let done = run_isolated(base, &["__config", "scaffold"], &[]);
    assert!(done.status.success(), "{}", text(&done.stderr));
    text(&done.stdout)
}

fn stdout(done: &Output) -> String {
    text(&done.stdout)
}

fn stderr(done: &Output) -> String {
    text(&done.stderr)
}

fn tail(said: &str, count: usize) -> String {
    let chars: Vec<char> = said.chars().collect();
    chars[chars.len().saturating_sub(count)..].iter().collect()
}

/// The key of the version pin file and the sorted content of `delivered`. Empty if absent or unreadable.
fn record(root: &Path) -> (BTreeSet<String>, Vec<String>) {
    let Some(table) = fs::read_to_string(root.join(PIN))
        .ok()
        .and_then(|body| body.parse::<toml::Table>().ok())
    else {
        return (BTreeSet::new(), Vec::new());
    };
    let mut delivered: Vec<String> = table
        .get("delivered")
        .and_then(|value| value.as_array())
        .map_or_default(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        });
    delivered.sort();
    (table.keys().cloned().collect(), delivered)
}

/// The body of the "next steps" item that contains `head` (up to just before the next numbered item).
fn next_step(said: &str, head: &str) -> String {
    let part = said.split_once("次にすること").map_or(said, |(_, rest)| rest);
    let lines: Vec<&str> = part.lines().collect();
    let Some(index) = lines.iter().position(|line| line.contains(head)) else {
        return String::new();
    };
    let mut body = vec![lines[index]];
    for below in &lines[index + 1..] {
        let numbered = below.starts_with("  ") && below[2..].chars().next().is_some_and(|c| c.is_ascii_digit());
        if numbered {
            break;
        }
        body.push(below);
    }
    body.join("\n")
}

/// The path words of the `git add` line (including continuation lines) in an item's body.
fn stage_words(step: &str) -> Vec<String> {
    let Some((_, rest)) = step.split_once("git add --") else {
        return Vec::new();
    };
    rest.replace("\\\n", " ")
        .lines()
        .next()
        .unwrap_or("")
        .split_whitespace()
        .map(str::to_string)
        .collect()
}

/// The lines of `git status --porcelain` that are unstaged changes or untracked.
fn unstaged(tree: &Path) -> Vec<String> {
    text(&git_as(tree, WHO, &["status", "--porcelain"]).stdout)
        .lines()
        .filter(|line| line.get(1..2) != Some(" "))
        .map(str::to_string)
        .collect()
}

/// The paths in the index (`git diff --cached --name-only`), against HEAD (all of them in a clone with no commit).
fn staged(tree: &Path) -> Vec<String> {
    text(&git_as(tree, WHO, &["diff", "--cached", "--name-only"]).stdout)
        .lines()
        .map(str::to_string)
        .collect()
}

fn skip(group: &str) {
    eprintln!("init decision table ({group}): not run because mise is missing (install: https://mise.jdx.dev/)");
}

// // --- Empty clone  -----------------------------------------------------------------------

#[test]
fn empty_tree_is_initialized_and_rechecked() {
    let Some(lab) = Lab::new("init-empty") else {
        return skip("empty clone");
    };
    let mut c = Checks::new("empty clone");
    let (files, links) = ledger(&lab.base);
    let tree = lab.tree("tree");
    let target = tree.display().to_string();
    let before = snapshot(&tree);
    let done = lab.run(
        &tree,
        &["init", "--no-template", "--target", &target, "--version", V1, "--dry"],
        &[],
    );
    let head = format!(
        "harness init（対象: {target}）\n記号: ✓ することは無い・→ 書く・? 選ぶか確認する・✗ 問題\n\n\
         1. 決める — --dry: 書かない\n  ✓ リポジトリの言語: en（既定値。配布する文書・指示文・seed・設定ファイルのコメントの言語）\n  \
         ✓ 固定するバージョン（このリポジトリが使うハーネスのバージョン）: {V1}\n\n2. 設定ファイル（{CONFIG}） — --dry: 書かない\n  → 置く（無いので作る。既定値を全行コメントで示し、\
         [language] の repository の行だけを有効にする）\n\n3. バージョンの固定とインストール — --dry: 書かない\n  \
         → {CONF_D} に書く: {TOOL} = {V1}\n  ✓ インストール: {TOOL}@{V1} はインストール済み\n\n\
         4. ハーネスのファイルとフックの設定（sync と同じ判定） — --dry: 書かない\n"
    );
    c.check(
        done.status.code() == Some(1)
            && stdout(&done).starts_with(&head)
            && stdout(&done).contains(&format!("新しく置く: {} 件", files.len()))
            && stdout(&done).ends_with("\n--dry なので何も書いていない。\n"),
        format!(
            "--dry on an empty clone does not print the list and exit with 1: {:?} {}{}",
            done.status.code(),
            stdout(&done),
            stderr(&done)
        ),
    );
    c.check(
        snapshot(&tree) == before,
        "init --dry wrote to the clone or inside .git".to_string(),
    );
    let done = lab.run(
        &tree,
        &["init", "--no-template", "--target", &target, "--version", V1],
        &[],
    );
    c.check(
        done.status.code() == Some(0) && stderr(&done).is_empty(),
        format!("init failed ({:?}): {}", done.status.code(), stderr(&done)),
    );
    // The version pin is one line in conf.d. The pin file holds only delivered and the language
    // of the delivered documents, language (ja in a clone with no settings written).
    let conf = fs::read_to_string(tree.join(CONF_D)).unwrap_or_default();
    c.check(
        common::pinned_version(&tree) == V1 && conf == pin_texts(&lab.base).conf(V1),
        format!("the pinned version is not in conf.d: {conf}"),
    );
    let (keys, delivered) = record(&tree);
    let body = fs::read_to_string(tree.join(PIN)).unwrap_or_default();
    c.check(
        keys == BTreeSet::from(["delivered".to_string(), "language".to_string()])
            && body.contains("\nlanguage = \"en\"\n"),
        format!("the pin file has a field other than delivered and language = \"en\" (default), or one of them is missing: {keys:?}"),
    );
    let mut wanted: Vec<String> = files.iter().chain(&links).cloned().collect();
    wanted.sort();
    wanted.dedup();
    c.check(
        delivered == wanted,
        "delivered in the pin file differs from what was delivered".to_string(),
    );
    let missing: Vec<&String> = files.iter().filter(|rel| !tree.join(rel).is_file()).collect();
    c.check(
        missing.is_empty(),
        format!(
            "files to deliver are not placed: {:?}",
            &missing[..missing.len().min(3)]
        ),
    );
    c.check(
        fs::read_to_string(tree.join(CONFIG)).ok() == Some(config_scaffold(&lab.base)),
        "the settings template (the same single answer as __config scaffold) is not placed".to_string(),
    );
    // What is read is the clone's settings (`git_as()` is not used because it overrides core.hooksPath so as not to launch
    // hooks).
    let hooks_path = text(&common::git(&tree, &["config", "--get", "core.hooksPath"]).stdout);
    c.check(
        hooks_path.trim() == HOOKS_DIR,
        format!("core.hooksPath does not point to the hooks directory: {hooks_path}"),
    );
    // The executable at the location is the same as the running executable (self), so it does not hand over. conf.d is
    // staged by init itself.
    let steps = stdout(&done)
        .split_once("次にすること")
        .map_or_default(|(_, rest)| rest.to_string());
    c.check(
        !stdout(&done).contains("sync でハーネスのファイルをもう一度置いた")
            && steps.starts_with("\n  1. init が、置いた・書き換えた・消したファイルを git add でステージした（")
            && !steps.contains("git add --")
            && staged(&tree).contains(&CONF_D.to_string())
            && steps.contains("\n  4. ほかの clone では、pull した後に"),
        format!(
            "handed over although it is the same location, or conf.d is not staged: {}",
            tail(&stdout(&done), 600)
        ),
    );
    let done = lab.run(&tree, &["init", "--no-template", "--target", &target, "--dry"], &[]);
    c.check(
        done.status.code() == Some(0)
            && stdout(&done).contains("  ✓ .config/mise/conf.d/agents-harness.toml は変わらない: "),
        format!(
            "a difference remains in --dry of a re-apply: {}",
            tail(&stdout(&done), 300)
        ),
    );
    // Existing settings are not touched.
    write(&tree, CONFIG, "[docs]\nenabled = false\n");
    let done = lab.run(&tree, &["init", "--no-template", "--target", &target], &[]);
    c.check(
        fs::read_to_string(tree.join(CONFIG)).ok().as_deref() == Some("[docs]\nenabled = false\n")
            && stdout(&done).contains("  ✓ 変えない（すでにある）\n"),
        "rewrote existing settings".to_string(),
    );

    // For a version that cannot be installed (not in the offline closed mise), nothing is written. If mise is absent,
    // it prints how to install it and stops.
    let fresh = lab.tree("fresh");
    let target = fresh.display().to_string();
    let before = snapshot(&fresh);
    let done = lab.run(
        &fresh,
        &["init", "--no-template", "--target", &target, "--version", MISSING],
        &[],
    );
    c.check(
        done.status.code() == Some(1)
            && snapshot(&fresh) == before
            && stderr(&done).starts_with(&format!("mise で {TOOL}@{MISSING} をインストールできない: "))
            && stderr(&done).ends_with("（何も書いていない）\n"),
        format!(
            "does not stop on a version that cannot be installed, or wrote something: {:?} {}",
            done.status.code(),
            stderr(&done)
        ),
    );
    // The environment without mise has PATH /usr/bin:/bin and nothing under HOME. It cannot be built on a machine where
    // mise exists at a fixed location.
    let elsewhere = ["/usr/bin/mise", "/bin/mise", "/usr/local/bin/mise"]
        .iter()
        .any(|path| Path::new(path).exists());
    if elsewhere {
        eprintln!(
            "init decision table: mise is in a fixed location, so the check of an environment without mise is only counted"
        );
        c.check(true, String::new());
    } else {
        let done = run_env(
            &fresh,
            &bin(),
            &lab.env(false, &[]),
            &["init", "--no-template", "--target", &target, "--version", V1],
        );
        c.check(
            done.status.code() == Some(1)
                && stderr(&done)
                    == "mise が無い（入れ方: https://mise.jdx.dev/installing-mise.html）。何も書いていない\n"
                && stdout(&done).contains(
                    "  ✗ インストール: mise が無い（入れ方: https://mise.jdx.dev/installing-mise.html）。mise をインストールしてから、もう一度実行する\n",
                )
                && snapshot(&fresh) == before,
            format!(
                "without mise, does not print how to install it and stop without writing anything: {:?} {}",
                done.status.code(),
                stderr(&done)
            ),
        );
    }
    write(
        &fresh,
        common::HARNESS_MARKER,
        "[package]\nname = \"agents-harness\"\nversion = \"0\"\n",
    );
    let done = lab.run(
        &fresh,
        &["init", "--no-template", "--target", &target, "--version", V1],
        &[],
    );
    c.check(
        done.status.code() == Some(2)
            && stderr(&done) == format!("{target} はハーネスを配布する側のリポジトリなので、init は何も書かない\n")
            && !fresh.join(PIN).exists()
            && !fresh.join(CONF_D).exists(),
        format!(
            "applied to the harness repository: {:?} {}",
            done.status.code(),
            stderr(&done)
        ),
    );
    c.done(15);
}

// // --- Handover and output order  --------------------------------------------------

#[test]
fn hands_over_to_a_different_place() {
    // If the executable at the pinned version's location differs from the running executable, hand over to that sync.
    let Some(lab) = Lab::new("init-redeliver") else {
        return skip("handover");
    };
    let mut c = Checks::new("handover");
    let tree = lab.tree("tree");
    let target = tree.display().to_string();
    lab.mise.fake_install("v0.0.9", "");
    let done = lab.run(
        &tree,
        &["init", "--no-template", "--target", &target, "--version", "v0.0.9"],
        &[],
    );
    c.check(
        lab.mise.calls() == vec!["v0.0.9 sync".to_string()]
            && stdout(&done)
                .contains("  ✓ 固定したバージョンの sync でハーネスのファイルをもう一度置いた（終了コード 0）\n")
            && stderr(&done) == "固定したバージョン（0.0.9）の sync で、届けるファイルと配線を合わせる\n"
            && done.status.code() == Some(0),
        format!(
            "not handed over to the sync of the pinned version: {:?} {}",
            lab.mise.calls(),
            stderr(&done)
        ),
    );
    c.done(1);
}

#[test]
fn own_listing_comes_before_the_handed_over_output() {
    // Even when output goes to a pipe, init's and sync --to's first step appear before the handed-over sync's output.
    let Some(lab) = Lab::new("init-order") else {
        return skip("output order");
    };
    let mut c = Checks::new("output order");
    let echo = "渡し直した sync の出力";
    let tree = lab.tree("tree");
    let target = tree.display().to_string();
    for version in ["v0.0.8", "v0.0.9"] {
        lab.mise.fake_install(version, echo);
    }
    let said = lab.run_merged(
        &tree,
        &["init", "--no-template", "--target", &target, "--version", "v0.0.8"],
    );
    let (head, child) = (said.find("harness init（対象"), said.find(echo));
    c.check(
        matches!((head, child), (Some(head), Some(child)) if head < child),
        format!(
            "init: in piped output, step 1 came after the output of the handed-over sync ({head:?}, {child:?}): {said}"
        ),
    );
    // Failing and passing example: inside init, the output of the handed-over sync stands between two lines that say whose
    // lists it prints. The same child run by sync --to has no such line.
    let begin = said.find("--- ここから、固定したバージョン（v0.0.8）の sync の出力");
    let end = said.find("--- 固定したバージョンの sync の出力はここまで ---");
    c.check(
        matches!((begin, said.find(echo), end), (Some(begin), Some(child), Some(end)) if begin < child && child < end),
        format!("init: the output of the handed-over sync is not between its two labels: {said}"),
    );
    let said = lab.run_merged(&tree, &["sync", "--to", "v0.0.9"]);
    c.check(
        said.contains(echo) && !said.contains("の sync の出力"),
        format!("sync --to: prints the labels of init: {said}"),
    );
    let (head, child) = (said.find("バージョンの固定"), said.find(echo));
    c.check(
        matches!((head, child), (Some(head), Some(child)) if head < child),
        format!(
            "sync --to: in piped output, step 1 came after the output of the handed-over sync ({head:?}, {child:?}): {said}"
        ),
    );
    c.done(4);
}

// // --- Bundled template seeds  ---------------------------------

#[test]
fn bundled_seeds_are_applied_in_one_run() {
    let Some(lab) = Lab::new("init-template") else {
        return skip("bundled seeds");
    };
    let mut c = Checks::new("bundled seeds");
    let running = common::running();
    let bundle = Bundle::read();
    let node = bundle.node_files();
    // A pre-existing clone (a git clone with README, AGENTS.md, CLAUDE.md, and .gitignore). There is neither --version
    // nor conf.d, so it pins the version now being launched and applies that bundle. The language is fixed to ja (to
    // compare with the bundled original seeds; the group that applies with the default en is added together with the
    // seed translations).
    let tree = lab.tree("tree");
    let target = tree.display().to_string();
    commit_all(&tree, EXISTING, "前からある clone");
    let before = snapshot(&tree);
    let done = lab.run(&tree, &["init", "--language", "ja", "--target", &target, "--dry"], &[]);
    c.check(
        done.status.code() == Some(1)
            && stdout(&done).contains(&format!("{TOOL} = {running}\n"))
            && stdout(&done)
                .contains("5. seed（最初に 1 回置き、その後はこのリポジトリが編集するファイル） — --dry: 書かない\n"),
        format!(
            "--dry does not print the currently running version and the template apply list and exit with 1: {:?} {}{}",
            done.status.code(),
            tail(&stdout(&done), 400),
            stderr(&done)
        ),
    );
    let after = snapshot(&tree);
    let changed: BTreeSet<&String> = before
        .keys()
        .chain(after.keys())
        .filter(|path| before.get(*path) != after.get(*path))
        .collect();
    c.check(
        after == before,
        format!("--dry wrote to the clone or inside .git: {changed:?}"),
    );
    // Apply. Pre-existing files have no base, so they are skipped (exit code 1), and the other seeds and the record are
    // written.
    let done = lab.run(&tree, &["init", "--language", "ja", "--target", &target], &[]);
    c.check(
        done.status.code() == Some(1) && common::pinned_version(&tree) == running,
        format!(
            "on an existing clone, does not pin the version and report with 1 the files that cannot be applied (exit {:?}): {} {}",
            done.status.code(),
            common::pinned_version(&tree),
            tail(&stderr(&done), 200)
        ),
    );
    c.check(
        EXISTING
            .iter()
            .all(|(rel, body)| fs::read_to_string(tree.join(rel)).ok().as_deref() == Some(*body)),
        "rewrote existing files (ones not taken from the template)".to_string(),
    );
    c.check(
        fs::read(tree.join(CONFIG)).ok().as_ref() == Some(&bundle.files[CONFIG])
            && fs::read(tree.join("LICENSE")).ok().as_ref() == Some(&bundle.files["LICENSE"])
            && tree.join(RECORD).is_file(),
        "the init template is not replaced by the bundled settings, or the seeds or the record are not placed"
            .to_string(),
    );
    let guide = next_step(&stdout(&done), "適用できなかったファイルを直す");
    c.check(
        ["agents-md", "gitignore"].iter().all(|name| guide.contains(name))
            && !guide.contains("readme")
            && guide.contains("harness template apply --decline <単位>")
            && guide.contains("harness template apply --overwrite <単位>"),
        format!(
            "does not print how to fix the files that could not be applied: {}",
            if guide.is_empty() {
                tail(&stdout(&done), 600)
            } else {
                guide.clone()
            }
        ),
    );
    let stage = next_step(&stdout(&done), "git add でステージした");
    let words = staged(&tree);
    // The init part and the template apply part are staged together by init (the line is not left to the user).
    c.check(
        [PIN, CONFIG, RECORD, "LICENSE"]
            .iter()
            .all(|rel| words.contains(&rel.to_string()))
            && !EXISTING.iter().any(|(rel, _)| words.contains(&rel.to_string()))
            && !stage.contains("git add --"),
        format!(
            "what init staged lacks the init or template apply part, or includes something not applied, or a git add line remains: {stage} {words:?}"
        ),
    );
    // After init stages, the only difference left in the clone is under tmp/ (the location where the bundled current version
    // was extracted).
    let left: Vec<String> = unstaged(&tree)
        .into_iter()
        .filter(|line| !line[3..].starts_with("tmp/"))
        .collect();
    c.check(
        left.is_empty(),
        format!(
            "a difference remains even after init staged: {:?}",
            &left[..left.len().min(4)]
        ),
    );
    git_as(&tree, WHO, &["commit", "-q", "--no-verify", "-m", "当てた"]);
    // If the files whose unit cannot be applied are declined, the re-apply --dry has 0 differences. Until they are
    // declined it is 1 (something that cannot be applied remains).
    let done = lab.run(&tree, &["init", "--language", "ja", "--target", &target, "--dry"], &[]);
    c.check(
        done.status.code() == Some(1),
        format!(
            "--dry on a clone where files that cannot be applied remain is not 1: {}",
            tail(&stdout(&done), 300)
        ),
    );
    let done = lab.run(
        &tree,
        &["template", "apply", "--decline", "agents-md", "--decline", "gitignore"],
        &[],
    );
    c.check(
        done.status.code() == Some(0),
        format!(
            "cannot decline the unit: {:?} {}{}",
            done.status.code(),
            stdout(&done),
            stderr(&done)
        ),
    );
    git_as(&tree, WHO, &["add", "--", RECORD]);
    git_as(&tree, WHO, &["commit", "-q", "--no-verify", "-m", "断った"]);
    let done = lab.run(&tree, &["init", "--language", "ja", "--target", &target, "--dry"], &[]);
    c.check(
        done.status.code() == Some(0),
        format!(
            "a difference remains in --dry after declining: {}",
            tail(&stdout(&done), 400)
        ),
    );

    // Empty clone. init's template settings are replaced by the bundled ones, all other seeds of the conditional nodes
    // are placed, and nothing is left to tidy.
    let empty = lab.tree("empty");
    let target = empty.display().to_string();
    let done = lab.run(&empty, &["init", "--language", "ja", "--target", &target], &[]);
    let wrong: Vec<&String> = bundle
        .files
        .iter()
        .filter(|(rel, body)| {
            let have = fs::read(empty.join(rel)).ok();
            if node.contains(rel) {
                have.is_some()
            } else if rel.as_str() == "README.md" {
                // The README gets the name of the project (here the name of the directory, as the clone has no remote).
                have.as_deref() != Some(named(body, &empty.file_name().unwrap().to_string_lossy()).as_slice())
            } else {
                have.as_ref() != Some(*body)
            }
        })
        .map(|(rel, _)| rel)
        .collect();
    c.check(
        done.status.code() == Some(0) && wrong.is_empty() && empty.join(PIN).is_file(),
        format!(
            "on an empty clone the seeds are not placed with the bundled content (exit {:?}): {wrong:?} {}",
            done.status.code(),
            tail(&stderr(&done), 200)
        ),
    );
    c.check(
        !stdout(&done).contains("適用できなかったファイルを直す"),
        "on an empty clone, the guidance for fixing files appeared".to_string(),
    );
    let stage = next_step(&stdout(&done), "git add でステージした");
    let words = staged(&empty);
    c.check(
        ["CLAUDE.md", CONFIG, PIN, RECORD]
            .iter()
            .all(|rel| words.contains(&rel.to_string())),
        format!(
            "what was staged on an empty clone lacks the placed seeds, the version pin file or the record: {stage} {words:?}"
        ),
    );

    // How the version is decided. If the version to pin differs from the version now being launched, the seed is not
    // applied here, and the command that applies it with the pinned version is printed.
    let other = lab.tree("versions");
    let target = other.display().to_string();
    let done = lab.run(
        &other,
        &["init", "--language", "ja", "--target", &target, "--version", V2],
        &[],
    );
    c.check(
        done.status.code() == Some(0)
            && common::pinned_version(&other) == V2
            && !other.join("AGENTS.md").exists()
            && !other.join(RECORD).exists()
            && stdout(&done).contains(&format!(
                "  ? 固定するバージョン（{V2}）が実行中のバージョン（{running}）と違うので、ここでは適用しない"
            ))
            && next_step(&stdout(&done), "固定したバージョンの seed")
                .contains(".agents/harness/bin/bootstrap template apply"),
        format!(
            "when pinning a different version, applied the seeds, or gave no guidance to apply them with the pinned version: {:?} {}",
            done.status.code(),
            tail(&stdout(&done), 800)
        ),
    );
    // Failing example: the removed --template stops with 2, writing nothing, whether or not it has a value.
    let refused = lab.tree("refused");
    let target = refused.display().to_string();
    let before = snapshot(&refused);
    for args in [
        vec!["init", "--target", target.as_str(), "--template", "/somewhere", "--dry"],
        vec!["init", "--target", target.as_str(), "--template"],
    ] {
        let done = lab.run(&refused, &args, &[]);
        c.check(
            done.status.code() == Some(2)
                && stderr(&done).starts_with("--template は無くした（テンプレートのファイルは")
                && stdout(&done).is_empty()
                && snapshot(&refused) == before,
            format!(
                "--template does not stop with 2 without writing anything: {args:?} {:?} {}",
                done.status.code(),
                stderr(&done)
            ),
        );
    }
    c.done(17);
}

// // --- The default of --target, and not fetching the template  ---

#[test]
fn target_default_and_no_fetching() {
    let Some(lab) = Lab::new("init-defaults") else {
        return skip("default of --target");
    };
    let mut c = Checks::new("default of --target");
    let running = common::running();
    let tree = lab.tree("tree");
    let sub = tree.join("sub/dir");
    fs::create_dir_all(&sub).unwrap();
    let before = snapshot(&tree);
    let done = lab.run(&sub, &["init", "--dry"], &[]);
    c.check(
        done.status.code() == Some(1)
            && stdout(&done).starts_with(&format!("harness init（対象: {}）\n", tree.display()))
            && stdout(&done).contains(&format!("{TOOL} = {running}"))
            && stdout(&done).contains("5. seed（最初に 1 回置き、その後はこのリポジトリが編集するファイル） — --dry: 書かない\n"),
        format!(
            "--dry without arguments does not print, for the clone of cwd, the currently running version and the list of bundled seeds: {:?} {}{}",
            done.status.code(),
            stdout(&done),
            tail(&stderr(&done), 200)
        ),
    );
    c.check(
        snapshot(&tree) == before,
        "--dry without arguments wrote to the clone".to_string(),
    );
    // --no-template does not print the list of seeds.
    let done = lab.run(&sub, &["init", "--no-template", "--version", V1, "--dry"], &[]);
    c.check(
        done.status.code() == Some(1)
            && stdout(&done).contains(&format!("{TOOL} = {V1}"))
            && !stdout(&done).contains("template apply"),
        format!(
            "--no-template printed the seed list, or does not print the list: {:?} {}",
            done.status.code(),
            stdout(&done)
        ),
    );
    // Apply. In an environment where git is allowed no way of fetching other than file, it applies without fetching the
    // template.
    let done = lab.run(&sub, &["init"], &[]);
    c.check(
        done.status.code() == Some(0)
            && common::pinned_version(&tree) == running
            && tree.join("AGENTS.md").is_file()
            && !stderr(&done).contains("clone"),
        format!(
            "init without arguments does not apply the currently running version and the seeds to the top level of the clone of cwd: {:?} {}",
            done.status.code(),
            tail(&stderr(&done), 200)
        ),
    );
    // It is not applied to a subdirectory, and the next steps add a note that the commands are to be typed at the clone
    // root.
    c.check(
        !sub.join(CONF_D).exists()
            && !sub.join("AGENTS.md").exists()
            && stdout(&done).contains(&format!("\n6. 次にすること（{} で実行する）\n", tree.display())),
        format!(
            "init without arguments applied to a subdirectory, or does not name the clone root: {}",
            tail(&stdout(&done), 600)
        ),
    );
    let outside = lab.base.join("outside");
    fs::create_dir_all(&outside).unwrap();
    let done = lab.run(&outside, &["init", "--dry"], &[]);
    c.check(
        done.status.code() == Some(1)
            && stderr(&done)
                == "今のディレクトリが git の clone の中でない。git init か git clone をしたディレクトリで実行するか、--target で clone を指定する\n",
        format!(
            "does not stop when --target is omitted outside a git clone: {:?} {}",
            done.status.code(),
            stderr(&done)
        ),
    );
    c.done(6);
}

// // --- Other checks  ------------------------------------------

#[test]
fn usage_and_target_errors() {
    // Errors in the arguments stop with 2 and errors in the target clone stop with 1, writing nothing, and print the error text.
    let Some(lab) = Lab::new("init-usage") else {
        return skip("arguments and target clone");
    };
    let tree = lab.tree("tree");
    let sub = tree.join("sub");
    fs::create_dir_all(&sub).unwrap();
    let before = snapshot(&tree);
    let usage = "使い方: init [--target <clone>] [--language <ja|en>] [--no-template] [--version <tag>] [--dry]";
    let missing = lab.base.join("no-such-tree").display().to_string();
    let sub_text = sub.display().to_string();
    for (args, want, code) in [
        (
            vec!["init", "--bogus"],
            format!("知らない引数: --bogus（{usage}）\n"),
            2,
        ),
        (
            vec!["init", "--dry", "--version"],
            format!("知らない引数: --version（{usage}）\n"),
            2,
        ),
        (
            vec!["init", "--no-template", "--target", &missing],
            format!("対象の clone が無い: {missing}\n"),
            1,
        ),
        (
            vec!["init", "--no-template", "--target", &sub_text, "--version", V1],
            format!("{sub_text} は clone の最上位のディレクトリでない。init は clone の最上位だけを対象にする\n"),
            1,
        ),
    ] {
        let done = lab.run(&tree, &args, &[]);
        assert_eq!(
            (done.status.code(), stderr(&done), stdout(&done)),
            (Some(code), want, String::new()),
            "{args:?}"
        );
    }
    assert!(snapshot(&tree) == before, "wrote something with wrong arguments");
    // Passing example: a relative --target is resolved from the cwd, and at the top level the list is printed.
    let done = lab.run(
        &sub,
        &["init", "--no-template", "--target", "..", "--version", V1, "--dry"],
        &[],
    );
    assert_eq!(done.status.code(), Some(1), "{}", stderr(&done));
    assert!(
        stdout(&done).starts_with(&format!("harness init（対象: {}）\n", tree.display())),
        "{}",
        stdout(&done)
    );
}

#[test]
fn prerelease_version_is_refused() {
    // Failing example: a prerelease version cannot be used for pinning (the location of mise's install and the way
    // conf.d is resolved disagree). With --version, with --dry, with a version resolved from the
    // current pin, and even when the location exists, it ends with 1, printing the reason and writing nothing, and does
    // not hand over to the version at the location.
    let Some(lab) = Lab::new("init-prerelease") else {
        return skip("prerelease version");
    };
    lab.mise.fake_install("v1.0.0-rc.1", "");
    let tree = lab.tree("tree");
    let refusal = "v1.0.0-rc.1 は prerelease のバージョンで、固定に使えない（mise は install の置き場と conf.d の値を別の名前に結び付け、届けた bootstrap が harness を起動できない）（何も書いていない）\n";
    let mut cases = vec![
        vec!["init", "--no-template", "--version", "v1.0.0-rc.1"],
        vec!["init", "--no-template", "--version", "v1.0.0-rc.1", "--dry"],
    ];
    for round in 0..2 {
        if round == 1 {
            // In a clone whose current pin is a prerelease (the form the previous version wrote), it refuses even
            // without --version.
            write(
                &tree,
                CONF_D,
                "[tools]\n\"github:Vaduz/agents-harness\" = \"v1.0.0-rc.1\"\n",
            );
            cases = vec![vec!["init", "--no-template"]];
        }
        let before = snapshot(&tree);
        for args in &cases {
            let done = lab.run(&tree, args, &[]);
            assert_eq!(
                (done.status.code(), stderr(&done), stdout(&done)),
                (Some(1), refusal.to_string(), String::new()),
                "{args:?}"
            );
        }
        assert!(snapshot(&tree) == before, "wrote something with a prerelease version");
    }
    assert!(
        lab.mise.calls().is_empty(),
        "handed over to the location of a prerelease version: {:?}",
        lab.mise.calls()
    );
    // Passing example: a non-prerelease version goes through and prints the list (--dry is 1 because there are
    // differences).
    let done = lab.run(
        &lab.tree("plain"),
        &["init", "--no-template", "--version", V1, "--dry"],
        &[],
    );
    assert_eq!(done.status.code(), Some(1), "{}", stderr(&done));
    assert!(stdout(&done).starts_with("harness init（対象: "), "{}", stdout(&done));
}

#[test]
fn version_change_and_hooks_path_are_counted() {
    // The first step's "(now <version>)" note, and --dry of a clone where only core.hooksPath has come off. Unlike
    // sync --check, init's --check also counts re-pointing core.hooksPath as a difference.
    let Some(lab) = Lab::new("init-recheck") else {
        return skip("rewriting the pin and core.hooksPath");
    };
    let tree = lab.tree("tree");
    let done = lab.run(&tree, &["init", "--no-template", "--version", V1], &[]);
    assert_eq!(done.status.code(), Some(0), "{}", stderr(&done));
    // Passing example: --dry for the same version has 0 differences and does not add the current version.
    let done = lab.run(&tree, &["init", "--no-template", "--version", V1, "--dry"], &[]);
    assert_eq!(done.status.code(), Some(0), "{}", stdout(&done));
    assert!(
        stdout(&done).contains(&format!("  ✓ {CONF_D} は変わらない: {TOOL} = {V1}\n")),
        "{}",
        stdout(&done)
    );
    // Failing example: a different version prints "write" with the current version attached and returns 1.
    let done = lab.run(&tree, &["init", "--no-template", "--version", V2, "--dry"], &[]);
    assert_eq!(done.status.code(), Some(1), "{}", stdout(&done));
    assert!(
        stdout(&done).contains(&format!("  → {CONF_D} に書く: {TOOL} = {V2}（現在は {V1}）\n")),
        "{}",
        stdout(&done)
    );
    // Failing example: even if there is no difference between the delivered files and the pin, a difference in the seed
    // makes --dry 1 (the 0 when there is no difference is checked in the bundled seed group). The seed is applied in
    // a clone that pins the version now being launched.
    let running = common::running();
    let seeded = lab.tree("seeded");
    let done = lab.run(&seeded, &["init", "--no-template", "--version", &running], &[]);
    assert_eq!(done.status.code(), Some(0), "{}", stderr(&done));
    let done = lab.run(&seeded, &["init", "--dry"], &[]);
    assert_eq!(done.status.code(), Some(1), "{}", stdout(&done));
    assert!(
        stdout(&done).contains(&format!("  ✓ {CONF_D} は変わらない: "))
            && stdout(&done).contains(&format!("→ 置き換える（init が置いた設定ファイルのまま）: {CONFIG}\n")),
        "{}",
        stdout(&done)
    );
    // A template whose leading comment is in English (`__config template` for a clone whose settings language is en;
    // what init writes after the default language changed to en) is also replaced as a template that init placed. If
    // even one line has been edited, it is not replaced.
    let en_base = lab.tree("en-config");
    write(&en_base, CONFIG, "[language]\nrepository = \"en\"\n");
    let en_scaffold = config_template(&en_base);
    assert!(
        en_scaffold.starts_with("# Repository-specific values of the shared agent configuration."),
        "{en_scaffold}"
    );
    for (body, replaced) in [
        (en_scaffold.clone(), true),
        (en_scaffold.replacen("# max_items = 0", "max_items = 5", 1), false),
    ] {
        write(&seeded, CONFIG, &body);
        let done = lab.run(&seeded, &["init", "--dry"], &[]);
        assert_eq!(
            stdout(&done).contains(&format!("→ 置き換える（init が置いた設定ファイルのまま）: {CONFIG}\n")),
            replaced,
            "{}",
            stdout(&done)
        );
    }
    // Failing example: a clone where only core.hooksPath has come off. init's --check is 1, and sync --check is 0.
    common::git(&tree, &["config", "--unset", "core.hooksPath"]);
    let done = lab.run(&tree, &["init", "--no-template", "--dry"], &[]);
    assert_eq!(done.status.code(), Some(1), "{}", stdout(&done));
    assert!(
        stdout(&done).contains(&format!(
            "  → git のフックのディレクトリ: この clone の core.hooksPath を {HOOKS_DIR} にする\n"
        )),
        "{}",
        stdout(&done)
    );
    assert_eq!(lab.run(&tree, &["sync", "--check"], &[]).status.code(), Some(0));
}

#[test]
fn language_is_decided_for_the_target_tree() {
    // The repository's language is decided in the order --language > the target clone's settings >
    // the default, and the same language is passed to the settings template, the delivered files, and the seeds. It is
    // not decided by the cwd clone's settings.
    let Some(lab) = Lab::new("init-language") else {
        return skip("language of the repository");
    };
    // Passing example: with --language ja (a non-default language), the language line of the template, the leading
    // comment, and the language of the delivered documents (language in the pin file) become ja.
    let tree = lab.tree("ja");
    let target = tree.display().to_string();
    let done = lab.run(
        &tree,
        &[
            "init",
            "--no-template",
            "--language",
            "ja",
            "--target",
            &target,
            "--version",
            V1,
        ],
        &[],
    );
    assert_eq!(done.status.code(), Some(0), "{}{}", stdout(&done), stderr(&done));
    assert!(
        stdout(&done).contains("  ✓ リポジトリの言語: ja（--language の指定。"),
        "{}",
        stdout(&done)
    );
    let config = fs::read_to_string(tree.join(CONFIG)).unwrap_or_default();
    assert!(config.contains("\n[language]\nrepository = \"ja\"\n"), "{config}");
    assert!(
        config.starts_with("# エージェント共有設定の固有値。"),
        "the header comment is not rendered in the decided language: {config}"
    );
    let pin_body = fs::read_to_string(tree.join(PIN)).unwrap_or_default();
    assert!(pin_body.contains("\nlanguage = \"ja\"\n"), "{pin_body}");
    // The leading comments of the pin file and conf.d are also rendered in the decided language.
    assert!(
        pin_body.starts_with("# ハーネスが前に届けた一覧（delivered）と、届けた文書の言語（language）。"),
        "the header comment of the pin file is not rendered in the decided language: {pin_body}"
    );
    let conf = fs::read_to_string(tree.join(CONF_D)).unwrap_or_default();
    assert_eq!(
        conf,
        format!(
            "# agents-harness のバージョンの固定。書くのは agents-harness の init と sync --to \
             だけ（guard が止める）。\n\
             # 道具の名前は package が固定で持ち、ここからはバージョン（tag）だけを読む。\n\
             [tools]\n\"{TOOL}\" = \"{V1}\"\n"
        ),
        "the header comment of conf.d is not rendered in the decided language"
    );

    // Passing example: even when running from a clone (the cwd) whose settings are ja with --target on another empty
    // clone, the target clone is installed with the default (en since v2.0.0).
    let fresh = lab.tree("fresh");
    let fresh_text = fresh.display().to_string();
    let done = lab.run(
        &tree,
        &["init", "--no-template", "--target", &fresh_text, "--version", V1],
        &[],
    );
    assert_eq!(done.status.code(), Some(0), "{}{}", stdout(&done), stderr(&done));
    assert!(
        stdout(&done).contains("  ✓ リポジトリの言語: en（既定値。"),
        "{}",
        stdout(&done)
    );
    let config = fs::read_to_string(fresh.join(CONFIG)).unwrap_or_default();
    assert!(config.contains("\n[language]\nrepository = \"en\"\n"), "{config}");
    let pin_body = fs::read_to_string(fresh.join(PIN)).unwrap_or_default();
    assert!(pin_body.contains("\nlanguage = \"en\"\n"), "{pin_body}");
    // The leading comments are also rendered in the target clone's language (en), not in the cwd clone's settings (ja).
    assert!(
        pin_body.starts_with("# The list of files the harness delivered last time (delivered) and the language of the"),
        "the header comment of the pin file is not rendered in the language of the target clone: {pin_body}"
    );
    let conf = fs::read_to_string(fresh.join(CONF_D)).unwrap_or_default();
    assert_eq!(
        conf,
        format!(
            "# Version pin of agents-harness. Only agents-harness's init and sync --to write \
             this file (the guard stops other writes).\n\
             # The package holds the tool name; only the version (tag) is read from here.\n\
             [tools]\n\"{TOOL}\" = \"{V1}\"\n"
        ),
        "the header comment of conf.d is not rendered in the language of the target clone"
    );

    // Passing example: for existing settings, the language is reported as decided from the settings.
    let done = lab.run(
        &fresh,
        &["init", "--no-template", "--target", &fresh_text, "--dry"],
        &[],
    );
    assert!(
        stdout(&done).contains("  ✓ リポジトリの言語: en（対象の clone の設定ファイルから。"),
        "{}",
        stdout(&done)
    );
    // Failing example: a --language different from the existing settings' language stops, writing nothing (existing
    // settings are not rewritten, so this avoids only the delivered documents ending up in a different language).
    let before = snapshot(&fresh);
    let done = lab.run(
        &fresh,
        &[
            "init",
            "--no-template",
            "--language",
            "ja",
            "--target",
            &fresh_text,
            "--version",
            V1,
        ],
        &[],
    );
    assert_eq!(done.status.code(), Some(1), "{}", stdout(&done));
    assert!(
        stderr(&done).starts_with(&format!("--language の ja が、{CONFIG} の言語（en）と違う。")),
        "{}",
        stderr(&done)
    );
    assert!(
        snapshot(&fresh) == before,
        "wrote something despite the language mismatch"
    );
    // Failing example: a value that is not a language is a usage error.
    let done = lab.run(&fresh, &["init", "--language", "fr"], &[]);
    assert_eq!(done.status.code(), Some(2));
    assert!(
        stderr(&done).starts_with("--language の値 fr は使えない。ja か en を指定する（使い方: init "),
        "{}",
        stderr(&done)
    );
}

/// The lines of doctor's `--json` (item id → line).
fn doctor_rows(lab: &Lab, tree: &Path) -> Vec<serde_json::Value> {
    let done = lab.run(tree, &["doctor", "--json"], &[]);
    serde_json::from_slice::<Vec<serde_json::Value>>(&done.stdout)
        .unwrap_or_else(|err| panic!("cannot read doctor --json ({err}): {}{}", stdout(&done), stderr(&done)))
}

/// The ids of items that have a fail field.
fn failing(rows: &[serde_json::Value]) -> Vec<String> {
    rows.iter()
        .filter(|row| {
            ["configured", "installed", "invocation"]
                .iter()
                .any(|cell| row[cell] == "fail")
        })
        .map(|row| row["id"].as_str().unwrap_or("").to_string())
        .collect()
}

/// C33's evidence `seedOtherLanguage` (seeds left at a version in another language).
fn seed_other_language(rows: &[serde_json::Value]) -> Vec<String> {
    let row = rows.iter().find(|row| row["id"] == "C33").expect("the C33 row");
    row["evidence"]["seedOtherLanguage"].as_array().map_or_default(|items| {
        items
            .iter()
            .filter_map(|item| item.as_str().map(str::to_string))
            .collect()
    })
}

/// The result ("pass", "fail", ...) of a condition of C33, or None when the row has no such condition.
fn c33_condition(rows: &[serde_json::Value], id: &str) -> Option<String> {
    let row = rows.iter().find(|row| row["id"] == "C33").expect("the C33 row");
    row["conditions"]
        .as_array()?
        .iter()
        .find(|condition| condition["id"] == id)
        .map(|condition| condition["result"].as_str().unwrap_or("null").to_string())
}

/// The CI workflow is a file the harness manages (in the language of the settings), and the seeds that left the units (the
/// dependency audit, the dependabot settings, and the old `checks.yml`) are not placed. `sync --check` sees the managed file
/// and finds no difference.
fn assert_managed_workflow(lab: &Lab, tree: &Path, lang: &str) {
    let managed = fs::read_to_string(tree.join(".github/workflows/harness-checks.yml")).unwrap_or_default();
    let (said, other) = if lang == "ja" {
        (
            "ハーネスが管理する CI の workflow",
            "The CI workflow that the harness manages",
        )
    } else {
        (
            "The CI workflow that the harness manages",
            "ハーネスが管理する CI の workflow",
        )
    };
    assert!(
        managed.contains(said) && !managed.contains(other),
        "{lang}: the language of the managed workflow differs"
    );
    for gone in [
        ".github/dependabot.yml",
        ".github/workflows/dependency-audit.yml",
        ".github/workflows/checks.yml",
    ] {
        assert!(!tree.join(gone).exists(), "{lang}: placed the removed seed {gone}");
    }
    let check = lab.run(tree, &["sync", "--check"], &[]);
    assert_eq!(
        check.status.code(),
        Some(0),
        "{lang}: sync --check right after init shows a difference: {}{}",
        stdout(&check),
        stderr(&check)
    );
}

/// One language of the test below: `init` in an empty clone, the document checks and `doctor` pass. The tree is left as `<base>/<lang>`.
fn seeded_tree_passes(lab: &Lab, running: &str, lang: &str, head: &str) {
    let tree = lab.tree(lang);
    let done = lab.run(&tree, &["init", "--language", lang, "--version", running], &[]);
    assert_eq!(
        done.status.code(),
        Some(0),
        "{lang}: {}{}",
        stdout(&done),
        stderr(&done)
    );
    // Right after init, before any commit: everything init placed is staged by init itself, so the items that need git to track
    // the files (T01 and T02 for the settings, C01 and C02 for AGENTS.md and the symlinks) do not fail.
    assert_eq!(
        unstaged(&tree),
        Vec::<String>::new(),
        "{lang}: something is left unstaged after init"
    );
    let rows = doctor_rows(lab, &tree);
    let tracking: Vec<String> = failing(&rows)
        .into_iter()
        .filter(|id| ["T01", "T02", "C01", "C02"].contains(&id.as_str()))
        .collect();
    assert_eq!(
        tracking,
        Vec::<String>::new(),
        "{lang}: a tracking item fails in doctor right after init"
    );
    commit_all(&tree, &[], "init");
    assert_managed_workflow(lab, &tree, lang);
    let agents = fs::read_to_string(tree.join("AGENTS.md")).unwrap_or_default();
    assert!(
        agents.starts_with(head),
        "{lang}: AGENTS.md is not the seed of that language: {agents}"
    );
    let config = fs::read_to_string(tree.join(CONFIG)).unwrap_or_default();
    assert!(
        config.contains(&format!("\n[language]\nrepository = \"{lang}\"\n")),
        "{lang}: the language line of the settings seed differs"
    );
    for check in ["docs", "markup", "terms", "claims"] {
        let done = lab.run(&tree, &[check], &[]);
        assert_eq!(
            done.status.code(),
            Some(0),
            "{lang}: {check} fails: {}{}",
            stdout(&done),
            stderr(&done)
        );
    }
    let rows = doctor_rows(lab, &tree);
    assert_eq!(failing(&rows), Vec::<String>::new(), "{lang}: doctor has a fail");
    assert_eq!(seed_other_language(&rows), Vec::<String>::new(), "{lang}");
    // The conditions that only a clone with the records has (the template record and the record of the pinned files) are
    // there and hold: the seeds are at the version in the configured language, and so are the delivered documents.
    assert_eq!(c33_condition(&rows, "seed.language").as_deref(), Some("pass"), "{lang}");
    assert_eq!(
        c33_condition(&rows, "delivered.language").as_deref(),
        Some("pass"),
        "{lang}"
    );
}

#[test]
fn seeded_trees_pass_the_document_checks_in_each_language() {
    // Build empty clones by applying the bundled seeds per language, and in those clones run the
    // real document checks (existence of references, notation, periodic review) and doctor. It checks that the seed's
    // table of contents and the README's links reach the headings of the documents delivered in that language.
    let Some(lab) = Lab::new("init-seeded-languages") else {
        return skip("seeds per language");
    };
    let running = common::running();
    // The two languages are independent trees, so they are built and checked at the same time.
    std::thread::scope(|scope| {
        for (lang, head) in [("ja", "# <プロジェクト名>\n"), ("en", "# (Project name)\n")] {
            let (lab, running) = (&lab, &running);
            scope.spawn(move || seeded_tree_passes(lab, running, lang, head));
        }
    });

    // Change the language (en → ja). If the settings' language line is rewritten and sync is run, the delivered
    // documents become ja, but the seeds stay en. doctor's C33 counts the seeds left at a version in another language
    // and fails.
    let tree = lab.base.join("en");
    let config = fs::read_to_string(tree.join(CONFIG)).unwrap();
    write(
        &tree,
        CONFIG,
        &config.replace("\nrepository = \"en\"\n", "\nrepository = \"ja\"\n"),
    );
    let done = lab.run(&tree, &["sync"], &[]);
    assert_eq!(done.status.code(), Some(0), "{}{}", stdout(&done), stderr(&done));
    commit_all(&tree, &[], "switch");
    let rows = doctor_rows(&lab, &tree);
    let before = seed_other_language(&rows);
    assert!(
        before.contains(&"AGENTS.md".to_string()) && before.contains(&CONFIG.to_string()),
        "{before:?}"
    );
    assert!(failing(&rows).contains(&"C33".to_string()), "{:?}", failing(&rows));
    assert_eq!(c33_condition(&rows, "seed.language").as_deref(), Some("fail"));
    assert_eq!(c33_condition(&rows, "delivered.language").as_deref(), Some("pass"));
    // template apply: seeds that have not been edited are replaced by the current ja version, and the edited settings
    // (the language line was rewritten) are printed without being written, as the previously applied version is in
    // another language (exit code 1).
    let done = lab.run(&tree, &["template", "apply"], &[]);
    assert_eq!(done.status.code(), Some(1), "{}{}", stdout(&done), stderr(&done));
    assert!(
        stdout(&done).contains("前に適用したバージョンが別の言語（en）で、編集してある"),
        "{}",
        stdout(&done)
    );
    let agents = fs::read_to_string(tree.join("AGENTS.md")).unwrap_or_default();
    assert!(agents.starts_with("# <プロジェクト名>\n"), "{agents}");
    commit_all(&tree, &[], "seeds in ja");
    let rows = doctor_rows(&lab, &tree);
    assert_eq!(seed_other_language(&rows), [CONFIG.to_string()]);
    // If it is recorded as arranged by hand, the seeds left at a version in another language disappear.
    let done = lab.run(&tree, &["template", "apply", "--resolved", CONFIG], &[]);
    assert_eq!(done.status.code(), Some(0), "{}{}", stdout(&done), stderr(&done));
    commit_all(&tree, &[], "resolved");
    let rows = doctor_rows(&lab, &tree);
    assert_eq!(seed_other_language(&rows), Vec::<String>::new());
    let done = lab.run(&tree, &["docs"], &[]);
    assert_eq!(done.status.code(), Some(0), "{}{}", stdout(&done), stderr(&done));
}

#[test]
fn version_is_written_in_the_tag_form() {
    // The pin's written form is made the same byte sequence in the tag's name form (with v), regardless of whether
    // `--version` has a v and of the current pin's written form. The pair of sync --to and the
    // automatic update is `to_writes_the_tag_form` in tests/agents_sync.rs and tests/agents_auto_update.rs.
    let Some(lab) = Lab::new("init-tag-form") else {
        return skip("written form of the pin");
    };
    let texts = pin_texts(&lab.base);
    let tree = lab.tree("tree");
    // Failing example: even if a version without v is passed, it is written with v (the same byte sequence as
    // `--version v0.0.1`).
    let done = lab.run(&tree, &["init", "--no-template", "--version", "0.0.1"], &[]);
    assert_eq!(done.status.code(), Some(0), "{}", stderr(&done));
    assert_eq!(
        fs::read_to_string(tree.join(CONF_D)).unwrap(),
        texts.conf(V1),
        "--version without v wrote bytes different from those with v"
    );
    assert!(
        stdout(&done).contains(&format!("  ✓ {CONF_D} に {V1} を書いた\n")),
        "{}",
        stdout(&done)
    );
    // Passing example: --dry with a version without v passed to a pin with v has 0 differences.
    let done = lab.run(&tree, &["init", "--no-template", "--version", "0.0.1", "--dry"], &[]);
    assert_eq!(done.status.code(), Some(0), "{}", stdout(&done));
    assert!(
        stdout(&done).contains(&format!("  ✓ {CONF_D} は変わらない: {TOOL} = {V1}\n")),
        "{}",
        stdout(&done)
    );
    // Failing example: if the current pin has no v (the form the automatic update wrote), even the same version is
    // "write", --dry is 1, and init rewrites it.
    fs::write(tree.join(CONF_D), texts.conf("0.0.1")).unwrap();
    let done = lab.run(&tree, &["init", "--no-template", "--dry"], &[]);
    assert_eq!(done.status.code(), Some(1), "{}", stdout(&done));
    assert!(
        stdout(&done).contains(&format!("  → {CONF_D} に書く: {TOOL} = {V1}（現在は 0.0.1）\n")),
        "{}",
        stdout(&done)
    );
    let done = lab.run(&tree, &["init", "--no-template"], &[]);
    assert_eq!(done.status.code(), Some(0), "{}", stderr(&done));
    assert_eq!(fs::read_to_string(tree.join(CONF_D)).unwrap(), texts.conf(V1));
}

#[test]
fn failing_handover_makes_init_fail() {
    // It reports the exit code of the handed-over sync, and if it is not 0, init also ends with 1 (what was written
    // stays). The pair for the 0 case is `hands_over_to_a_different_place`.
    let Some(lab) = Lab::new("init-handover-code") else {
        return skip("exit code of running it again");
    };
    let tree = lab.tree("tree");
    let script = lab.base.join("failing.sh");
    fs::write(&script, "#!/bin/sh\necho \"渡し直した先 $*\"\nexit 3\n").unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    lab.mise.install_exe("v0.0.4", &script);
    let done = lab.run(&tree, &["init", "--no-template", "--version", "v0.0.4"], &[]);
    assert_eq!(done.status.code(), Some(1), "{}", stderr(&done));
    assert!(
        stdout(&done).contains("渡し直した先 sync\n")
            && stdout(&done)
                .contains("  ✗ 固定したバージョンの sync でハーネスのファイルをもう一度置いた（終了コード 3）\n"),
        "{}",
        stdout(&done)
    );
    assert_eq!(common::pinned_version(&tree), "v0.0.4");
}

#[test]
fn a_seed_write_that_stops_says_what_to_do_and_keeps_the_rest() {
    // `docs` is a file, so the seeds under `docs/` cannot be written. init ends with 1, keeps what it wrote (the
    // delivered files and the seeds placed before), writes no record, and says what to type again. The pair is
    // `bundled_seeds_are_applied_in_one_run`, where every seed is written and the record is made.
    let Some(lab) = Lab::new("init-seed-stopped") else {
        return skip("a seed write stops");
    };
    let tree = lab.tree("tree");
    fs::write(tree.join("docs"), "ファイル\n").unwrap();
    let target = tree.display().to_string();
    let done = lab.run(&tree, &["init", "--language", "ja", "--target", &target], &[]);
    let err = stderr(&done);
    assert_eq!(done.status.code(), Some(1), "{}{}", tail(&stdout(&done), 300), err);
    assert!(
        err.contains("docs/harness を書けない")
            && err.contains("書いたファイルは戻していない")
            && err.contains("harness template apply をもう一度実行する"),
        "{err}"
    );
    assert!(tree.join("AGENTS.md").is_file() && tree.join(".agents/harness/harness-pin.toml").is_file());
    assert!(!tree.join(RECORD).exists(), "wrote the record although it stopped");
}

// // --- common's DerivedTree::init  --------------------------------------------------------------

#[test]
fn derived_tree_init_builds_a_committed_tree() {
    let Some(mise) = ClosedMise::new("init-derived") else {
        return skip("DerivedTree::init");
    };
    let tree = DerivedTree::init(&mise, V1, &[("README.md", "# 派生の clone\n")], true);
    let placed = mise.place(V1).join("harness");
    // Passing example: the pin, record, and seed are in place, the committed clone has no difference, and sync --check
    // of the executable at the location is 0.
    assert_eq!(common::pinned_version(&tree.root), V1);
    assert!(tree.root.join(PIN).is_file() && tree.root.join(CONFIG).is_file());
    assert_eq!(
        fs::read_to_string(tree.root.join("README.md")).unwrap(),
        "# 派生の clone\n"
    );
    assert!(unstaged(&tree.root).is_empty(), "{:?}", unstaged(&tree.root));
    assert_eq!(
        text(&git_as(&tree.root, WHO, &["status", "--porcelain"]).stdout),
        "",
        "a difference remains in the committed clone"
    );
    let done = tree.run(Some(&placed), &["sync", "--check"]);
    assert_eq!(done.status.code(), Some(0), "{}{}", stdout(&done), stderr(&done));
    // Failing example: rewriting one delivered file makes sync --check of the executable at the location 1.
    let (files, _) = ledger(&mise.scratch.path);
    let edited = &files[0];
    write(&tree.root, edited, "書き換えた\n");
    let done = tree.run(Some(&placed), &["sync", "--check"]);
    assert_eq!(done.status.code(), Some(1), "{edited}: {}", stdout(&done));

    // Without commit, what init placed and the seeds remain staged (init stages them itself), and the file that was there before
    // init stays untracked.
    let Some(other) = ClosedMise::new("init-derived-open") else {
        return;
    };
    other.self_install(V2);
    let open = DerivedTree::init(&other, V2, &[("notes/probe.txt", "x\n")], false);
    let left = unstaged(&open.root);
    assert!(
        left.iter().any(|line| line.contains("notes/")) && !left.iter().any(|line| line.contains(".agents/")),
        "{left:?}"
    );
    assert!(staged(&open.root).iter().any(|rel| rel.starts_with(".agents/")));
    // The self_install location was delivered as the built binary itself without handing over (it is not a copy).
    assert!(
        fs::symlink_metadata(other.place(V2).join("harness"))
            .unwrap()
            .file_type()
            .is_symlink()
    );
}

#[test]
fn init_stages_what_it_placed_and_nothing_else() {
    // Staging is done by init itself, with the paths named (never `-A`), and never commits.
    let Some(lab) = Lab::new("init-stages") else {
        return skip("what init stages");
    };
    // Passing example: a staged change that init did not make stays as it was, an edit that is not staged stays unstaged, and
    // nothing is committed.
    let tree = lab.tree("others");
    commit_all(&tree, &[("other.txt", "other\n"), ("keep.txt", "keep\n")], "前から");
    let head = text(&git_as(&tree, WHO, &["rev-parse", "HEAD"]).stdout);
    write(&tree, "notes/staged.txt", "init の外でステージした\n");
    git_as(&tree, WHO, &["add", "--", "notes/staged.txt"]);
    write(&tree, "keep.txt", "keep を編集した\n");
    let before = staged(&tree);
    let done = lab.run(&tree, &["init", "--language", "ja"], &[]);
    let after = staged(&tree);
    assert_eq!(done.status.code(), Some(0), "{}{}", stdout(&done), stderr(&done));
    assert_eq!(before, ["notes/staged.txt"], "precondition");
    assert!(after.contains(&"notes/staged.txt".to_string()), "{after:?}");
    // The number init reports counts only the files under the paths it staged, not the staged change from outside init.
    let said = stdout(&done);
    let reported = said
        .split_once("git add でステージした（")
        .and_then(|(_, rest)| rest.split_once(" 個"))
        .and_then(|(count, _)| count.parse::<usize>().ok());
    assert_eq!(reported, Some(after.len() - before.len()), "{}", tail(&said, 600));
    assert!(
        after.contains(&CONF_D.to_string()) && after.contains(&PIN.to_string()),
        "{after:?}"
    );
    assert!(
        !after.contains(&"keep.txt".to_string()) && !after.contains(&"other.txt".to_string()),
        "init staged changes it did not touch: {after:?}"
    );
    assert_eq!(unstaged(&tree), [" M keep.txt".to_string()], "an unstaged edit changed");
    assert_eq!(
        text(&git_as(&tree, WHO, &["rev-parse", "HEAD"]).stdout),
        head,
        "init committed"
    );

    // Failing example: `--dry` does not touch the index (the bytes are the same), and lists the paths that a run would stage.
    let dry = lab.tree("dry");
    commit_all(&dry, &[("other.txt", "other\n")], "前から");
    write(&dry, "notes/staged.txt", "x\n");
    git_as(&dry, WHO, &["add", "--", "notes/staged.txt"]);
    let index_before = fs::read(dry.join(".git/index")).expect("index");
    let done = lab.run(&dry, &["init", "--language", "ja", "--dry"], &[]);
    assert_eq!(done.status.code(), Some(1), "{}{}", stdout(&done), stderr(&done));
    assert_eq!(
        fs::read(dry.join(".git/index")).expect("index"),
        index_before,
        "--dry changed the index"
    );
    assert_eq!(staged(&dry), ["notes/staged.txt"]);
    let listed = stdout(&done)
        .split_once("書くときは、init が次のパスを git add でステージする")
        .map_or_default(|(_, rest)| rest.to_string());
    assert!(
        listed.contains(&format!("\n  {CONF_D}\n"))
            && listed.contains(&format!("\n  {PIN}\n"))
            && listed.contains("\n  AGENTS.md\n"),
        "--dry does not list the paths it would stage: {}",
        tail(&stdout(&done), 600)
    );
    assert!(
        !listed.contains("notes/staged.txt"),
        "--dry listed paths outside init: {listed}"
    );

    // Failing example: when `git add` fails (the index is locked), the exit code is what the other stages decide (0 here), nothing
    // is staged, and the next steps hand the combined `git add` line to the user. Passing example: after the lock is gone, the line
    // stages what init placed.
    let locked = lab.tree("locked");
    fs::write(locked.join(".git/index.lock"), "").expect("lock");
    let done = lab.run(&locked, &["init", "--language", "ja"], &[]);
    assert_eq!(done.status.code(), Some(0), "{}{}", stdout(&done), stderr(&done));
    let said = stdout(&done);
    assert!(said.contains("init の git add が失敗した（"), "{}", tail(&said, 800));
    assert!(!said.contains("git add でステージした"), "{}", tail(&said, 800));
    let step = next_step(&said, "init の git add が失敗した");
    assert!(stage_words(&step).contains(&CONF_D.to_string()), "{step}");
    assert!(
        !locked.join(".git/index").exists(),
        "an index was created under the lock"
    );
    fs::remove_file(locked.join(".git/index.lock")).expect("unlock");
    let line = stage_words(&step);
    let mut args = vec!["add", "--"];
    args.extend(line.iter().map(String::as_str));
    git_as(&locked, WHO, &args);
    assert!(staged(&locked).contains(&CONF_D.to_string()));
    assert_eq!(unstaged(&locked), Vec::<String>::new());
}

#[test]
fn init_reports_the_documents_that_do_not_pass_and_changes_no_setting() {
    let Some(lab) = Lab::new("init-documents") else {
        return skip("what init says about the documents");
    };
    let placed_line = "- [このリポジトリのディレクトリ](./docs/directories.md#このリポジトリのディレクトリ)";
    let head = "このリポジトリの文書に指摘がある";
    // Passing example: a new repository passes both checks, and there is no item about the documents.
    let new = lab.tree("new");
    let done = lab.run(&new, &["init", "--language", "ja"], &[]);
    assert_eq!(done.status.code(), Some(0), "{}{}", stdout(&done), stderr(&done));
    assert!(!stdout(&done).contains(head), "{}", tail(&stdout(&done), 1500));

    // Failing example: a repository with its own table of contents and document. The item has the counts, the way out of
    // each kind, and the lines for the headings of the seed init placed; no setting is switched off.
    let own = lab.tree("own");
    commit_all(
        &own,
        &[
            ("AGENTS.md", "# 前からある指示\n"),
            ("docs/guide.md", "# 手引き\n\n**大事**\n"),
        ],
        "前から",
    );
    let done = lab.run(&own, &["init", "--language", "ja"], &[]);
    let said = stdout(&done);
    for part in [
        head,
        "目次に無い見出し 3",
        "harness markup 1 件（1 ファイル）",
        "harness config set docs.require_index_coverage false",
        "\"docs/guide.md\" = \"<理由>\"",
        "harness config set docs.enabled false",
        placed_line,
    ] {
        assert!(said.contains(part), "{part}: {}", tail(&said, 2500));
    }
    assert!(!said.contains("require_anchor"), "{}", tail(&said, 2500));
    let settings = fs::read_to_string(own.join(CONFIG)).expect("settings");
    assert!(
        !settings.lines().any(|line| line.starts_with("require_index_coverage")),
        "init switched a check off"
    );

    // The table of contents is declined later and the map stays: C21 still names the lines that link it.
    git_as(&own, WHO, &["commit", "-q", "--no-verify", "-m", "init"]);
    let declined = lab.run(&own, &["template", "apply", "--decline", "agents-md"], &[]);
    assert!(
        own.join("docs/directories.md").is_file(),
        "{}{}",
        stdout(&declined),
        stderr(&declined)
    );
    let doctor = stdout(&lab.run(&own, &["doctor"], &[]));
    assert!(doctor.contains(placed_line), "{doctor}");
    assert!(doctor.contains("docs.require_index_coverage false"), "{doctor}");
}

// // --- --dry, the staged display, and the choices for files with no base  ---------------------

/// `text` without the ANSI color sequences and the carriage returns a terminal adds.
fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\u{1b}' {
            for next in chars.by_ref() {
                if next.is_ascii_alphabetic() {
                    break;
                }
            }
        } else if ch != '\r' {
            out.push(ch);
        }
    }
    out
}

/// Runs init on a pseudo-terminal (`script`), so that standard input is a terminal, and types `answers` into it. None if
/// `script` is absent. Returns the exit code and the output without the terminal's marks.
fn run_on_terminal(lab: &Lab, cwd: &Path, args: &[&str], answers: &str) -> Option<(Option<i32>, String)> {
    use std::io::Write;
    let script = Path::new("/usr/bin/script");
    if !script.is_file() {
        return None;
    }
    let mut line = bin().display().to_string();
    for arg in args {
        line = format!("{line} '{arg}'");
    }
    let mut command = Command::new(script);
    command
        .args(["-qec", &line, "/dev/null"])
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env_clear()
        .envs(crate::common::profile_env())
        .env(common::MARKER_ENV, "1")
        .env(common::LANG_ENV, common::LANG_JA);
    for (key, value) in lab.env(true, &[]) {
        command.env(key, value);
    }
    let mut child = command.spawn().expect("cannot start script");
    // The input is kept open until the output ends (an end of input would reach the program as the end of the terminal).
    let mut input = child.stdin.take().expect("stdin");
    input.write_all(answers.as_bytes()).expect("cannot type the answers");
    let mut said = String::new();
    child
        .stdout
        .take()
        .expect("stdout")
        .read_to_string(&mut said)
        .expect("cannot read");
    drop(input);
    let status = child.wait().expect("cannot wait");
    Some((status.code(), plain(&said)))
}

#[test]
fn check_is_renamed_to_dry_and_dry_shows_every_stage_without_writing() {
    let Some(lab) = Lab::new("init-dry") else {
        return skip("--dry");
    };
    let tree = lab.tree("tree");
    commit_all(&tree, EXISTING, "前からある clone");
    let before = snapshot(&tree);
    // Failing example: --check is a usage error that names --dry, writes nothing and prints nothing to standard output.
    let done = lab.run(&tree, &["init", "--language", "ja", "--check"], &[]);
    assert_eq!(done.status.code(), Some(2));
    assert!(
        stderr(&done).starts_with("--check は --dry に改名した"),
        "{}",
        stderr(&done)
    );
    assert!(stdout(&done).is_empty() && snapshot(&tree) == before);
    // Passing example: --dry prints the six stages' headings (five before writing), each marked as writing nothing, with the
    // marks as plain characters and no color (the output is not a terminal), and writes nothing.
    let done = lab.run(&tree, &["init", "--language", "ja", "--dry"], &[]);
    let said = stdout(&done);
    assert_eq!(done.status.code(), Some(1), "{said}{}", stderr(&done));
    for heading in [
        "1. 決める — --dry: 書かない\n",
        "2. 設定ファイル（.config/agent-harness.toml） — --dry: 書かない\n",
        "3. バージョンの固定とインストール — --dry: 書かない\n",
        "4. ハーネスのファイルとフックの設定（sync と同じ判定） — --dry: 書かない\n",
        "5. seed（最初に 1 回置き、その後はこのリポジトリが編集するファイル） — --dry: 書かない\n",
    ] {
        assert!(said.contains(heading), "{heading:?} is missing: {said}");
    }
    assert!(!said.contains('\u{1b}'), "added color although it is not a terminal");
    assert!(
        said.contains("  ✓ リポジトリの言語: ja")
            && said.contains("  → 新しく置く: ")
            && said.contains("      ? AGENTS.md: 基点が無い")
            && said.contains("  ✓ readme: 対象外（適用する条件に合わない: リポジトリのルートに README.md がある）"),
        "{said}"
    );
    assert!(
        said.contains("--dry なしでターミナルから実行すると、ここで「上書き / マージ / スキップ」を選ぶ"),
        "{said}"
    );
    assert!(said.ends_with("\n--dry なので何も書いていない。\n"));
    assert!(snapshot(&tree) == before, "--dry wrote");
}

#[test]
fn without_a_terminal_files_with_no_base_are_skipped_without_asking() {
    let Some(lab) = Lab::new("init-no-terminal") else {
        return skip("skip when not a terminal");
    };
    let tree = lab.tree("tree");
    commit_all(&tree, EXISTING, "前からある clone");
    // Failing example: standard input is not a terminal, so init does not wait for an answer: it skips every file with no
    // base, says so (with ✗ and the place of the bundled version), keeps the files as they are, and makes no `.orig`.
    let done = lab.run(&tree, &["init", "--language", "ja"], &[]);
    let said = stdout(&done);
    assert_eq!(done.status.code(), Some(1), "{said}{}", stderr(&done));
    for rel in ["AGENTS.md", "CLAUDE.md", ".gitignore"] {
        assert!(
            said.contains(&format!("      ✗ {rel}: 基点が無い"))
                && said.contains("ターミナルでないので聞かずにスキップし"),
            "{rel}: {said}"
        );
        assert!(!tree.join(format!("{rel}.orig")).exists(), "created {rel}.orig");
    }
    // The README that was there before is not a file with no base: the readme unit leaves a clone that has a README alone.
    assert_eq!(
        fs::read_to_string(tree.join("README.md")).unwrap(),
        "# 前からある README\n"
    );
    assert!(
        !said.contains("✗ README.md") && !tree.join("README.md.orig").exists(),
        "{said}"
    );
    assert!(!said.contains("選ぶ [o/m/s]"), "asked although it is not a terminal");
}

#[test]
fn on_a_terminal_each_file_with_no_base_is_overwritten_merged_or_skipped_as_chosen() {
    let Some(lab) = Lab::new("init-terminal") else {
        return skip("choosing at a terminal");
    };
    let tree = lab.tree("tree");
    commit_all(&tree, EXISTING, "前からある clone");
    // The files are asked in the order of the units: AGENTS.md, CLAUDE.md, .gitignore (README.md is not asked, because
    // the readme unit leaves a clone that has a README alone). An answer that is not understood ("x") is asked again.
    let Some((code, said)) = run_on_terminal(&lab, &tree, &["init", "--language", "ja"], "o\nm\nx\nm\n") else {
        eprintln!("init decision table (choosing at a terminal): not run because script is missing");
        return;
    };
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains("o・m・s のどれかを入力する"), "{said}");
    // Passing examples: "overwrite" keeps the original next to the file and writes the bundled version; "merge" of a file
    // whose lines are all in the bundle keeps the original and writes the bundled lines around it.
    assert_eq!(
        fs::read_to_string(tree.join("AGENTS.md.orig")).unwrap(),
        "# 前からある指示\n"
    );
    assert_ne!(
        fs::read_to_string(tree.join("AGENTS.md")).unwrap(),
        "# 前からある指示\n"
    );
    assert_eq!(
        fs::read_to_string(tree.join(".gitignore.orig")).unwrap(),
        "node_modules/\n"
    );
    let merged = fs::read_to_string(tree.join(".gitignore")).unwrap();
    assert!(
        merged.contains("node_modules/\n") && merged.contains("log/*") && merged.contains("*.orig"),
        "{merged}"
    );
    assert!(
        said.contains("AGENTS.md: 同梱のバージョンで上書きした。元のファイルは AGENTS.md.orig に残した"),
        "{said}"
    );
    assert!(
        said.contains(".gitignore: マージして適用した。元のファイルは .gitignore.orig に残した"),
        "{said}"
    );
    // Failing examples: a merge whose additions are in the same place conflicts (the file is not changed and has no
    // `.orig`), and "skip" changes nothing.
    assert_eq!(
        fs::read_to_string(tree.join("CLAUDE.md")).unwrap(),
        "前からある指示を書き足した\n"
    );
    assert!(!tree.join("CLAUDE.md.orig").exists() && !tree.join("README.md.orig").exists());
    assert!(said.contains("✗ CLAUDE.md: 衝突"), "{said}");
    assert_eq!(
        fs::read_to_string(tree.join("README.md")).unwrap(),
        "# 前からある README\n"
    );
    // The next steps name the kept files, and init does not stage them.
    let steps = said
        .split_once("6. 次にすること")
        .map_or_default(|(_, rest)| rest.to_string());
    assert!(
        steps.contains("\n     AGENTS.md.orig\n     .gitignore.orig\n"),
        "{steps}"
    );
    assert!(!staged(&tree).iter().any(|rel| rel.ends_with(".orig")), "{steps}");
}

#[test]
fn on_a_terminal_the_end_of_input_skips_the_rest_and_an_existing_orig_is_never_overwritten() {
    let Some(lab) = Lab::new("init-terminal-eof") else {
        return skip("when the terminal input runs out");
    };
    let tree = lab.tree("tree");
    commit_all(&tree, EXISTING, "前からある clone");
    write(&tree, "AGENTS.md.orig", "前の写し\n");
    // Failing example: with an `.orig` already there, the copy gets a dated name and the earlier one is untouched. The
    // answers end with Ctrl-D (the end of the terminal's input), so the files after the first are skipped.
    let Some((_, said)) = run_on_terminal(&lab, &tree, &["init", "--language", "ja"], "o\n\u{4}") else {
        eprintln!("init decision table (when the terminal input runs out): not run because script is missing");
        return;
    };
    assert_eq!(fs::read_to_string(tree.join("AGENTS.md.orig")).unwrap(), "前の写し\n");
    let dated: Vec<String> = fs::read_dir(&tree)
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().to_string())
        .filter(|name| name.starts_with("AGENTS.md.") && name.ends_with(".orig") && name != "AGENTS.md.orig")
        .collect();
    assert_eq!(dated.len(), 1, "{dated:?}: {said}");
    assert_eq!(fs::read_to_string(tree.join(&dated[0])).unwrap(), "# 前からある指示\n");
}
