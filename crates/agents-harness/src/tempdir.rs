//! Temporary directories (moved out of agents/template/git.rs, where devtools, data and doctor also reached for it →
//! docs/decisions/architecture.md#子プロセスの-runner一時ディレクトリgit-の包みは-crate-直下に-1-本).
//!
//! One implementation for every place that needs a scratch directory: the name is unique, the directory is created with mode
//! 0700, and it is removed with its contents on drop unless `keep` is called.

use std::env;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// A temporary directory that is deleted with its contents on drop. It is placed under `env::temp_dir()` (TMPDIR), and the name is `prefix` plus a unique
/// suffix. The tempfile crate is not used.
pub struct TempDir {
    pub path: PathBuf,
    kept: bool,
}

impl TempDir {
    /// Creates a temporary directory (mode 0700, same as Python's `mkdtemp`).
    pub fn new(prefix: &str) -> io::Result<TempDir> {
        let mut base = env::temp_dir();
        if base.is_relative() {
            base = env::current_dir()?.join(base);
        }
        let mut last = io::Error::other("一時ディレクトリの名前が決まらない");
        for _ in 0..100 {
            let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
            let count = COUNTER.fetch_add(1, Ordering::SeqCst);
            let path = base.join(format!("{prefix}{:x}{nanos:x}{count:x}", std::process::id()));
            let mut builder = fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            match builder.create(&path) {
                Ok(()) => return Ok(TempDir { path, kept: false }),
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => last = err,
                Err(err) => return Err(err),
            }
        }
        Err(last)
    }

    /// Replaces `path` with its canonical form (symbolic links in the temporary root resolved), for callers that compare the
    /// path with a path another process reports. On failure `path` is left as it was.
    pub fn resolve(&mut self) -> io::Result<()> {
        self.path = self.path.canonicalize()?;
        Ok(())
    }

    /// Gives up the removal on drop and returns the path (for a `--keep` option that leaves the directory for inspection).
    pub fn keep(mut self) -> PathBuf {
        self.kept = true;
        self.path.clone()
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        if !self.kept {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}
