//! The Sudachi dictionary of the document search: which tokenizer the clone chose, where the dictionary is, and its
//! installation (→ docs/decisions/search.md#辞書は-sudachi-を選んだリポジトリでだけ-mise-の指定の形で入れる). Read by
//! `doc-search`, the SessionStart hook and `harness install`, so it is at the crate root.
//!
//! The dictionary is not declared in any mise settings: it is installed with its URL and checksum on the command line, so
//! that a bare `mise install` (the delivered workflow, a repository's own) does not fetch it. `doc-search` never installs.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::config::{self, defaults, typed};
use crate::{msg, pin, process};

/// The version of SudachiDict, and the sha256 of its zip of the small dictionary. They go with the revision of the
/// `sudachi` crate in Cargo.toml.
const VERSION: &str = "20261015";
const SHA256: &str = "91134373add92680278281b64bd92952faf2a685c8d05db7e727d0f9ffbd09f5";
const TOOL: &str = "http:sudachidict-small";
const FILE: &str = "system_small.dic";

/// Seconds the SessionStart hook gives the installation, and how long it does not try again after a failure.
const HOOK_TIMEOUT: u64 = 60;
const BACKOFF: Duration = Duration::from_hours(24);

/// The value of `[docs] search_tokenizer`.
#[derive(Debug, PartialEq)]
pub enum Choice {
    Bigram,
    Sudachi,
    Unknown(String),
}

fn choice_of(value: &str) -> Choice {
    match value {
        "bigram" => Choice::Bigram,
        "sudachi" => Choice::Sudachi,
        other => Choice::Unknown(other.to_string()),
    }
}

/// What this clone chose.
pub fn choice() -> Choice {
    let docs = config::section::values("docs", &defaults::defaults("docs"));
    choice_of(&typed::text(&docs, "SEARCH_TOKENIZER"))
}

fn spec() -> String {
    format!("{TOOL}@{VERSION}")
}

/// What is passed to `mise install`: the tool with its URL and checksum.
fn install_spec() -> String {
    format!(
        "{TOOL}[url=https://github.com/WorksApplications/SudachiDict/releases/download/v{VERSION}/\
         sudachi-dictionary-{VERSION}-small.zip,checksum=sha256:{SHA256}]@{VERSION}"
    )
}

/// The dictionary file, if mise has this version installed. It does not go to the network.
pub fn installed(root: &Path) -> Option<PathBuf> {
    let done = pin::mise::run_mise(root, &["where", &spec()], 60)?;
    if !done.success() {
        return None;
    }
    let file = Path::new(done.stdout.trim()).join(FILE);
    file.is_file().then_some(file)
}

/// Installs the dictionary within `timeout` seconds, stopping the whole process group when they are over. The error is
/// the reason.
fn install(root: &Path, timeout: u64) -> Result<(), String> {
    let Some(mise) = pin::mise::find_mise() else {
        return Err(msg!("sudachi_dict.no_mise", "mise が無い"));
    };
    match process::timed::run_grouped(&mise, &["install", &install_spec()], root, timeout) {
        Err(process::Failure::Timeout) => Err(msg!(
            "sudachi_dict.timeout",
            "{seconds} 秒で終わらなかった",
            seconds = timeout
        )),
        Err(process::Failure::Spawn(err)) => Err(err.to_string()),
        Ok(done) if !done.success() => Err(pin::mise::last_line(&done)),
        Ok(_) if installed(root).is_none() => {
            Err(msg!("sudachi_dict.not_found", "入れた後も {file} が無い", file = FILE))
        }
        Ok(_) => Ok(()),
    }
}

/// The file whose modification time says when the installation last failed. None when the state directory cannot be
/// decided.
fn failure_mark() -> Option<PathBuf> {
    let dirs = crate::message::io::dirs::current().ok()?;
    Some(dirs.store.parent()?.join("sudachi").join(format!("{VERSION}.failed")))
}

/// Whether a failure that long ago still keeps the hook from trying. A time in the future (a changed clock) does not.
fn backing_off(age: Option<Duration>) -> bool {
    age.is_some_and(|age| age < BACKOFF)
}

fn recently_failed(mark: Option<&Path>) -> bool {
    let age = mark
        .and_then(|mark| fs::metadata(mark).ok()?.modified().ok())
        .and_then(|failed| SystemTime::now().duration_since(failed).ok());
    backing_off(age)
}

/// Writes or removes the mark. A mark that cannot be written only means that the next session tries again.
fn remember(mark: Option<&Path>, failed: bool) {
    let Some(mark) = mark else {
        return;
    };
    if !failed {
        let _ = fs::remove_file(mark);
        return;
    }
    if let Some(dir) = mark.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let _ = fs::write(mark, "");
}

fn installed_line() -> String {
    msg!(
        "sudachi_dict.installed",
        "文書の検索の Sudachi の辞書を入れた（{version}）",
        version = VERSION
    )
}

/// The step of the SessionStart hook: installs the dictionary when the clone chose Sudachi and does not have it, within
/// its own limit and what is left of the hook's budget. After a failure it does not try for a day. The line says what
/// happened (`Err` for a failure); None when there is nothing to say.
pub fn at_session_start(root: &Path, left: u64) -> Option<Result<String, String>> {
    if choice() != Choice::Sudachi || left == 0 || pin::mise::find_mise().is_none() {
        return None;
    }
    if installed(root).is_some() {
        return None;
    }
    let mark = failure_mark();
    if recently_failed(mark.as_deref()) {
        return None;
    }
    let outcome = install(root, HOOK_TIMEOUT.min(left));
    remember(mark.as_deref(), outcome.is_err());
    Some(match outcome {
        Ok(()) => Ok(installed_line()),
        Err(why) => Err(msg!(
            "sudachi_dict.hook_failed",
            "文書の検索の Sudachi の辞書を入れられない: {why}（{hours} 時間は自動で試さない。手動でインストールする: harness install）",
            why = why,
            hours = BACKOFF.as_secs() / 3600
        )),
    })
}

/// The step of `harness install`: the same installation, whatever failed before, with the long limit. True when there is
/// nothing left to do.
pub fn at_install(root: &Path, timeout: u64) -> bool {
    if choice() != Choice::Sudachi || installed(root).is_some() {
        return true;
    }
    match install(root, timeout) {
        Ok(()) => {
            remember(failure_mark().as_deref(), false);
            println!("{}", installed_line());
            true
        }
        Err(why) => {
            eprintln!(
                "{}",
                msg!(
                    "sudachi_dict.install_failed",
                    "文書の検索の Sudachi の辞書を入れられない: {why}",
                    why = why
                )
            );
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{Choice, backing_off, choice_of, install_spec, recently_failed, remember, spec};
    use crate::tempdir::TempDir;

    #[test]
    fn the_setting_is_one_of_two_words() {
        assert_eq!(choice_of("bigram"), Choice::Bigram);
        assert_eq!(choice_of("sudachi"), Choice::Sudachi);
        assert_eq!(choice_of("Sudachi"), Choice::Unknown("Sudachi".to_string()));
        assert_eq!(choice_of(""), Choice::Unknown(String::new()));
    }

    #[test]
    fn the_install_names_the_url_the_checksum_and_the_version() {
        assert_eq!(spec(), "http:sudachidict-small@20261015");
        assert_eq!(
            install_spec(),
            "http:sudachidict-small[url=https://github.com/WorksApplications/SudachiDict/releases/download/v20261015/\
             sudachi-dictionary-20261015-small.zip,\
             checksum=sha256:91134373add92680278281b64bd92952faf2a685c8d05db7e727d0f9ffbd09f5]@20261015"
        );
    }

    #[test]
    fn a_failure_is_remembered_for_a_day() {
        assert!(backing_off(Some(Duration::ZERO)));
        assert!(backing_off(Some(Duration::from_hours(23))));
        // Passing examples: a day later, and no failure.
        assert!(!backing_off(Some(Duration::from_hours(24))));
        assert!(!backing_off(None));
        let dir = TempDir::new("sudachi-mark-").expect("tmp");
        let mark = dir.path.join("sudachi/x.failed");
        assert!(!recently_failed(Some(&mark)));
        remember(Some(&mark), true);
        assert!(recently_failed(Some(&mark)));
        remember(Some(&mark), false);
        assert!(!recently_failed(Some(&mark)));
    }
}
