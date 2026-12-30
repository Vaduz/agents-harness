//! The record of delivered files with git's conflict markers: the record `sync --to` writes in its place, and the files it
//! then no longer deletes (→
//! docs/decisions/sync.md#衝突の印が在る記録は-sync---to-が両側にある項目で書き直し片側だけの項目は消さずに名指しする).
//!
//! The list decides what `sync` deletes, so only the entries on both sides stay. An entry on one side only may be a file
//! the harness placed, or a file the repository has since made its own, and the markers do not tell which.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use super::apply::rewrite_record;
use super::plan::record::read_record;
use crate::{msg, pin};

/// What `sync --to` writes for a record with conflict markers.
pub(super) struct Repair {
    /// The new text of the record: the first side, with the list cut down to the entries on both sides.
    text: String,
    /// The entries on one side only, sorted.
    pub one_sided: Vec<String>,
}

/// The repair of the record of `root`. None if the record has no conflict mark. An error if a side cannot be read, with the
/// reason and what to do; nothing is to be written then.
pub(super) fn plan(root: &Path) -> Option<Result<Repair, String>> {
    if !pin::files::record_has_conflict_mark(root) {
        return None;
    }
    let path = root.join(pin::PATH);
    let planned = fs::read_to_string(&path)
        .map_err(|err| crate::reasons::os_error(&err, &path))
        .and_then(|text| repaired(&text));
    Some(planned.map_err(|why| {
        msg!(
            "sync.record_side_unreadable",
            "{pin_file} に衝突のマーカー（<<<<<<<）があり、片側を読めない（{why}）。何も書いていない（バージョンの固定のファイルも）。{pin_file} を削除してから同じコマンドを実行すると、前に配布したファイルを 1 つも削除せずに書き直す",
            pin_file = pin::PATH,
            why = why
        )
    }))
}

/// The repair of the text of a record with conflict markers, or why it cannot be made.
fn repaired(text: &str) -> Result<Repair, String> {
    let sides = pin::files::conflict_sides(text)
        .ok_or_else(|| msg!("sync.record_marks_unpaired", "衝突のマーカーの対応が取れない"))?;
    let listed = |side: &str| -> Result<BTreeSet<String>, String> {
        let table: toml::Table = side
            .parse()
            .map_err(|err: toml::de::Error| crate::reasons::toml_error(&err, side))?;
        let not_list = || {
            msg!(
                "sync.record_side_not_list",
                "{delivered} が文字列の配列でない",
                delivered = pin::DELIVERED
            )
        };
        match table.get(pin::DELIVERED) {
            None => Ok(BTreeSet::new()),
            Some(toml::Value::Array(items)) => items
                .iter()
                .map(|item| item.as_str().map(str::to_string).ok_or_else(not_list))
                .collect(),
            Some(_) => Err(not_list()),
        }
    };
    let [first, second] = &sides;
    let (ours, theirs) = (listed(first)?, listed(second)?);
    let both: Vec<String> = ours.intersection(&theirs).cloned().collect();
    let written = rewrite_record(first, &both)?;
    // A list in a form sync does not write can come out as something that is not TOML.
    written
        .parse::<toml::Table>()
        .map_err(|err| crate::reasons::toml_error(&err, &written))?;
    Ok(Repair {
        text: written,
        one_sided: ours.symmetric_difference(&theirs).cloned().collect(),
    })
}

impl Repair {
    pub fn write(&self, root: &Path) -> Result<(), String> {
        let path = root.join(pin::PATH);
        fs::write(&path, &self.text).map_err(|err| crate::reasons::os_error(&err, &path))
    }

    /// Whether the record on disk is no longer the one this repair wrote: the sync wrote its own. It writes the record
    /// last, so a sync that ended early leaves this one.
    pub fn replaced(&self, root: &Path) -> bool {
        fs::read_to_string(root.join(pin::PATH)).is_ok_and(|text| text != self.text)
    }

    /// After the sync: names the one-sided entries whose file is still there and that the new record does not list. A file
    /// that the pinned version delivers again is in the record, and is not named.
    pub fn name_left(&self, root: &Path) {
        let recorded: BTreeSet<String> = read_record(root)
            .ok()
            .flatten()
            .unwrap_or_default()
            .into_iter()
            .collect();
        let left: Vec<&String> = self
            .one_sided
            .iter()
            .filter(|rel| !recorded.contains(*rel) && fs::symlink_metadata(root.join(rel)).is_ok())
            .collect();
        if left.is_empty() {
            return;
        }
        println!();
        println!(
            "{}",
            msg!(
                "sync.record_left",
                "記録の片側だけにあったファイルが残っている（{count} 件）。ハーネスが置いたものである可能性がある。sync はこれらを今後削除しない。リポジトリ自身のファイルでなければ、削除して commit する",
                count = left.len()
            )
        );
        for rel in left {
            println!("  {rel}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(rows: &str) -> String {
        format!("# head\nlanguage = \"en\"\ndelivered = [\n  \"a\",\n{rows}]\n")
    }

    #[test]
    fn only_the_entries_on_both_sides_stay() {
        let text = record("<<<<<<< HEAD\n  \"b\",\n  \"d\",\n=======\n  \"c\",\n  \"d\",\n>>>>>>> side\n");
        let repair = repaired(&text).unwrap();
        assert_eq!(repair.text, record("  \"d\",\n"));
        assert_eq!(repair.one_sided, crate::test_support::strings(&["b", "c"]));
    }

    #[test]
    fn a_side_that_cannot_be_read_gives_no_repair() {
        for rows in [
            // Markers that do not pair up.
            "<<<<<<< HEAD\n",
            // One side is not TOML.
            "<<<<<<< HEAD\n  \"b\n=======\n>>>>>>> side\n",
            // One side lists something that is not a path.
            "<<<<<<< HEAD\n  1,\n=======\n>>>>>>> side\n",
        ] {
            assert!(repaired(&record(rows)).is_err(), "{rows:?}");
        }
        assert!(repaired("<<<<<<< a\ndelivered = 1\n=======\n>>>>>>> b\n").is_err());
    }
}
