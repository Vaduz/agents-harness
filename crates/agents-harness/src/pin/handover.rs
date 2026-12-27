//! Handing a command over to the clone's bootstrap when the executable found by name is not the one the clone calls for
//! (→ docs/decisions/sync.md#名前で打った-harness-が固定したバージョンと違えばその-clone-の-bootstrap-へ引き継ぐ).
//!
//! A session keeps the `PATH` it was started with, and mise puts the location of the version pinned at that time ahead of its shims, so a long-running session
//! types `harness` into an old executable. In a derived repository the executable that the clone calls for is the pinned version; in the harness repository
//! it is the build under `target/`. The check at the head of `main` compares the running executable with that, and `exec`s the bootstrap of the clone with the same
//! arguments, so that typing the name gives the same result as typing the bootstrap. Only reading files is done before the comparison (no external process is started when the
//! versions are the same).

use std::path::{Path, PathBuf};

use crate::config::repo_root;
use crate::githooks;
use crate::msg;
use crate::pin;

/// The environment variable that marks a launch as already decided: the handover sets it for the bootstrap, and `pinned::launch` sets it for an executable that it
/// starts on purpose (a version `sync --to` installs, which must not be pulled back to the pin not yet rewritten). The executable reads it at the head of
/// `main` and removes it from its own environment, so that no child or session it starts (`start`, `restart`, `workers`) inherits it.
pub const MARKER_ENV: &str = "AGENTS_HARNESS_PINNED";

/// Reads `MARKER_ENV` and removes it from this process's environment. Call it only at the head of main (before creating threads).
pub fn take_marker() -> bool {
    let marked = std::env::var_os(MARKER_ENV).is_some_and(|value| !value.is_empty());
    // SAFETY: called once at the head of main, before any other thread is created.
    unsafe { std::env::remove_var(MARKER_ENV) };
    marked
}

/// What the clone calls for instead of the running executable.
#[derive(Debug, PartialEq, Eq)]
pub enum Target {
    /// The version pinned in conf.d (the written form, as read).
    Pinned(String),
    /// The build under `target/` of the harness repository.
    Build,
}

/// The first arguments that are never handed over: no subcommand, an option (`--version`, `--help`), `help`, `version` (it reports the difference, and
/// `pin::exe::place_version` reads the answer of `--version` of an executable that is not the pinned one), `hook` (it runs through the bootstrap), and the bundled data.
fn never_handed(first: Option<&str>) -> bool {
    match first {
        None => true,
        Some(first) => first.starts_with('-') || matches!(first, "help" | "version" | "hook" | "__bundled"),
    }
}

/// What to hand over to, and the bootstrap to hand it to. None if the command stays on this executable.
///
/// - Marked, or a first argument in `never_handed`: stays.
/// - The harness repository: stays if the running executable is under `<root>/target/` (a dev build, a test build, a coverage build); otherwise hands over, even when the
///   version numbers are the same (right after a release the numbers are the same and the contents differ).
/// - A derived repository: stays if conf.d has no pin or the pin cannot be read, or its version is the same as `own`; otherwise hands over.
/// - Neither (outside a clone, or a clone without the harness): stays.
pub fn decide(
    first: Option<&str>,
    marked: bool,
    root: &Path,
    exe: Option<&Path>,
    own: &str,
) -> Option<(Target, PathBuf)> {
    if marked || never_handed(first) {
        return None;
    }
    if repo_root::declares_harness(root) {
        let exe = exe?;
        let built = root.join("target");
        return (!exe.starts_with(&built)).then(|| (Target::Build, root.join(githooks::HARNESS_ENTRY)));
    }
    let fixed = pin::files::read_version(root).filter(|fixed| !fixed.is_empty())?;
    (pin::version::tag_form(&fixed) != pin::version::tag_form(own))
        .then(|| (Target::Pinned(fixed), root.join(githooks::ENTRY)))
}

/// The line written to stderr before the handover.
fn handover_notice(target: &Target, running: &str, entry: &Path) -> String {
    let restart = format!("{} restart --resume", entry.display());
    match target {
        Target::Pinned(fixed) => msg!(
            "handover.pinned",
            "この harness（{running}、{built}）は、この clone の固定したバージョン（{fixed}）と違うので、{entry} へ引き継いで実行する。\
             セッションの PATH に古い実行ファイルが残っている。セッションを再起動すると（{restart}）、この知らせは出なくなる。",
            running = running,
            built = env!("CARGO_PKG_VERSION"),
            fixed = fixed,
            entry = entry.display(),
            restart = restart
        ),
        // In the harness repository the executable found by name is always the release that the machine-wide pin installs, so restarting the session does not stop
        // this notice; the form to type is the bootstrap.
        Target::Build => msg!(
            "handover.build",
            "この harness（{running}、{built}）は、この clone の開発用の build ではないので、{entry} へ引き継いで実行する。\
             名前で引いた実行ファイルが、この clone の開発用の build ではないためで、{entry} <下位コマンド> の形で打つと、この知らせは出ない。",
            running = running,
            built = env!("CARGO_PKG_VERSION"),
            entry = entry.display()
        ),
    }
}

/// The line written to stderr when the handover cannot be done and the command continues on this executable.
fn failure_notice(running: &str, entry: &Path, why: &str) -> String {
    msg!(
        "handover.failed",
        "この harness（{running}、{built}）は、この clone が求める実行ファイルと違うが、{entry} へ引き継げない（{why}）。このまま {built} で続ける。\
         固定したバージョンで打ち直すには、{entry} を使う。",
        running = running,
        built = env!("CARGO_PKG_VERSION"),
        entry = entry.display(),
        why = why
    )
}

/// The check at the head of `main`: hands the command over to the clone's bootstrap if `decide` says so. It returns only when the command stays on this
/// executable, or the handover cannot be done (a line is written to stderr).
pub fn run(args: &[String], marked: bool) {
    // A marked launch (everything through the bootstrap, hooks included) and the excluded first arguments return before any file is looked at,
    // so the hook path pays nothing for the check.
    if marked || never_handed(args.first().map(String::as_str)) {
        return;
    }
    let Some(root) = repo_root::find_root_from(None) else {
        return;
    };
    let exe = pin::exe::current_exe();
    let Some((target, entry)) = decide(
        args.first().map(String::as_str),
        marked,
        &root,
        exe.as_deref(),
        env!("CARGO_PKG_VERSION"),
    ) else {
        return;
    };
    let running = exe
        .as_ref()
        .map_or_else(|| msg!("handover.unknown", "不明"), |exe| exe.display().to_string());
    // The notices name the bootstrap by its path from the clone's root, the form that is typed in the clone.
    let shown = entry.strip_prefix(&root).unwrap_or(&entry);
    if !pin::exe::is_executable(&entry) {
        let why = msg!("handover.missing", "実行できる bootstrap が無い");
        eprintln!("{}", failure_notice(&running, shown, &why));
        return;
    }
    eprintln!("{}", handover_notice(&target, &running, shown));
    let why = msg!(
        "handover.exec_failed",
        "起動に失敗した: {error}",
        error = exec(&entry, args)
    );
    eprintln!("{}", failure_notice(&running, shown, &why));
}

/// Replaces this process with `entry` and `args`, with `MARKER_ENV` set. Returns only the error of the failed `exec`.
#[cfg(unix)]
fn exec(entry: &Path, args: &[String]) -> std::io::Error {
    use std::io::Write;
    use std::os::unix::process::CommandExt;
    let _ = std::io::stdout().flush();
    let _ = std::io::stderr().flush();
    std::process::Command::new(entry).args(args).env(MARKER_ENV, "1").exec()
}

#[cfg(not(unix))]
fn exec(_entry: &Path, _args: &[String]) -> std::io::Error {
    std::io::Error::other("exec is not supported")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;
    use std::fs;

    fn derived(pin: &str) -> TempDir {
        let dir = TempDir::new("agents-harness-handover-").expect("temporary directory");
        let conf = dir.path.join(pin::CONF_D);
        fs::create_dir_all(conf.parent().expect("parent")).expect("parent");
        fs::write(conf, format!("[tools]\n\"{}\" = \"{pin}\"\n", pin::TOOL)).expect("conf.d");
        dir
    }

    fn harness_repo() -> TempDir {
        let dir = TempDir::new("agents-harness-handover-").expect("temporary directory");
        let manifest = dir.path.join(repo_root::HARNESS_MARKER);
        fs::create_dir_all(manifest.parent().expect("parent")).expect("parent");
        fs::write(manifest, "[package]\nname = \"agents-harness\"\n").expect("Cargo.toml");
        dir
    }

    #[test]
    fn a_derived_clone_hands_over_only_when_the_pinned_version_differs() {
        // Failing example (it hands over): the pin is v2.36.0 and this executable is 2.37.0. Passing examples (it stays): the same version, written with and
        // without the leading v; no pin line; no conf.d.
        let old = derived("v2.36.0");
        let (target, entry) = decide(Some("tasks"), false, &old.path, None, "2.37.0").expect("hands over");
        assert_eq!(target, Target::Pinned("v2.36.0".to_string()));
        assert_eq!(entry, old.path.join(".agents/harness/bin/bootstrap"));
        let same = derived("v2.37.0");
        assert_eq!(decide(Some("tasks"), false, &same.path, None, "2.37.0"), None);
        let bare = derived("");
        fs::write(bare.path.join(pin::CONF_D), "[tools]\n").expect("conf.d");
        assert_eq!(decide(Some("tasks"), false, &bare.path, None, "2.37.0"), None);
        let none = TempDir::new("agents-harness-handover-").expect("temporary directory");
        assert_eq!(decide(Some("tasks"), false, &none.path, None, "2.37.0"), None);
    }

    #[test]
    fn a_marked_launch_or_an_excluded_first_argument_stays() {
        // Failing example: the same clone and version hand over. Passing examples: the marker, and each excluded first argument.
        let old = derived("v2.36.0");
        assert!(decide(Some("message"), false, &old.path, None, "2.37.0").is_some());
        assert_eq!(decide(Some("message"), true, &old.path, None, "2.37.0"), None);
        for first in [
            None,
            Some("--version"),
            Some("-h"),
            Some("--help"),
            Some("help"),
            Some("version"),
            Some("hook"),
            Some("__bundled"),
        ] {
            assert_eq!(decide(first, false, &old.path, None, "2.37.0"), None, "{first:?}");
        }
    }

    #[test]
    fn the_harness_repository_hands_over_unless_the_executable_is_a_build_under_target() {
        // Failing examples (it hands over): an executable outside the clone's target/ even with the same version number as the manifest, and one in a different clone's target/.
        // Passing examples (it stays): target/debug, a coverage build and a cross build under target/, and no known executable.
        let repo = harness_repo();
        let other = harness_repo();
        let outside = Path::new("/home/u/.local/share/mise/installs/x/2.37.0/harness");
        let (target, entry) = decide(Some("recall"), false, &repo.path, Some(outside), "2.37.0").expect("hands over");
        assert_eq!(target, Target::Build);
        assert_eq!(entry, repo.path.join("src/agents_harness/bin/bootstrap"));
        assert!(
            decide(
                Some("recall"),
                false,
                &repo.path,
                Some(&other.path.join("target/debug/harness")),
                "2.37.0"
            )
            .is_some()
        );
        for built in [
            "target/debug/harness",
            "target/llvm-cov-target/debug/harness",
            "target/x86_64-unknown-linux-gnu/release/harness",
        ] {
            assert_eq!(
                decide(
                    Some("recall"),
                    false,
                    &repo.path,
                    Some(&repo.path.join(built)),
                    "2.37.0"
                ),
                None,
                "{built}"
            );
        }
        assert_eq!(decide(Some("recall"), false, &repo.path, None, "2.37.0"), None);
    }

    #[test]
    fn the_notices_name_the_entry_and_the_restart_form() {
        // The handover notice names the running executable, the target and how to restart; the failure notice names the entry to use instead.
        let entry = Path::new("/clone/.agents/harness/bin/bootstrap");
        let text = handover_notice(&Target::Pinned("v2.36.0".to_string()), "/old/harness", entry);
        assert!(text.contains("/old/harness") && text.contains("v2.36.0"), "{text}");
        assert!(
            text.contains("/clone/.agents/harness/bin/bootstrap restart --resume"),
            "{text}"
        );
        let text = handover_notice(
            &Target::Build,
            "/old/harness",
            Path::new("/clone/src/agents_harness/bin/bootstrap"),
        );
        assert!(text.contains("開発用の build"), "{text}");
        // The harness repository's notice does not recommend a restart (it would not stop the notice), and names the bootstrap form.
        assert!(!text.contains("再起動"), "{text}");
        assert!(
            text.contains("/clone/src/agents_harness/bin/bootstrap <下位コマンド>"),
            "{text}"
        );
        let text = failure_notice("/old/harness", entry, "理由");
        assert!(
            text.contains("/clone/.agents/harness/bin/bootstrap") && text.contains("理由"),
            "{text}"
        );
    }
}
