//! Passes a child process's standard input from a temporary file instead of a pipe
//! (→ docs/decisions/architecture.md#子の標準入力にはパイプでなく一時ファイルを開いて渡す).
//!
//! The harness restores SIGPIPE to its default handling (receiving it ends the whole process) (main.rs. So that `| head` ends silently).
//! Because of this, if the parent writes to a pipe after the child has ended without reading standard input, the write does not return as EPIPE, and the parent ends silently on
//! SIGPIPE. If the content is written to a temporary file first and that file becomes the child's standard input, the parent never writes to the child, so
//! neither SIGPIPE nor EPIPE occurs whether or not the child reads. A pipe also cannot clog on a large input.
//!
//! The temporary file is unlinked while still open after it is written. The child reads from the inherited fd, and the content disappears once both are closed.

use std::fs::{self, File, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// An unnamed file with `bytes` as its content (rewound to the start).
fn file_with(bytes: &[u8]) -> std::io::Result<File> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos());
    let count = COUNTER.fetch_add(1, Ordering::SeqCst);
    let path: PathBuf =
        std::env::temp_dir().join(format!("agents-harness-stdin-{}-{nanos}-{count}", std::process::id()));
    file_at(&path, bytes)
}

/// A file where `bytes` is written to `path`, opened, and unlinked while still open (rewound to the start).
fn file_at(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<File> {
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    let written = file
        .write_all(bytes)
        .and_then(|()| file.seek(SeekFrom::Start(0)).map(|_| ()));
    // Unlink while open (the child reads from the fd). Even if the write fails, unlink first and then return the error.
    let _ = fs::remove_file(path);
    written.map(|()| file)
}

/// The child's standard input, with `bytes` as its content.
pub fn stdin_with(bytes: &[u8]) -> std::io::Result<Stdio> {
    file_with(bytes).map(Stdio::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    /// The child can read the content as is.
    #[test]
    fn child_reads_the_content() {
        let out = Command::new("cat")
            .stdin(stdin_with(b"a\nb\n").unwrap())
            .output()
            .unwrap();
        assert_eq!(out.stdout, b"a\nb\n");
    }

    /// Even with content over the pipe capacity (64KB), or a child that ends without reading, the parent does not write, so it does not block and no error occurs.
    #[test]
    fn large_content_and_a_child_that_does_not_read() {
        let big = vec![b'x'; 1 << 20];
        let out = Command::new("wc")
            .arg("-c")
            .stdin(stdin_with(&big).unwrap())
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), (1 << 20).to_string());
        let out = Command::new("sh")
            .args(["-c", "exit 3"])
            .stdin(stdin_with(&big).unwrap())
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(3));
    }

    /// The temporary file leaves no name (unlinked while open). It can be read from the open fd.
    #[test]
    fn leaves_no_file_behind() {
        use std::io::Read;
        use std::os::unix::fs::PermissionsExt;
        let path = std::env::temp_dir().join(format!("agents-harness-stdin-probe-{}", std::process::id()));
        let mut file = file_at(&path, b"probe").unwrap();
        // Only the owner could open it while it had a name.
        assert_eq!(file.metadata().unwrap().permissions().mode() & 0o077, 0);
        assert!(!path.exists(), "a temporary file remains: {}", path.display());
        let mut text = String::new();
        file.read_to_string(&mut text).unwrap();
        assert_eq!(text, "probe");
    }
}
