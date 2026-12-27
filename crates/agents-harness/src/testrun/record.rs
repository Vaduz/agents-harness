//! What `cargo test` gives one test executable, written down instead of running it. The harness is named as the target runner of `cargo test`
//! (`harness __test-record <dir> <executable> [args...]`), so cargo starts it where it would start the test executable, with the same working directory and
//! environment. The record holds that environment, which can hold secrets of the session: it is written only under a private temporary directory, readable by
//! the owner alone, and removed with it.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{self, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

const SUFFIX: &str = "rec";

#[derive(Debug, PartialEq, Eq)]
pub struct Record {
    pub executable: PathBuf,
    pub args: Vec<OsString>,
    pub cwd: PathBuf,
    pub env: Vec<(OsString, OsString)>,
}

/// The fields, separated by NUL (which none of them can hold): the working directory, the executable, the number of arguments, the arguments, `KEY=VALUE`....
fn encode(record: &Record) -> Vec<u8> {
    let count = record.args.len().to_string();
    let mut fields: Vec<Vec<u8>> = vec![
        record.cwd.as_os_str().as_bytes().to_vec(),
        record.executable.as_os_str().as_bytes().to_vec(),
        count.into_bytes(),
    ];
    fields.extend(record.args.iter().map(|arg| arg.as_bytes().to_vec()));
    fields.extend(
        record
            .env
            .iter()
            .map(|(key, value)| [key.as_bytes(), b"=", value.as_bytes()].concat()),
    );
    fields.join(&0)
}

fn decode(bytes: &[u8]) -> Option<Record> {
    let mut fields = bytes.split(|byte| *byte == 0);
    let os = |field: &[u8]| OsString::from_vec(field.to_vec());
    let cwd = PathBuf::from(os(fields.next()?));
    let executable = PathBuf::from(os(fields.next()?));
    let count: usize = std::str::from_utf8(fields.next()?).ok()?.parse().ok()?;
    let args: Vec<OsString> = fields.by_ref().take(count).map(os).collect();
    let env = fields
        .filter_map(|field| {
            // A name may start with `=` but holds no other one.
            let at = 1 + field.get(1..)?.iter().position(|byte| *byte == b'=')?;
            Some((os(&field[..at]), os(&field[at + 1..])))
        })
        .collect();
    (args.len() == count).then_some(Record {
        executable,
        args,
        cwd,
        env,
    })
}

/// Writes the record of this process into `dir`, as the runner that cargo started for `executable`.
fn write(dir: &Path, executable: &OsStr, args: &[String]) -> io::Result<()> {
    let record = Record {
        executable: PathBuf::from(executable),
        args: args.iter().map(OsString::from).collect(),
        cwd: std::env::current_dir()?,
        env: std::env::vars_os().collect(),
    };
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(dir.join(format!("{}.{SUFFIX}", std::process::id())))?;
    file.write_all(&encode(&record))
}

/// `harness __test-record <dir> <executable> [args...]`. Exit 0, so that cargo goes on to the next executable.
pub fn command(args: &[String]) -> i32 {
    let [dir, executable, rest @ ..] = args else {
        return 2;
    };
    match write(Path::new(dir), OsStr::new(executable), rest) {
        Ok(()) => 0,
        Err(err) => {
            eprintln!("__test-record: {err}");
            1
        }
    }
}

/// The records in `dir`.
pub fn read_all(dir: &Path) -> io::Result<Vec<Record>> {
    let mut records = Vec::new();
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.extension().is_some_and(|extension| extension == SUFFIX) {
            let record = decode(&fs::read(&path)?).ok_or_else(|| io::Error::other(path.display().to_string()))?;
            records.push(record);
        }
    }
    Ok(records)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_reads_back_as_written_and_a_cut_one_does_not() {
        let record = Record {
            executable: "/t/it-0".into(),
            args: vec!["--quiet".into(), "".into()],
            cwd: "/a b".into(),
            env: vec![("K".into(), "a=b\nc".into()), ("E".into(), "".into())],
        };
        assert_eq!(decode(&encode(&record)), Some(record));
        assert_eq!(decode(b"/a\0/t/it\x002\0only-one"), None);
        assert_eq!(decode(b"/a"), None);
    }
}
