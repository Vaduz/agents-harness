//! A log of one repository on disk: `<state>/agents-harness/<name>/<repo>/events.jsonl`, appended under a lock, never trimmed, readable by the owner only. The tasks log and the schedule log have this form; the keys of the repositories
//! are the same, so the two can be read side by side. What differs between them is the type of a line (`LogLine`).
//!
//! A reader never creates anything (the lists and the hooks must work where nothing can be written); a writer creates the directories on its first write. A command that decides from the log and then writes takes
//! `hold` once for the whole of it, so two of them cannot both pass the same check.
//!
//! This module reads the machine, so a `core` does not read it.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::marker::PhantomData;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use crate::follow::Follow;
use crate::message::core::tune::LOCK_WAIT;
use crate::message::io::dirs::{Dirs, ensure_private};
use crate::message::io::lock::{self, Lock};

/// What a log needs to know of its lines.
pub trait LogLine: Sized {
    /// The name of the directory of the logs of every repository, beside the messages.
    const DIR: &'static str;

    /// What the lines of a log add up to, for a reader that follows it.
    type State: Default;

    /// The lines of a log's text, oldest first, and how many could not be read.
    fn parse(text: &str) -> (Vec<Self>, usize);

    /// Adds the lines to the state.
    fn fold_into(state: &mut Self::State, lines: &[Self]);

    /// The line as it is written, without its end.
    fn encode(&self) -> String;

    /// The sentence for a log that cannot be opened.
    fn open_failed(path: &Path, err: &std::io::Error) -> String;

    /// The sentence for a log that cannot be written.
    fn write_failed(path: &Path, err: &std::io::Error) -> String;
}

/// The directory of the logs of every repository: beside the messages, outside any clone.
pub fn root<L: LogLine>(dirs: &Dirs) -> PathBuf {
    dirs.beside(L::DIR)
}

/// The log of one repository.
#[derive(Clone, Debug)]
pub struct RepoLog<L> {
    dir: PathBuf,
    line: PhantomData<L>,
}

/// The log, with its lock held.
pub struct Held<'a, L> {
    log: &'a RepoLog<L>,
    lock: Lock,
}

impl<L: LogLine> RepoLog<L> {
    /// The log of the repository whose key is `repo` (the key of `worker_clone::repo_key`).
    pub fn of(dirs: &Dirs, repo: &str) -> RepoLog<L> {
        RepoLog::at(&root::<L>(dirs).join(repo))
    }

    /// The log in the directory `dir`.
    pub fn at(dir: &Path) -> RepoLog<L> {
        RepoLog {
            dir: dir.to_path_buf(),
            line: PhantomData,
        }
    }

    fn file(&self) -> PathBuf {
        self.dir.join("events.jsonl")
    }

    /// The lines oldest first and the number of lines that could not be read. A log that does not exist is an empty one.
    pub fn read(&self) -> (Vec<L>, usize) {
        fs::read_to_string(self.file()).map_or((Vec::new(), 0), |text| L::parse(&text))
    }

    /// What `fold_into` of the whole log gives, brought up to date by reading only the lines appended since `follow` last looked (`follow`; the lock is not taken, as `read` does not). Returns it and whether it may have changed.
    pub fn follow<'a>(&self, follow: &'a mut Follow<L::State>) -> (&'a L::State, bool) {
        follow.refresh(&self.file(), |state, text| L::fold_into(state, &L::parse(text).0))
    }

    /// Takes the lock (making the directory when it is missing).
    pub fn hold(&self) -> Result<Held<'_, L>, String> {
        if let Some(root) = self.dir.parent() {
            ensure_private(root)?;
        }
        ensure_private(&self.dir)?;
        let lock = lock::acquire(&self.dir.join("events.lock"), LOCK_WAIT)?;
        Ok(Held { log: self, lock })
    }
}

impl<L: LogLine> Held<'_, L> {
    /// The lock alone, for a caller that moves or replaces the file and appends nothing.
    pub fn into_lock(self) -> Lock {
        self.lock
    }

    /// The directory of the log, for what is kept beside it.
    pub fn dir(&self) -> &Path {
        &self.log.dir
    }

    /// Appends one line.
    pub fn append(&self, line: &L) -> Result<(), String> {
        let path = self.log.file();
        let text = format!("{}\n", line.encode());
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .open(&path)
            .map_err(|err| L::open_failed(&path, &err))?;
        file.write_all(text.as_bytes())
            .map_err(|err| L::write_failed(&path, &err))
    }

    /// The lines now (the lock is held, so what is read is what the next append follows).
    pub fn read(&self) -> (Vec<L>, usize) {
        self.log.read()
    }
}
