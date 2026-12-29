//! The mismatches of the seeds that left the units (`[[retired]]` of the ledger → docs/decisions/template.md#台帳は外した-seed-を-retired-に移し過去のバージョンを残す).

use std::collections::BTreeSet;

use super::is_blob;
use super::ledger::{Retired, Unit};
use super::problems::path_problem;
use crate::msg;

/// The mismatches of the seeds that left the units (`[[retired]]`), in the order of the entries: the form of `path`, a
/// path that a unit still lists or that an earlier entry already has, the form of `replaced_by`, and the blob names (at least
/// one, well formed, not overlapping).
pub(super) fn problems(retired: &[Retired], units: &[Unit]) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for item in retired {
        let path = &item.path;
        if let Some(why) = path_problem(path).or_else(|| {
            path.ends_with('/')
                .then(|| msg!("template_ledger.retired_dir", "ディレクトリでなくファイルのパスで書く"))
        }) {
            out.push(msg!(
                "template_ledger.retired_bad_path",
                "retired の {path} が使えない形（{why}）",
                path = format!("{path:?}"),
                why = why
            ));
            continue;
        }
        if !seen.insert(path.as_str()) {
            out.push(msg!(
                "template_ledger.retired_twice",
                "retired の {path} が 2 回ある",
                path = path
            ));
        }
        if units.iter().any(|unit| unit.covers(path)) {
            out.push(msg!(
                "template_ledger.retired_in_unit",
                "retired の {path} を、単位がまだ paths に挙げている（外した seed だけを retired に置く）",
                path = path
            ));
        }
        if let Some(why) = item.replaced_by.as_deref().and_then(path_problem) {
            out.push(msg!(
                "template_ledger.retired_bad_replacement",
                "retired の {path} の replaced_by が使えない形（{why}）",
                path = path,
                why = why
            ));
        }
        if item.blobs.is_empty() {
            out.push(msg!(
                "template_ledger.retired_no_blobs",
                "retired の {path} の blobs が空（過去のバージョンが無いと、手を入れていないコピーを見分けられない）",
                path = path
            ));
        }
        let mut once = BTreeSet::new();
        for blob in &item.blobs {
            if !is_blob(blob) {
                out.push(msg!(
                    "template_ledger.retired_not_blob",
                    "retired の {path}: {blob} は blob の名前（SHA-1 の 16 進 40 桁）でない",
                    path = path,
                    blob = format!("{blob:?}")
                ));
            } else if !once.insert(blob.as_str()) {
                out.push(msg!(
                    "template_ledger.retired_duplicate_blob",
                    "retired の {path}: {blob} が 2 回ある",
                    path = path,
                    blob = blob
                ));
            }
        }
    }
    out
}
