//! Asking each Codex process which version it runs, once per process, on the thread that reads the sessions.
//!
//! `/proc/<pid>/exe --version` (with a home of its own: see `version_of_binary`) runs the binary the process is running: after an update replaced the file the command name points to, the name would print the new version while the process is still the old one.
//! It takes about 15 ms (measured with codex-cli 0.167.0), so it is asked on the first look at a process and remembered while the process lives. Where there is no `/proc` there is no Codex row at all
//! (`io::sessions::codex` finds the sessions through `/proc`), so there is no version to read either; and where the binary cannot be run, the version is None, which no reader takes as behind.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use crate::tempdir::TempDir;
use crate::watch::core::sessions::codex::version::running_version;

/// How long to wait for `--version`. It prints at once; a binary that does not is given up on, and not asked again while the process lives.
const VERSION_TIMEOUT_SECONDS: u64 = 3;

/// The version the binary `exe` prints for `--version`, or None when it cannot be run or prints no version.
///
/// The command runs with a `CODEX_HOME` of its own, a new empty directory that is removed afterwards. Codex makes helper directories under `$CODEX_HOME/tmp` when it starts, even for `--version`
/// (measured with codex-cli 0.167.0: a run with the user's home left a `tmp/arg0-linux/codex-arg0…` directory in it), and a reader of the sessions writes nothing in the user's home. Under a temporary directory
/// Codex refuses to make them and prints a warning on stderr, so the run leaves nothing; stdout has only the version.
fn version_of_binary(exe: &Path) -> Option<String> {
    let home = TempDir::new("codex-version-").ok()?;
    let home_text = home.path.to_str()?;
    let done = crate::process::timed::run_with_env(
        exe,
        &["--version"],
        Path::new("/"),
        VERSION_TIMEOUT_SECONDS,
        &[("CODEX_HOME", home_text)],
    )
    .ok()?;
    running_version(&done.stdout)
}

/// The version the process `pid` runs, or None.
fn ask(pid: u32) -> Option<String> {
    version_of_binary(&PathBuf::from(format!("/proc/{pid}/exe")))
}

/// What was learned about each live process, by pid.
pub struct Versions {
    by_pid: HashMap<u32, Option<String>>,
    ask: fn(u32) -> Option<String>,
}

impl Versions {
    pub fn new() -> Versions {
        Versions {
            by_pid: HashMap::new(),
            ask,
        }
    }

    /// The version of the process `pid`, asking only the first time.
    pub fn of(&mut self, pid: u32) -> Option<String> {
        let ask = self.ask;
        self.by_pid.entry(pid).or_insert_with(|| ask(pid)).clone()
    }

    /// Forgets the processes that are gone, so a pid the system gives to another process is asked again.
    pub fn retain(&mut self, live: &BTreeSet<u32>) {
        self.by_pid.retain(|pid, _| live.contains(pid));
    }

    #[cfg(test)]
    pub fn asking(ask: fn(u32) -> Option<String>) -> Versions {
        Versions {
            by_pid: HashMap::new(),
            ask,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static ASKED: Mutex<Vec<u32>> = Mutex::new(Vec::new());

    fn answer(pid: u32) -> Option<String> {
        ASKED.lock().unwrap().push(pid);
        (pid != 2).then(|| "0.167.0".to_string())
    }

    #[test]
    fn a_process_is_asked_once_while_it_lives_and_again_once_it_was_gone() {
        let mut versions = Versions::asking(answer);
        assert_eq!(versions.of(1).as_deref(), Some("0.167.0"));
        // Failing example: one that gives no version is no version, and is not asked again either.
        assert_eq!(versions.of(2), None);
        assert_eq!(versions.of(1).as_deref(), Some("0.167.0"));
        assert_eq!(versions.of(2), None);
        assert_eq!(*ASKED.lock().unwrap(), [1, 2]);
        // Once 1 is gone and a new process takes the number, it is asked again; 2 was still alive and is not.
        versions.retain(&BTreeSet::from([2]));
        assert_eq!(versions.of(1).as_deref(), Some("0.167.0"));
        assert_eq!(versions.of(2), None);
        assert_eq!(*ASKED.lock().unwrap(), [1, 2, 1]);
    }

    #[test]
    fn the_binary_runs_with_a_home_of_its_own_that_is_gone_afterwards_and_not_the_users() {
        use std::os::unix::fs::PermissionsExt;
        let dir = TempDir::new("codex-version-test-").unwrap();
        let seen = dir.path.join("seen");
        let script = dir.path.join("codex");
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\necho \"$CODEX_HOME\" > {}\necho 'codex-cli 0.9.1'\n",
                seen.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        // A script that was just written can fail to start with "Text file busy" while another test thread forks (a child holds the write end for a moment), so the question is asked again a few times.
        let mut asked = None;
        let until = std::time::Instant::now() + crate::test_support::EVENT_LIMIT;
        while std::time::Instant::now() < until {
            asked = version_of_binary(&script);
            if asked.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert_eq!(asked.as_deref(), Some("0.9.1"));
        let used = std::fs::read_to_string(&seen).unwrap();
        let used = Path::new(used.trim());
        assert!(used.starts_with(std::env::temp_dir()), "{used:?}");
        assert!(!used.exists(), "{used:?} was left behind");
        // Failing examples: a file that cannot be run, and a binary that prints no version.
        assert_eq!(version_of_binary(&dir.path.join("missing")), None);
        std::fs::write(&script, "#!/bin/sh\necho nothing\n").unwrap();
        assert_eq!(version_of_binary(&script), None);
    }

    #[test]
    fn the_real_question_gives_none_for_a_process_that_does_not_exist() {
        assert_eq!(ask(u32::MAX), None);
    }
}
