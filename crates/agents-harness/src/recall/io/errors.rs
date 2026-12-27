//! What went wrong when saving, kept in one file for every repository: a failure never stops a session, but it must be findable afterwards (→ docs/decisions/recall.md#保管は前に読んだ位置より後ろだけを読み書く側の失敗で止めない).
//!
//! One JSON line each: the time, the session and the reason. The file is cut to its newer half when it passes a megabyte, so a failure that repeats at every Stop cannot fill the disk.

use std::fs;
use std::path::Path;

use serde_json::{Value, json};

use super::store::append;
use crate::iso;
use crate::message::io::dirs::ensure_private;
use crate::message::io::store::write_private;

/// The size above which the file is cut.
const LIMIT: u64 = 1024 * 1024;

/// Adds one failure. Whatever goes wrong while writing it is given up on: this is the last place a failure can be told.
pub fn record(file: &Path, now_ms: i64, ident: &str, reason: &str) {
    let Some(dir) = file.parent() else {
        return;
    };
    if ensure_private(dir).is_err() {
        return;
    }
    if fs::metadata(file).is_ok_and(|meta| meta.len() > LIMIT) {
        cut(file);
    }
    let line = json!({"t": iso::format(now_ms), "ident": ident, "reason": reason});
    let _ = append(file, &format!("{line}\n"));
}

/// Keeps the newer half of the file's lines.
fn cut(file: &Path) {
    let Ok(text) = fs::read_to_string(file) else {
        return;
    };
    let lines: Vec<&str> = text.lines().collect();
    let kept = lines[lines.len() / 2..].join("\n");
    let _ = write_private(file, format!("{kept}\n").as_bytes());
}

/// How many failures the file keeps, and the last one: (the time, the session, the reason).
pub fn summary(file: &Path) -> (usize, Option<(String, String, String)>) {
    let text = fs::read_to_string(file).unwrap_or_default();
    let rows: Vec<Value> = text
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect();
    let field = |row: &Value, name: &str| row.get(name).and_then(Value::as_str).unwrap_or("").to_string();
    let last = rows
        .last()
        .map(|row| (field(row, "t"), field(row, "ident"), field(row, "reason")));
    (rows.len(), last)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;

    #[test]
    fn a_failure_is_kept_and_told_and_the_file_is_cut_when_it_grows_too_big() {
        let scratch = TempDir::new("agents-harness-recall-errors-").unwrap();
        let file = scratch.path.join("recall").join("errors.jsonl");
        assert_eq!(summary(&file), (0, None));
        record(&file, 0, "claude-aaaa", "first");
        record(&file, 1000, "codex-bbbb", "second");
        let (count, last) = summary(&file);
        assert_eq!(count, 2);
        assert_eq!(
            last,
            Some((
                "1970-01-01T00:00:01.000Z".to_string(),
                "codex-bbbb".to_string(),
                "second".to_string()
            ))
        );
        // Failing: a file past the limit is cut to its newer half before the next line is added.
        let filler = format!("{}\n", json!({"t": "x", "ident": "i", "reason": "r".repeat(1000)}));
        fs::write(&file, filler.repeat(1100)).unwrap();
        record(&file, 2000, "claude-cccc", "newest");
        let (count, last) = summary(&file);
        assert!(count < 700, "{count}");
        assert_eq!(last.map(|row| row.2), Some("newest".to_string()));
    }
}
