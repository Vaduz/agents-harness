//! The side of the pinned version: handing over to the sync of that version, and refusing to deliver the bundle of another
//! version.

use std::path::Path;

use crate::agents::{pinned, template};
use crate::{msg, pin};

/// If the executable in the pinned version's location differs from the executable that is running now, hand over to that
/// sync (→ docs/decisions/sync.md#sync---to-は固定したバージョンのコードで届け直す). Returns the exit
/// code of that sync, or None if it did not hand over.
///
/// This is so that the files of the pinned version are delivered by the code of that version. Whether they are the same is
/// decided by comparing the executable in the location with the running executable, not by the version string
/// (`pin::exe::runs_from`). `version` is the pinned version just written. The hand-over target is launched as a child process
/// (stdin and stdout are inherited; `before` is called just before the launch, so the caller can say on stdout whose
/// lines follow) with PYTHONPATH removed (→
/// docs/decisions/sync.md#起動する-package-から呼び出し元の-pythonpath-を外す). Called by sync --to and init.
pub fn handover(root: &Path, version: &str, before: impl FnOnce()) -> Option<i32> {
    let place = match pin::mise::where_place(root, version) {
        Ok(place) => place,
        Err(why) => {
            eprintln!(
                "{}",
                msg!(
                    "sync.no_pinned_place",
                    "固定したバージョンのインストール先を取得できない（{why}）。実行中のハーネスのファイルを配布する",
                    why = why
                )
            );
            return None;
        }
    };
    if pin::exe::runs_from(&place) {
        return None;
    }
    before();
    let launched = pinned::launch(root, &place, &["sync"], |name| {
        msg!(
            "sync.handover",
            "固定したバージョン（{name}）の sync で、ハーネスのファイルとフックの設定を一致させる",
            name = name
        )
    });
    let exe = launched.exe;
    match launched.status {
        Ok(status) => Some(status.code().unwrap_or(1)),
        Err(err) => {
            eprintln!(
                "{}",
                msg!(
                    "sync.handover_failed",
                    "固定したバージョンの sync を起動できない: {why}",
                    why = crate::reasons::os_error(&err, &exe)
                )
            );
            Some(1)
        }
    }
}

/// If the pin file has a conflict mark, print the conflict and the ways out, and stop: the pin is not decided, and a sync
/// would stage the file with the markers in it, which git takes as resolved (→
/// docs/decisions/sync.md#固定のファイルに衝突の印が在る-clone-では素の-sync-と-init-は何も書かず止まる). Returns the exit code (2) when it
/// stopped. It stops even with `--check`.
pub fn refuse_conflicted_pin(root: &Path) -> Option<i32> {
    if !pin::files::has_conflict_mark(root) {
        return None;
    }
    eprintln!(
        "{}",
        msg!(
            "sync.pin_conflict",
            "バージョンの固定のファイル（{conf_d}）に衝突のマーカー（<<<<<<<）があるので、何も書かず、ステージもしない。{ways}",
            conf_d = pin::CONF_D,
            ways = pin::files::conflict_ways(root, pin::files::Marked::Pin)
        )
    );
    Some(2)
}

/// The same for the record of delivered files: what to delete cannot be decided from it (→
/// docs/decisions/sync.md#衝突の印が在る記録は-sync---to-が両側にある項目で書き直し片側だけの項目は消さずに名指しする). `sync --to`
/// writes it anew.
pub fn refuse_conflicted_record(root: &Path) -> Option<i32> {
    if !pin::files::record_has_conflict_mark(root) {
        return None;
    }
    eprintln!(
        "{}",
        msg!(
            "sync.record_conflict",
            "前に配布した一覧のファイル（{pin_file}）に衝突のマーカー（<<<<<<<）があるので、何も書かず、ステージもしない。{ways}",
            pin_file = pin::PATH,
            ways = pin::files::conflict_ways(root, pin::files::Marked::Record)
        )
    );
    Some(2)
}

/// If the running version differs from the version pinned in conf.d, print the reason and the fix, and stop (→
/// docs/decisions/sync.md#素の-sync-は固定したバージョンと違う実行ファイルでは何も書かず止める). Returns the exit
/// code (2) when it stopped. It stops even with `--check`.
///
/// Delivering the bundle of a different version makes the next sync --check, run through the pinned version's bootstrap,
/// report that difference (the form of running an executable newer than the pin directly in a derived clone). Versions are
/// normalized with `pin::version::tag_form` before comparing. A clone without a pin (no conf.d, or an empty version line) is
/// not checked.
///
/// Even if the version string in conf.d differs, it passes when the executable in the pinned version's location (the one the
/// bootstrap launches; the location is looked up by giving the conf.d version explicitly, as the bootstrap does) reports the
/// running version (`pin::exe::place_version`; if the running executable is the one in that location, it passes without
/// launching). What gets delivered is then the same bundle as when delivering through the bootstrap. In production the
/// version in the location matches the tag, so the result is the same as the string comparison. The decision table puts one
/// build in a location of a fake version to test the hand-over of init and `sync --to`, and a build that reports a different
/// version cannot be made, so a string-only comparison would stop that hand-over. Checking only whether it is the executable
/// in the location (`pin::exe::runs_from`) is not enough because the harness-only `--package-dir` places in the location an sh
/// that hands over to the built executable by exec (after the exec, the running executable is no longer the one in the
/// location). The form is a decision of the Organizer (2026-10-04). mise and the executable in the location are launched
/// only when the strings differ. The `--to` path is not checked (the sync it hands over to passes through here, and the
/// route where the executable in the location delivers on the spot needs no check).
pub(super) fn refuse_other_version(root: &Path) -> Option<i32> {
    let fixed = pin::version::tag_form(&pin::files::read_version(root).filter(|fixed| !fixed.is_empty())?);
    let running = template::source::running_version();
    let placed_running = || {
        pin::mise::where_place(root, "")
            .is_ok_and(|place| pin::version::tag_form(&pin::exe::place_version(&place)) == running)
    };
    if fixed == running || placed_running() {
        return None;
    }
    eprintln!("{}", mismatch(&running, &fixed));
    Some(2)
}

/// Why a plain sync stops when the running version is not the pinned one. A prerelease running version is not offered as
/// the new pin, because `sync --to` refuses it.
fn mismatch(running: &str, fixed: &str) -> String {
    if pin::version::prerelease_refusal(running).is_none() {
        msg!(
            "sync.version_mismatch",
            "実行中のバージョン（{running}）が固定したバージョン（{fixed}）と違うので、何も書かない（違うバージョンのファイルを配布すると、固定したバージョンの sync --check で差が出る）。固定したバージョンで配布するなら harness sync --to {fixed}、固定するバージョンを実行中のものに替えるなら harness sync --to {running} を実行する",
            running = running,
            fixed = fixed
        )
    } else {
        msg!(
            "sync.version_mismatch_prerelease",
            "実行中のバージョン（{running}）が固定したバージョン（{fixed}）と違うので、何も書かない（違うバージョンのファイルを配布すると、固定したバージョンの sync --check で差が出る）。固定したバージョンで配布するには harness sync --to {fixed} を実行する（実行中の prerelease のバージョンは固定できない）",
            running = running,
            fixed = fixed
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_prerelease_running_version_is_not_offered_as_the_new_pin() {
        // Passing example: a release can become the pin.
        let text = mismatch("v1.1.0", "v1.0.0");
        assert!(
            text.contains("sync --to v1.0.0") && text.contains("sync --to v1.1.0"),
            "{text}"
        );
        // Failing example: a prerelease cannot, so only the pinned version is offered.
        let text = mismatch("v1.1.0-rc.1", "v1.0.0");
        assert!(
            text.contains("sync --to v1.0.0") && !text.contains("sync --to v1.1.0-rc.1"),
            "{text}"
        );
    }
}
