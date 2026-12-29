//! The decision table of the launcher (`start`) and checks of how it launches.
//! Failing and passing examples are kept in pairs
//! (→ src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ).
//!
//! How the layout is read, the numbers of Workers, clones to which the role prompt has not been delivered, and the
//! pairs of keys of Codex flags are covered by the crate's unit tests. Here, with a temporary clone (the Organizer's
//! clone and a Worker's clone with a different number), the following are checked: the output of `--check`; that
//! `--help` does not create a clone; that it stops without launching tmux for a clone that has no role prompt; and the
//! replacement by tmuxp (the arguments, the working directory, and the values passed to the layout).
//! The real tmuxp is not launched (PATH either has a fake tmuxp, or is given only directories without tmuxp).

mod common;
#[path = "start/old_pin.rs"]
mod old_pin;
#[path = "start/unanswered.rs"]
mod unanswered;
#[path = "start/web.rs"]
mod web;
#[path = "start/wiring.rs"]
mod wiring;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use common::{Scratch, bin, fake_bin, git, text, write};

const LAYOUT: &str = "session_name: ${AGENT_REPO_NAME}
start_directory: ${AGENT_REPO_ROOT}

windows:
  - window_name: organizer
    panes:
      # 役割文はペインごとに読み込ませる。
      - shell_command: AGENT_ROLE=organizer claude ${AGENT_ORGANIZER_FLAGS} --append-system-prompt \"$(cat .agents/harness/prompts/organizer.md)\"
  - window_name: workers
    panes:
      - start_directory: ${AGENT_REPO_ROOT}2
        shell_command: AGENT_ROLE=worker claude ${AGENT_WORKER_FLAGS} --append-system-prompt \"$(cat .agents/harness/prompts/worker.md)\"
      - start_directory: ${AGENT_REPO_ROOT}3
        shell_command: codex update && AGENT_ROLE=worker codex ${AGENT_CODEX_WORKER_FLAGS} -c developer_instructions=\"$(cat .agents/harness/prompts/worker.md)\"
  - window_name: watch
    panes:
      - shell_command: harness watch
";

const LAUNCH: &str = "[launch]
organizer_flags = \"--model o --name ${AGENT_REPO_NAME}-organizer\"
worker_flags = \"--model w\"
codex_organizer_flags = \"\"
codex_worker_flags = \"-s read-only\"
";

/// The Organizer's clone (`<scratch>/repo`, with the role prompt, layout and settings committed). If `worker2` is Some,
/// the Worker's clone `repo2` is also created (if true, the role prompt is placed). `repo3` is not created (the
/// launcher prepares it from origin).
fn fixture(scratch: &Scratch, worker2: Option<bool>) -> PathBuf {
    fixture_with(scratch, worker2, LAUNCH)
}

/// `fixture` with the settings file given (the `[launch]` that the clone commits).
fn fixture_with(scratch: &Scratch, worker2: Option<bool>, launch: &str) -> PathBuf {
    let root = scratch.path.join("repo");
    write(
        &root,
        ".agents/harness/prompts/organizer.md",
        "organizer の役割プロンプト\n",
    );
    write(&root, ".agents/harness/prompts/worker.md", "worker の役割プロンプト\n");
    write(&root, ".config/tmuxp.yaml", LAYOUT);
    write(&root, ".config/agent-harness.toml", launch);
    git(&root, &["init", "-q", "."]);
    git(&root, &["add", "-f", "--", "."]);
    git(
        &root,
        &[
            "-c",
            "user.name=probe",
            "-c",
            "user.email=probe@example.invalid",
            "commit",
            "-q",
            "-m",
            "init",
        ],
    );
    if let Some(role) = worker2 {
        let worker = scratch.path.join("repo2");
        fs::create_dir_all(worker.join(".agents/harness/prompts")).unwrap();
        if role {
            write(
                &worker,
                ".agents/harness/prompts/worker.md",
                "worker の役割プロンプト\n",
            );
        }
    }
    root
}

/// Launches start in a temporary clone. PATH is `path`, and HOME is a temporary directory. The user's git settings are
/// not read.
fn run(scratch: &Scratch, root: &Path, args: &[&str], path: &str) -> Output {
    run_env(scratch, root, args, path, &[])
}

/// `run` with `extra` added to the environment.
fn run_env(scratch: &Scratch, root: &Path, args: &[&str], path: &str, extra: &[(&str, String)]) -> Output {
    Command::new(bin())
        .arg("start")
        .args(args)
        .current_dir(root)
        .stdin(Stdio::null())
        .env_clear()
        .envs(crate::common::profile_env())
        .env(common::LANG_ENV, common::LANG_JA)
        .env("PATH", path)
        .env("HOME", &scratch.path)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        // The default tmux socket is looked up under this directory, so the result does not depend on the tmux servers of the machine.
        .env("TMUX_TMPDIR", &scratch.path)
        .envs(extra.iter().map(|(key, value)| (*key, value)))
        .output()
        .expect("start")
}

/// A PATH that has the directory of a fake tmuxp first (it records the arguments, the working directory and the values
/// passed to the layout, and exits with 0).
fn fake_tmuxp(scratch: &Scratch) -> (String, PathBuf) {
    let dir = scratch.path.join("fakebin");
    let record = scratch.path.join("tmuxp-called");
    fake_bin(
        &dir,
        "tmuxp",
        &format!(
            "{{ printf '%s\\n' \"$PWD\" \"$*\"; env | grep '^AGENT_' | sort; }} > '{}'",
            record.display()
        ),
    );
    // The launch needs tmux on PATH. A machine without one gets this stand-in, searched after the machine's own, which says that no session exists.
    let fallback = scratch.path.join("fallbackbin");
    fake_bin(&fallback, "tmux", "exit 1");
    (
        format!("{}:/usr/bin:/bin:{}", dir.display(), fallback.display()),
        record,
    )
}

#[test]
fn check_lists_without_writing() {
    let scratch = Scratch::new("start-check");
    let root = fixture(&scratch, Some(true));
    let done = run(&scratch, &root, &["--check"], "/usr/bin:/bin");
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    let base = scratch.path.display();
    let want = format!(
        "これからやること
  読む配置: .config/tmuxp.yaml
  用意する clone: 1 件
    {base}/repo3
  すでにある clone: 1 件（変更しない）
    {base}/repo2
  役割プロンプトを持たない clone: 0 件（まだ無い clone は origin の内容で決まるので、ここでは確認しない）
  設定ファイルを持たない clone: 0 件（まだ無い clone は origin の内容で決まるので、ここでは確認しない）
  配置が Worker のペインを 2 個書いているので、そのとおりに起動する（[launch] の min_workers は適用しない）。配置から Worker のウィンドウを削除すると、min_workers の数で起動し、harness workers で追加と削除ができる
  配置に渡す値
    AGENT_REPO_ROOT={base}/repo
    AGENT_REPO_NAME=repo
    AGENT_HARNESS_DIR=.agents/harness
    AGENT_ORGANIZER_FLAGS=--model o --name repo-organizer
    AGENT_WORKER_FLAGS=--model w
    AGENT_CODEX_ORGANIZER_FLAGS=
    AGENT_CODEX_WORKER_FLAGS=-s read-only
  開くペイン（ディレクトリを書いていないペインには、どこの指定を使うかを付ける）
    organizer/1  {base}/repo（セッションから）: AGENT_ROLE=organizer claude --model o --name repo-organizer --append-system-prompt \"$(cat .agents/harness/prompts/organizer.md)\"
    workers/1  {base}/repo2: AGENT_ROLE=worker claude --model w --append-system-prompt \"$(cat .agents/harness/prompts/worker.md)\"
    workers/2  {base}/repo3: codex update && AGENT_ROLE=worker codex -s read-only -c developer_instructions=\"$(cat .agents/harness/prompts/worker.md)\"
    watch/1  {base}/repo（セッションから）: harness watch

--check なので何もしていない。
"
    );
    assert_eq!(text(&done.stdout), want);
    assert!(!scratch.path.join("repo3").exists(), "--check created a clone");
    // Failing example: if there is a clone without the role prompt, it is still listed but the command ends with 1, and
    // says so.
    fs::remove_file(scratch.path.join("repo2/.agents/harness/prompts/worker.md")).unwrap();
    let done = run(&scratch, &root, &["--check"], "/usr/bin:/bin");
    assert_eq!(done.status.code(), Some(1));
    let out = text(&done.stdout);
    assert!(
        out.contains("  役割プロンプトを持たない clone: 1 件")
            && out.ends_with("--check を外して実行すると tmux を起動せずに終了する。\n"),
        "{out}"
    );
}

#[test]
fn help_and_missing_layout() {
    let scratch = Scratch::new("start-help");
    let root = fixture(&scratch, Some(true));
    // Arguments are resolved before the clone (a clone used to be created with `--help`).
    let done = run(&scratch, &root, &["--check", "--help"], "/usr/bin:/bin");
    assert_eq!(done.status.code(), Some(0));
    assert!(text(&done.stdout).starts_with("Organizer と Worker の tmux セッションを 1 コマンドで起動する"));
    assert!(!scratch.path.join("repo3").exists(), "--help created a clone");
    fs::remove_file(root.join(".config/tmuxp.yaml")).unwrap();
    let done = run(&scratch, &root, &["--check"], "/usr/bin:/bin");
    assert_eq!(done.status.code(), Some(1));
    assert_eq!(
        text(&done.stderr),
        ".agents/harness/tmuxp.yaml（ハーネスの配置）が無い。`harness sync` を実行すると配布される\n"
    );
}

/// A repository where init has not been run stops at `start` with the line that says to run init (and writes nothing, not even with `--check`), while a repository that has been initialized and only lacks
/// the layout is told to run sync. The two are told apart by the directory of the delivered files and the version pin. The failing example is the init line shown to an initialized repository, or the sync line
/// shown to one that has never been initialized. The terminal form (asking whether to run init) cannot be driven here, since a test has no terminal; it is in the unit tests of `start::uninitialized`.
#[test]
fn a_repository_without_init_is_told_to_run_init_and_one_without_the_layout_only_to_run_sync() {
    let scratch = Scratch::new("start-uninit");
    let blank = scratch.path.join("blank");
    fs::create_dir_all(&blank).unwrap();
    git(&blank, &["init", "-q", "."]);
    for args in [&["--check"][..], &["-d"][..]] {
        let done = run(&scratch, &blank, args, "/usr/bin:/bin");
        assert_eq!(done.status.code(), Some(1), "{args:?}");
        let said = text(&done.stderr);
        assert!(said.contains("`harness init`"), "{args:?}: {said}");
        assert!(!said.contains("`harness sync`"), "{args:?}: {said}");
    }
    let listed: Vec<_> = fs::read_dir(&blank)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(listed.len(), 1, "start wrote into the repository: {listed:?}");
    // The pin makes it an initialized repository: the same missing layout is now a matter for sync.
    write(&blank, ".config/mise/conf.d/agents-harness.toml", "[tools]\n");
    let done = run(&scratch, &blank, &["--check"], "/usr/bin:/bin");
    assert_eq!(done.status.code(), Some(1));
    let said = text(&done.stderr);
    assert!(
        said.contains("`harness sync`") && !said.contains("`harness init`"),
        "{said}"
    );
}

/// The harness's files that are not committed yet (what `harness init` leaves) are given to the Worker clones this run makes, and a warning is printed whenever such a file differs from HEAD. The failing examples
/// are a new clone without the role prompt (it would stop the launch as a clone without the role prompt), the copy showing up in the clone's `git status`, no warning while a file is uncommitted, and a warning
/// once everything is committed. `start` commits and pushes nothing, and `--check` shows the warning without making a clone.
#[test]
fn uncommitted_harness_files_are_given_to_new_clones_and_always_warned_about() {
    let scratch = Scratch::new("start-uncommitted");
    let root = fixture(&scratch, None);
    let role = ".agents/harness/prompts/worker.md";
    write(
        &root,
        ".agents/harness/harness-pin.toml",
        &format!("delivered = [\"{role}\"]\n"),
    );
    git(&root, &["rm", "-q", "--cached", "--", role]);
    git(
        &root,
        &[
            "-c",
            "user.name=probe",
            "-c",
            "user.email=probe@example.invalid",
            "commit",
            "-q",
            "-m",
            "drop",
        ],
    );
    git(&root, &["add", "-f", "--", role, ".agents/harness/harness-pin.toml"]);
    let (path, record) = fake_tmuxp(&scratch);
    let before = git_head(&root);
    // `--check` warns and says it would copy, and makes no clone.
    let done = run(&scratch, &root, &["--check"], &path);
    let said = text(&done.stdout);
    assert_eq!(done.status.code(), Some(0), "{said}{}", text(&done.stderr));
    assert!(
        said.contains("2 件が commit されていない") && said.contains("HEAD に無いハーネスのファイル 2 件をコピーする"),
        "{said}"
    );
    assert!(!scratch.path.join("repo2").exists(), "--check made a clone");
    // The launch makes the clones, gives the files, warns, and starts tmuxp.
    let done = run(&scratch, &root, &["-d"], &path);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    assert!(
        text(&done.stderr).contains("2 件が commit されていない") && text(&done.stderr).contains("repo2"),
        "{}",
        text(&done.stderr)
    );
    assert!(record.exists(), "tmuxp was not started");
    for clone in ["repo2", "repo3"] {
        let worker = scratch.path.join(clone);
        assert!(worker.join(role).is_file(), "{clone} has no role prompt");
        let status = Command::new("git")
            .arg("-C")
            .arg(&worker)
            .args(["status", "--porcelain"])
            .output()
            .unwrap();
        assert_eq!(text(&status.stdout), "", "{clone}: the copy shows in git status");
    }
    assert_eq!(git_head(&root), before, "start committed");
    // Committed: no warning any more, and nothing is copied.
    git(
        &root,
        &[
            "-c",
            "user.name=probe",
            "-c",
            "user.email=probe@example.invalid",
            "commit",
            "-q",
            "-m",
            "harness",
            "--",
            role,
            ".agents/harness/harness-pin.toml",
        ],
    );
    let done = run(&scratch, &root, &["-d"], &path);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    assert!(
        !text(&done.stderr).contains("commit されていない"),
        "{}",
        text(&done.stderr)
    );
    // A file that becomes uncommitted later is warned about, but a clone that exists is not touched.
    write(
        &root,
        ".agents/harness/harness-pin.toml",
        &format!("delivered = [\"{role}\", \"extra.md\"]\n"),
    );
    write(&root, "extra.md", "later");
    let done = run(&scratch, &root, &["-d"], &path);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    assert!(
        text(&done.stderr).contains("commit されていない") && !text(&done.stderr).contains("この実行で作った"),
        "{}",
        text(&done.stderr)
    );
    assert!(
        !scratch.path.join("repo2/extra.md").exists(),
        "a clone that existed was given a file"
    );
}

fn git_head(root: &Path) -> String {
    let done = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["rev-parse", "HEAD"])
        .output()
        .unwrap();
    text(&done.stdout)
}

/// The harness's layout is read when the repository has no `.config/tmuxp.yaml`, and the repository's own one wins when it has (→
/// docs/decisions/restart.md#tmux-の配置はハーネスの持ち物にする). The failing example is the own file being ignored, or the harness's layout being passed while an own one exists.
#[test]
fn the_repository_s_own_layout_wins_over_the_harness_s() {
    let scratch = Scratch::new("start-own");
    let root = fixture(&scratch, Some(true));
    let (path, record) = fake_tmuxp(&scratch);
    // Failing example: with its own file, the harness's layout is not loaded even if it exists.
    write(
        &root,
        ".agents/harness/tmuxp.yaml",
        &LAYOUT.replace("window_name: workers", "window_name: other"),
    );
    let done = run(&scratch, &root, &["-y"], &path);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    let called = fs::read_to_string(&record).expect("does not start tmuxp");
    assert!(called.contains("load -y .config/tmuxp.yaml\n"), "{called}");
    // Passing example: without its own file, the harness's layout (which names no Worker pane) is loaded, with detached start for the Workers.
    fs::remove_file(root.join(".config/tmuxp.yaml")).unwrap();
    write(
        &root,
        ".agents/harness/tmuxp.yaml",
        "session_name: ${AGENT_REPO_NAME}\nstart_directory: ${AGENT_REPO_ROOT}\n\nwindows:\n  - window_name: organizer\n    panes:\n      - shell_command: AGENT_ROLE=organizer claude\n",
    );
    let done = run(&scratch, &root, &["-y", "--check"], &path);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    let out = text(&done.stdout);
    assert!(out.contains("organizer/1") && !out.contains("workers/1"), "{out}");
}

/// The `.config/tmuxp.yaml` that v2.26.1 placed. It names a Worker directory only in a comment line.
const SEED_V2_26_1: &str = include_str!("fixtures/retired_seeds/tmuxp-v2.26.1.yaml");

/// A repository's own layout that was copied from the v2.26.1 seed and edited (a window added) is not read as a layout that names a Worker pane: the comment lines that
/// show the old form do not count (→ docs/decisions/restart.md#tmux-の配置はハーネスの持ち物にする). Failing example: the same text with a Worker pane written in a window does count, and
/// `min_workers` is not applied.
#[test]
fn comment_lines_that_show_the_old_form_do_not_name_a_worker_pane() {
    let scratch = Scratch::new("start-comment");
    let root = fixture(&scratch, Some(true));
    let edited = format!("{SEED_V2_26_1}\n  - window_name: logs\n    panes:\n      - shell_command: tail -f log/x\n");
    assert!(
        SEED_V2_26_1.contains("start_directory: ${AGENT_REPO_ROOT}2"),
        "the form of the copy has changed"
    );
    write(&root, ".config/tmuxp.yaml", &edited);
    let done = run(&scratch, &root, &["--check"], "/usr/bin:/bin");
    let out = text(&done.stdout);
    assert_eq!(done.status.code(), Some(0), "{}{}", out, text(&done.stderr));
    assert!(
        out.contains(
            "配置が Worker のペインを書いていないので、tmuxp の後に min_workers の数の Worker を追加する: 2 件"
        ) && !out.contains("個書いているので"),
        "{out}"
    );
    let named = format!("{edited}      - start_directory: ${{AGENT_REPO_ROOT}}2\n        shell_command: claude\n");
    write(&root, ".config/tmuxp.yaml", &named);
    let done = run(&scratch, &root, &["--check"], "/usr/bin:/bin");
    assert!(
        text(&done.stdout).contains("配置が Worker のペインを 1 個書いているので"),
        "{}",
        text(&done.stdout)
    );
}

#[test]
fn stops_before_tmux_without_role() {
    let scratch = Scratch::new("start-stop");
    let root = fixture(&scratch, Some(false));
    let (path, record) = fake_tmuxp(&scratch);
    let done = run(&scratch, &root, &[], &path);
    assert_eq!(done.status.code(), Some(1), "{}", text(&done.stderr));
    // A clone that does not exist (repo3) is prepared from origin (or from this clone if there is no origin) before the
    // decision.
    assert!(
        scratch.path.join("repo3/.agents/harness/prompts/worker.md").is_file(),
        "does not prepare the missing clone"
    );
    assert!(text(&done.stdout).contains(&format!("Worker の clone を用意する: {}/repo3", scratch.path.display())));
    let err = text(&done.stderr);
    assert!(
        err.contains(
            "役割プロンプト（.agents/harness/prompts/worker.md）を持たない clone があるので、tmux を起動しない。"
        ) && err.contains(&format!("  {}/repo2\n", scratch.path.display()))
            && err.contains("直し方: その clone のセッションか人が、その clone で git pull --ff-only を実行する"),
        "{err}"
    );
    assert!(
        !record.exists(),
        "started tmuxp although there is a clone without a role prompt"
    );
}

#[test]
fn execs_tmuxp_with_layout_values() {
    let scratch = Scratch::new("start-exec");
    let root = fixture(&scratch, Some(true));
    let (path, record) = fake_tmuxp(&scratch);
    let done = run(&scratch, &root, &["-y"], &path);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    let called = fs::read_to_string(&record).expect("does not start tmuxp");
    let base = scratch.path.display();
    assert_eq!(
        called,
        format!(
            "{base}/repo
load -y .config/tmuxp.yaml
AGENT_CODEX_ORGANIZER_FLAGS=
AGENT_CODEX_WORKER_FLAGS=-s read-only
AGENT_HARNESS_DIR=.agents/harness
AGENT_ORGANIZER_FLAGS=--model o --name repo-organizer
AGENT_REPO_NAME=repo
AGENT_REPO_ROOT={base}/repo
AGENT_WORKER_FLAGS=--model w
"
        )
    );
}

/// The programs a launch needs. Each missing one is named with how to install it, and nothing is created (no Worker clone). With both on PATH, the clone is prepared and the launch goes on.
#[test]
fn a_missing_tmux_or_tmuxp_stops_before_anything_is_created() {
    let tmux = "tmux が PATH に無い。OS のパッケージマネージャでインストールする（apt install tmux・brew install tmux など）\n";
    let tmuxp = "tmuxp（tmux の配置を読み込むツール）が無い。インストール: mise use -g uv pipx:tmuxp（ほかの方法は https://tmuxp.git-pull.com/installation/ ）\n";
    let cases: [(&[&str], Option<String>); 4] = [
        (&["tmux", "tmuxp"], None),
        (&["tmuxp"], Some(tmux.to_string())),
        (&["tmux"], Some(tmuxp.to_string())),
        (&[], Some(format!("{tmux}{tmuxp}"))),
    ];
    for (index, (present, stops)) in cases.iter().enumerate() {
        let scratch = Scratch::new(&format!("start-tools-{index}"));
        let root = fixture(&scratch, Some(true));
        let dir = scratch.path.join("tools");
        fs::create_dir_all(&dir).unwrap();
        for program in *present {
            // The fake tmux answers that no session exists, in tmux's words: a refusal that says nothing would not tell that.
            let no_server = "echo 'no server running on /nonexistent' >&2; exit 1";
            fake_bin(&dir, program, if *program == "tmux" { no_server } else { "exit 0" });
        }
        let path = format!("{}:{}", dir.display(), common::bare_path(&scratch.path));
        let done = run(&scratch, &root, &["-d"], &path);
        let err = text(&done.stderr);
        if let Some(want) = stops {
            assert_eq!(done.status.code(), Some(1), "{present:?}: {err}");
            assert_eq!(&err, want, "{present:?}");
            assert_eq!(text(&done.stdout), "", "{present:?}");
            assert!(!scratch.path.join("repo3").exists(), "{present:?}: a clone was made");
        } else {
            assert_eq!(done.status.code(), Some(0), "{present:?}: {err}");
            assert!(scratch.path.join("repo3").is_dir(), "{present:?}: no clone");
        }
    }
}

/// What `--check` prints that `organizer_and_worker_lines` picks: the value of `AGENT_ORGANIZER_FLAGS` and the Organizer's and the Worker's launch lines.
struct Lines {
    flags: String,
    organizer: String,
    worker: String,
}

/// The value of `AGENT_ORGANIZER_FLAGS` and the Organizer's and the Worker's launch lines that `--check` prints.
fn organizer_and_worker_lines(scratch: &Scratch, launch: &str) -> Lines {
    let root = fixture_with(scratch, Some(true), launch);
    let done = run(scratch, &root, &["--check"], "/usr/bin:/bin");
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    let out = text(&done.stdout);
    let pick = |prefix: &str| {
        out.lines()
            .find_map(|line| line.trim_start().strip_prefix(prefix).map(str::to_string))
            .unwrap_or_else(|| panic!("no {prefix} line: {out}"))
    };
    let after_colon = |line: String| line.split_once(": ").map_or_default(|(_, rest)| rest.to_string());
    Lines {
        flags: pick("AGENT_ORGANIZER_FLAGS="),
        organizer: after_colon(pick("organizer/1")),
        worker: after_colon(pick("workers/1")),
    }
}

#[test]
fn the_default_flags_name_the_model_the_effort_and_the_advisor() {
    // With no `[launch]` in the settings, the lines carry the defaults (→ docs/decisions/restart.md#起動のフラグの既定のモデルは-organizer-を-opus-55-にworker-を-sonnet-55-にする).
    let scratch = Scratch::new("start-default-flags");
    let Lines {
        flags,
        organizer,
        worker,
    } = organizer_and_worker_lines(&scratch, "");
    let organizer_default = "--model opus --effort xhigh --advisor fable --remote-control";
    let worker_default = "--model sonnet --effort high --advisor opus --remote-control";
    assert!(flags.contains(organizer_default), "{flags}");
    assert!(organizer.contains(organizer_default), "{organizer}");
    assert!(worker.contains(worker_default), "{worker}");
    // The Organizer's default is not Fable, so it carries no pair that turns the advisor tool off.
    assert!(!organizer.contains("--settings"), "{organizer}");
    // Passing example: flags the clone writes replace the defaults as a whole (nothing of the default is mixed in).
    let scratch = Scratch::new("start-written-flags");
    let Lines {
        flags,
        organizer,
        worker,
    } = organizer_and_worker_lines(
        &scratch,
        "[launch]\norganizer_flags = \"--model o --name x\"\nworker_flags = \"--model w\"\n",
    );
    for line in [&flags, &organizer, &worker] {
        assert!(
            !line.contains("--advisor") && !line.contains("--effort"),
            "part of the defaults got mixed in: {line}"
        );
    }
}

#[test]
fn an_organizer_on_fable_does_not_use_the_advisor() {
    // `--settings` with the `env` that turns the advisor tool off, as a shell word (→ docs/decisions/restart.md#fable-の-organizer-のペインは-advisor-を使わない).
    let pair = "--settings '{\"env\":{\"CLAUDE_CODE_DISABLE_ADVISOR_TOOL\":\"1\"}}'";
    // (description, the [launch] the clone commits, whether the Organizer's line carries the pair). The Worker's line never does.
    let rows: &[(&str, &str, bool)] = &[
        (
            "failing example: Fable written as an alias",
            "[launch]\norganizer_flags = \"--model fable --name x\"\nworker_flags = \"--model w\"\n",
            true,
        ),
        (
            "passing example: a clone that does not write organizer_flags (the default is --model opus)",
            "[launch]\nworker_flags = \"--model w\"\n",
            false,
        ),
        (
            "failing example: Fable written as an id",
            "[launch]\norganizer_flags = \"--model claude-fable-5-1 --name x\"\nworker_flags = \"--model w\"\n",
            true,
        ),
        (
            "failing example: making the Worker Fable does not change the Worker line",
            "[launch]\norganizer_flags = \"--model fable --name x\"\nworker_flags = \"--model fable\"\n",
            true,
        ),
        (
            "passing example: organizer_flags is --model opus",
            "[launch]\norganizer_flags = \"--model opus --name x\"\nworker_flags = \"--model w\"\n",
            false,
        ),
        (
            "passing example: has the user's own --settings",
            "[launch]\norganizer_flags = \"--model fable --settings /x/own.json\"\nworker_flags = \"--model w\"\n",
            false,
        ),
        (
            "passing example: a value that cannot be split is not touched",
            "[launch]\norganizer_flags = \"--model fable --name 'x\"\nworker_flags = \"--model w\"\n",
            false,
        ),
    ];
    for (index, (label, launch, carries)) in rows.iter().enumerate() {
        let scratch = Scratch::new(&format!("start-advisor-{index}"));
        let Lines {
            flags,
            organizer,
            worker,
        } = organizer_and_worker_lines(&scratch, launch);
        assert_eq!(flags.contains(pair), *carries, "{label}: {flags}");
        assert_eq!(organizer.contains(pair), *carries, "{label}: {organizer}");
        assert!(
            !worker.contains("--settings"),
            "{label}: the Worker line changed: {worker}"
        );
        if *carries {
            // The pair comes after the flags the user wrote, and before the role prompt that the layout adds.
            assert!(
                flags.ends_with(pair) && organizer.contains(&format!("{pair} --append-system-prompt")),
                "{label}: {organizer}"
            );
        }
    }
}

/// `start` says so, before it starts a server, when the default socket is gone while a server bound to it runs; it still goes on to tmuxp. The passing examples are a
/// default socket that reaches its server and a machine with no server at all
/// (→ docs/decisions/restart.md#tmux-のサーバの食い違いは点検と-sessionstart-と-start-が知らせる).
#[test]
fn says_when_the_default_socket_is_gone_while_its_server_runs_and_goes_on() {
    use crate::common::tmux::Tmux;
    let scratch = Scratch::new("start-left-behind");
    let root = fixture(&scratch, Some(true));
    let (path, record) = fake_tmuxp(&scratch);
    let tmpdir = scratch.path.join("tm");
    fs::create_dir_all(&tmpdir).unwrap();
    let env = [("TMUX_TMPDIR", tmpdir.display().to_string())];
    // Passing example: no server and no default socket.
    let done = run_env(&scratch, &root, &["--check"], &path, &env);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    assert!(!text(&done.stdout).contains("bind した"), "{}", text(&done.stdout));
    let Some(server) = Tmux::start(&tmpdir, None) else {
        return;
    };
    // Passing example: the default socket reaches its server.
    let done = run_env(&scratch, &root, &["--check"], &path, &env);
    assert!(!text(&done.stdout).contains("bind した"), "{}", text(&done.stdout));
    // Failing example: the socket file is gone and the server runs.
    let moved = scratch.path.join("moved-socket");
    fs::rename(&server.socket, &moved).unwrap();
    let done = run_env(&scratch, &root, &["--check"], &path, &env);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    let shown = text(&done.stdout);
    for want in [server.socket.display().to_string(), server.pid.clone()] {
        assert!(shown.contains(&want), "{want}: {shown}");
    }
    assert!(shown.ends_with("--check なので何もしていない。\n"), "{shown}");
    // The launch tells it on the standard error output and still hands over to tmuxp.
    let done = run_env(&scratch, &root, &["-y"], &path, &env);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    assert!(text(&done.stderr).contains(&server.pid), "{}", text(&done.stderr));
    assert!(record.exists(), "did not start tmuxp");
}
