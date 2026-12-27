//! The recent part of the events log, kept up to date for the screen: read once from the end of the files backwards, then only what was appended.
//!
//! The screen asks for the log at every sample for as long as the watch lives, so reading a month file from its head each time would cost its whole size every few seconds. Instead the first read goes back from the end of
//! the newest file in chunks, and stops at the first line older than the look-back (or at the start of the file, or when the byte budget is spent), and each later read looks at the size of the file and reads only the bytes
//! after where it stopped. A month file is only ever appended to, so a file that became smaller (replaced) is read again as a new one. When the newest file begins inside the look-back, the file of the month before it is read the same way,
//! with what is left of the budget. A reader never creates anything.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use crate::events::core::months;
use crate::events::core::record::{Record, parse_lines};
use crate::events::io::store::month_files;
use crate::iso::DAY_MS;

/// How far back the screen looks: 7 days, the longest window it draws, and a day more so that the value in force at the start of the window is known.
pub const LOOKBACK_MS: i64 = 8 * DAY_MS;

/// The most bytes the first read takes from the files: 8 MiB. 8 days of two busy sessions are about 2.8 MB (350 KB a day, measured), so this is about three times that: six busy sessions fit, and with more the oldest part
/// is not read and the screen draws it as "no record".
pub const BUDGET_BYTES: u64 = 8 * 1024 * 1024;

const CHUNK: u64 = 256 * 1024;

/// What is known of one file: how far it has been read (just after a line end) and the lines read, in the order written.
#[derive(Default)]
struct Part {
    offset: u64,
    records: Vec<Record>,
    /// Whether the file goes back as far as the look-back (it held a line older than the cutoff when it was first read).
    reached: bool,
}

/// The recent lines of the log, and the means to bring them up to date.
pub struct Tail {
    dir: PathBuf,
    lookback_ms: i64,
    budget: u64,
    parts: BTreeMap<String, Part>,
    merged: Vec<Record>,
    bytes_read: u64,
}

impl Tail {
    /// A tail of the directory with the look-back and the byte budget of the screen.
    pub fn new(dir: &Path) -> Tail {
        Tail::with_limits(dir, LOOKBACK_MS, BUDGET_BYTES)
    }

    pub fn with_limits(dir: &Path, lookback_ms: i64, budget: u64) -> Tail {
        Tail {
            dir: dir.to_path_buf(),
            lookback_ms,
            budget,
            parts: BTreeMap::new(),
            merged: Vec::new(),
            bytes_read: 0,
        }
    }

    /// How many bytes have been read from the files so far.
    #[cfg(test)]
    pub fn bytes_read(&self) -> u64 {
        self.bytes_read
    }

    /// Brings the lines up to date at `now_ms` and returns the ones since the look-back, in the order of their times.
    pub fn refresh(&mut self, now_ms: i64) -> &[Record] {
        let cutoff = now_ms.saturating_sub(self.lookback_ms);
        let names: Vec<String> = month_files(&self.dir)
            .into_iter()
            .filter(|name| {
                months::month_end_ms_of(name).is_some_and(|end| end > cutoff)
                    && months::month_start_ms(name).is_some_and(|start| start <= now_ms)
            })
            .collect();
        let mut changed = self.parts.len() != names.len() || self.parts.keys().any(|name| !names.contains(name));
        self.parts.retain(|name, _| names.contains(name));
        let mut budget = self.budget;
        let mut covered = false;
        for name in names.iter().rev() {
            let path = self.dir.join(name);
            let size = std::fs::metadata(&path).map_or(0, |meta| meta.len());
            let known = self.parts.get(name).map(|part| part.offset);
            match known {
                Some(offset) if size == offset => {
                    covered |= self.parts[name].reached;
                }
                Some(offset) if size > offset => {
                    let (records, end, read) = read_forward(&path, offset, size);
                    self.bytes_read += read;
                    changed |= !records.is_empty();
                    if let Some(part) = self.parts.get_mut(name) {
                        part.offset = end;
                        part.records.extend(records);
                        covered |= part.reached;
                    }
                }
                // A file that became smaller was replaced; one that is new is read from its end. A file older than the one that reached the look-back is not needed.
                _ => {
                    if known.is_none() && covered {
                        continue;
                    }
                    let back = read_back(&path, cutoff, &mut budget);
                    self.bytes_read += back.read;
                    covered |= back.reached;
                    changed = true;
                    self.parts.insert(
                        name.clone(),
                        Part {
                            offset: back.end,
                            records: back.records,
                            reached: back.reached,
                        },
                    );
                }
            }
        }
        for part in self.parts.values_mut() {
            let old = part.records.partition_point(|record| record.at_ms < cutoff);
            if old > 0 {
                part.records.drain(..old);
                changed = true;
            }
        }
        if changed {
            self.merged = self
                .parts
                .values()
                .flat_map(|part| part.records.iter().cloned())
                .collect();
            self.merged.sort_by_key(|record| record.at_ms);
        }
        &self.merged
    }
}

/// What a read from the end got.
struct Back {
    records: Vec<Record>,
    /// Just after the last line end that was read.
    end: u64,
    read: u64,
    /// Whether a line older than the cutoff was seen: whether the file goes back as far as the look-back.
    reached: bool,
}

/// The time of the first whole line of `bytes`, which begin at `at_start` of the file: the first line when it begins the file, else the one after the first line end.
fn first_line_time(bytes: &[u8], at_start: u64) -> Option<i64> {
    let from = if at_start == 0 {
        0
    } else {
        bytes.iter().position(|b| *b == b'\n')? + 1
    };
    let rest = &bytes[from..];
    let line = &rest[..rest.iter().position(|b| *b == b'\n')?];
    parse_lines(&String::from_utf8_lossy(line))
        .0
        .first()
        .map(|record| record.at_ms)
}

fn read_back(path: &Path, cutoff: i64, budget: &mut u64) -> Back {
    let nothing = Back {
        records: Vec::new(),
        end: 0,
        read: 0,
        reached: false,
    };
    let Ok(mut file) = File::open(path) else {
        return nothing;
    };
    let Ok(size) = file.metadata().map(|meta| meta.len()) else {
        return nothing;
    };
    let mut chunks: Vec<Vec<u8>> = Vec::new();
    let (mut start, mut read, mut reached) = (size, 0u64, false);
    while start > 0 && *budget > 0 && !reached {
        let take = CHUNK.min(start).min(*budget);
        start -= take;
        *budget -= take;
        let mut chunk = vec![0u8; take as usize];
        if file.seek(SeekFrom::Start(start)).is_err() || file.read_exact(&mut chunk).is_err() {
            return nothing;
        }
        read += take;
        reached = first_line_time(&chunk, start).is_some_and(|at| at < cutoff);
        chunks.push(chunk);
    }
    chunks.reverse();
    let bytes = chunks.concat();
    // The bytes begin in the middle of a line unless they begin the file, and end in the middle of one while a writer is writing it: only whole lines are taken.
    let head = if start == 0 {
        0
    } else {
        bytes.iter().position(|b| *b == b'\n').map_or(bytes.len(), |at| at + 1)
    };
    let tail = bytes
        .iter()
        .rposition(|b| *b == b'\n')
        .map_or(head, |at| at + 1)
        .max(head);
    let text = String::from_utf8_lossy(&bytes[head..tail]);
    let mut records = parse_lines(&text).0;
    reached |= start == 0 && records.first().is_some_and(|first| first.at_ms < cutoff);
    records.retain(|record| record.at_ms >= cutoff);
    Back {
        records,
        end: start + tail as u64,
        read,
        reached,
    }
}

/// The lines between `offset` and `size`, how far they were read (after the last line end), and how many bytes were read. A line the writer has not finished is left for the next read.
fn read_forward(path: &Path, offset: u64, size: u64) -> (Vec<Record>, u64, u64) {
    let Ok(mut file) = File::open(path) else {
        return (Vec::new(), offset, 0);
    };
    let mut bytes = vec![0u8; (size - offset) as usize];
    if file.seek(SeekFrom::Start(offset)).is_err() || file.read_exact(&mut bytes).is_err() {
        return (Vec::new(), offset, 0);
    }
    let whole = bytes.iter().rposition(|b| *b == b'\n').map_or(0, |at| at + 1);
    let records = parse_lines(&String::from_utf8_lossy(&bytes[..whole])).0;
    (records, offset + whole as u64, bytes.len() as u64)
}

#[cfg(test)]
mod tests;
