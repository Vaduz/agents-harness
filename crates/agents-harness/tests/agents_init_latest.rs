//! Decision table for the version `init` pins when `--version` is omitted (→
//! docs/decisions/sync.md#バージョンを省いた-init-は最新の-release-を固定しその版の-seed-を当てる). Each case is a failing example
//! and a passing example in a pair (→ src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ).
//!
//! The executable that is started is the built one, which reports the running version (`common::running()`). The latest Release
//! is simulated with the wrapper mise (`ClosedMise::fake_latest`), so nothing goes to GitHub. The executable of the latest Release
//! is a script that only records the arguments it was called with (`ClosedMise::fake_install`): a build that reports another
//! version cannot be made, so what the script receives (and that init writes nothing before handing over) is what is checked here.
//! That an executable which is given `--version` equal to its own version applies its own seeds is checked in
//! tests/agents_init.rs (`bundled_seeds_are_applied_in_one_run`).
//!
//! On a machine without mise, every case reports one line and is skipped (→
//! src/agents_harness/docs/languages.md#道具が無いマシンで赤くしない).

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use common::tree::snapshot;
use common::{ClosedMise, bin, git_as, running, text, write_exec};

const RECORD: &str = ".config/agent-harness-template.toml";
/// The latest Release the wrapper mise answers with (newer than the running version, installed as a script).
const LATEST: &str = "v9.9.9";
/// A latest Release that is not installed (the closed mise cannot fetch it).
const NOT_INSTALLED: &str = "v9.9.8";
const WHO: &str = "init-latest-cases";

/// A closed mise whose latest Release is `latest` (empty: unknown), the built executable placed as the running version, and
/// the clone `tree`.
struct Lab {
    mise: ClosedMise,
    tree: PathBuf,
}

impl Lab {
    fn new(label: &str, latest: &str) -> Option<Lab> {
        let mut mise = ClosedMise::new(label)?;
        mise.fake_latest(latest);
        mise.self_install(&running());
        let tree = mise.scratch.path.join("tree");
        fs::create_dir_all(&tree).expect("clone");
        git_as(&tree, WHO, &["init", "-q", "."]);
        Some(Lab { mise, tree })
    }

    /// Places the executable of `version` as a script that records its arguments and exits with `code`.
    fn script(&self, version: &str, code: i32) -> PathBuf {
        let placed = self.mise.fake_install(version, "");
        let body = fs::read_to_string(&placed).expect("script");
        write_exec(&placed, &format!("{body}exit {code}\n"));
        placed
    }

    fn init(&self, args: &[&str]) -> Output {
        let mut command = Command::new(bin());
        command
            .arg("init")
            .args(args)
            .current_dir(&self.tree)
            .stdin(Stdio::null())
            .env_clear()
            .envs(crate::common::profile_env())
            .env(common::MARKER_ENV, "1")
            .env(common::LANG_ENV, common::LANG_JA)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_ALLOW_PROTOCOL", "file");
        for (key, value) in &self.mise.env {
            command.env(key, value);
        }
        command.output().expect("cannot start")
    }

    fn recorded(&self) -> bool {
        self.tree.join(RECORD).is_file()
    }
}

fn skip(case: &str) {
    eprintln!(
        "init decision table for the latest Release ({case}): not run because mise is missing (install: https://mise.jdx.dev/)"
    );
}

/// The first item of "next steps" (the numbered head `  1. ` and the lines indented under it), or empty. "Next steps" is
/// the last stage of init, so it is looked for from the end.
fn first_next_step(stdout: &str) -> String {
    let after = stdout.rsplit_once("次にすること").map_or("", |(_, after)| after);
    let mut lines = after.lines().skip_while(|line| !line.starts_with("  1. "));
    let head = lines
        .next()
        .map_or("", |line| line.trim_start().trim_start_matches("1. "));
    let below: Vec<&str> = lines.take_while(|line| line.starts_with("     ")).collect();
    std::iter::once(head).chain(below).collect::<Vec<_>>().join("\n")
}

fn args_of(root: &Path, extra: &[&str]) -> Vec<String> {
    let mut args = vec!["init".to_string(), "--target".to_string(), root.display().to_string()];
    args.extend(extra.iter().map(ToString::to_string));
    args
}

#[test]
fn a_newer_latest_release_than_the_running_version_is_pinned_and_handed_over_to() {
    let Some(lab) = Lab::new("init-latest-handover", LATEST) else {
        return skip("running it again");
    };
    lab.script(LATEST, 0);
    let before = snapshot(&lab.tree);
    let done = lab.init(&[]);
    // Failing example: the version is omitted and the running version is older than the latest Release, so the latest Release's
    // executable is started with the version given, and init writes nothing itself.
    let root = lab.tree.canonicalize().expect("canonicalize");
    let want = format!("{LATEST} {}", args_of(&root, &["--version", LATEST]).join(" "));
    assert_eq!(lab.mise.calls(), vec![want], "{}", text(&done.stderr));
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    assert_eq!(snapshot(&lab.tree), before, "wrote before handing over");
    assert!(common::pinned_version(&lab.tree).is_empty());
}

#[test]
fn the_other_arguments_go_to_the_executable_of_the_latest_release_and_its_exit_code_comes_back() {
    let Some(lab) = Lab::new("init-latest-args", LATEST) else {
        return skip("arguments and exit codes");
    };
    lab.script(LATEST, 3);
    let done = lab.init(&["--language", "ja", "--no-template"]);
    // Failing example: `--language` and `--no-template` are passed on, and the exit code of the child is the exit code of init.
    // Passing example: `--dry` is not passed on (it does not hand over; the next case).
    let root = lab.tree.canonicalize().expect("canonicalize");
    let want = format!(
        "{LATEST} {}",
        args_of(&root, &["--version", LATEST, "--language", "ja", "--no-template"]).join(" ")
    );
    assert_eq!(lab.mise.calls(), vec![want], "{}", text(&done.stderr));
    assert_eq!(done.status.code(), Some(3));
}

#[test]
fn dry_shows_the_latest_release_without_installing_or_handing_over() {
    let Some(lab) = Lab::new("init-latest-dry", NOT_INSTALLED) else {
        return skip("--dry");
    };
    let before = snapshot(&lab.tree);
    let done = lab.init(&["--dry", "--language", "ja"]);
    let said = text(&done.stdout);
    // Failing example: with `--dry` the version to pin is the latest Release, and it is neither installed nor handed over to (the
    // latest Release is not installed here, and the closed mise could not install it anyway), and nothing is written. The seeds
    // item says that the writing run hands over. Passing example: the exit code is 1, as for any `--dry` with something to write.
    assert!(
        said.contains(&format!(
            "固定するバージョン（このリポジトリが使うハーネスのバージョン）: {NOT_INSTALLED}\n"
        )),
        "{said}"
    );
    assert!(said.contains("書くときは、そのバージョンをインストールして"), "{said}");
    assert!(!lab.mise.place(NOT_INSTALLED).exists());
    assert!(lab.mise.calls().is_empty());
    assert_eq!(snapshot(&lab.tree), before);
    assert_eq!(done.status.code(), Some(1), "{}", text(&done.stderr));
}

#[test]
fn the_latest_release_equal_to_the_running_version_is_pinned_with_its_seeds() {
    let Some(lab) = Lab::new("init-latest-same", &running()) else {
        return skip("same as the running version");
    };
    let done = lab.init(&["--language", "ja"]);
    // Passing example: the latest Release is the running version, so init does not hand over, pins it and applies the seeds,
    // and does not say that the latest Release was not used.
    let said = text(&done.stdout);
    assert_eq!(done.status.code(), Some(0), "{}{}", said, text(&done.stderr));
    assert_eq!(common::pinned_version(&lab.tree), running());
    assert!(lab.recorded());
    assert!(!said.contains("最新の Release を使えないので"), "{said}");
}

/// A latest Release older than the running version (what `mise latest` answers when newer Releases are hidden by
/// minimum_release_age; installed as a script so that handing over to it would be seen).
const OLDER: &str = "v0.0.1";

#[test]
fn a_latest_release_older_than_the_running_version_does_not_lower_the_pin() {
    let Some(lab) = Lab::new("init-latest-older", OLDER) else {
        return skip("latest is older than the running version");
    };
    lab.script(OLDER, 0);
    let done = lab.init(&["--language", "ja"]);
    let said = text(&done.stdout);
    // Passing example: the latest Release is older than the running version (the newer ones are hidden by minimum_release_age,
    // and the user installed the running version), so init does not lower the pin: it pins the running version, applies its own
    // seeds, does not hand over to the older executable, and does not say that the latest Release was not used (the pair of
    // the first case, where a newer latest Release is handed over to).
    assert_eq!(done.status.code(), Some(0), "{}{}", said, text(&done.stderr));
    assert_eq!(common::pinned_version(&lab.tree), running());
    assert!(lab.recorded());
    assert!(lab.mise.calls().is_empty(), "handed over to the older latest");
    assert!(!said.contains("最新の Release を使えないので"), "{said}");
    // The same with `--dry`: the version to pin shown is the running version.
    let dry = text(&lab.init(&["--dry", "--language", "ja"]).stdout);
    assert!(
        dry.contains(&format!(
            "固定するバージョン（このリポジトリが使うハーネスのバージョン）: {}\n",
            running()
        )),
        "{dry}"
    );
}

#[test]
fn an_unknown_latest_release_pins_the_running_version_and_says_why_in_the_next_steps() {
    let Some(lab) = Lab::new("init-latest-unknown", "") else {
        return skip("latest is unknown");
    };
    let done = lab.init(&["--language", "ja"]);
    let said = text(&done.stdout);
    // Failing example: the latest Release is unknown, so the running version is pinned and the seeds are applied; the reason
    // and `--version <tag>` are said in the plan (stage 1) and as the first item of "next steps". The exit code is the same
    // as for a run that went well (0). Passing example: the same run with a known latest Release says nothing of the kind (the
    // case above).
    assert_eq!(done.status.code(), Some(0), "{}{}", said, text(&done.stderr));
    assert_eq!(common::pinned_version(&lab.tree), running());
    assert!(lab.recorded());
    let note = "最新の Release を使えないので、固定するバージョンを実行中のバージョン";
    assert_eq!(said.matches(note).count(), 2, "{said}");
    let first = first_next_step(&said);
    assert!(
        first.starts_with(note) && first.contains("最新の Release を調べられない") && first.contains("--version <tag>"),
        "{first}"
    );
    assert!(lab.mise.calls().is_empty());
}

#[test]
fn a_latest_release_that_cannot_be_installed_or_started_is_not_used() {
    let Some(lab) = Lab::new("init-latest-uninstallable", NOT_INSTALLED) else {
        return skip("cannot be installed or started");
    };
    // Failing example: a latest Release that cannot be installed (not in the closed mise) is not pinned; the running version is
    // pinned, with the reason, and nothing was started.
    let done = lab.init(&["--language", "ja"]);
    let said = text(&done.stdout);
    assert_eq!(done.status.code(), Some(0), "{}{}", said, text(&done.stderr));
    assert_eq!(common::pinned_version(&lab.tree), running());
    assert!(first_next_step(&said).contains("をインストールできない"), "{said}");
    assert!(lab.mise.calls().is_empty());
    // Failing example: a latest Release that is placed but cannot be started (no permission to execute) is not used either.
    let lab = Lab::new("init-latest-unstartable", LATEST).expect("mise");
    let placed = lab.script(LATEST, 0);
    fs::set_permissions(&placed, std::os::unix::fs::PermissionsExt::from_mode(0o644)).expect("permissions");
    let done = lab.init(&["--language", "ja"]);
    let said = text(&done.stdout);
    assert_eq!(done.status.code(), Some(0), "{}{}", said, text(&done.stderr));
    assert_eq!(common::pinned_version(&lab.tree), running());
    assert!(
        first_next_step(&said).starts_with("最新の Release を使えないので"),
        "{said}"
    );
    assert!(lab.mise.calls().is_empty());
}

#[test]
fn the_version_given_and_the_pin_in_the_clone_are_used_without_asking_for_the_latest_release() {
    // The wrapper mise answers a prerelease as the latest Release, which init refuses: if init asked, it would stop. So a run
    // that passes shows that it did not ask.
    let Some(lab) = Lab::new("init-latest-given", "v9.0.0-rc.1") else {
        return skip("--version and the pin of the clone");
    };
    let script = lab.script(LATEST, 0);
    drop(script);
    // Passing example: `--version` is used as it is, and the executable of the latest Release is not started.
    let done = lab.init(&["--no-template", "--version", &running()]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    assert_eq!(common::pinned_version(&lab.tree), running());
    // Passing example: the pin written in the clone is used (the version is omitted).
    let done = lab.init(&["--no-template"]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    assert_eq!(common::pinned_version(&lab.tree), running());
    // Failing example: the same run in a clone with no pin asks for the latest Release, and the prerelease stops it.
    let other = Lab::new("init-latest-prerelease", "v9.0.0-rc.1").expect("mise");
    let done = other.init(&["--no-template"]);
    assert_eq!(done.status.code(), Some(1));
    assert!(text(&done.stderr).contains("prerelease"), "{}", text(&done.stderr));
    assert!(common::pinned_version(&other.tree).is_empty());
    assert!(lab.mise.calls().is_empty());
}
