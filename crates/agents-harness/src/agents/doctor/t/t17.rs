//! T17: whether the `harness` that a session types by name is the one this clone calls for.

use crate::agents::doctor::conditions::words::Arg;
use std::path::Path;

use crate::agents::doctor::common::install::{env_remediation, harness_install};
use crate::agents::doctor::conditions::conds::{Conds, Outcome};
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Exc, Per, Reach as WhenReached, fixed_pass};
use crate::agents::doctor::row::{NOT_CHECKED, Row, skipped};
use crate::config::repo_root;
use crate::here;
use crate::msg_in;
use crate::pin;
use crate::pin::handover::{self, Target};
use crate::pyjson::value::Json as J;

fn unreadable_reason(lang: crate::i18n::Lang, reason: &str) -> String {
    msg_in!(
        lang,
        "doctor.t17.cond.unreadable",
        "PATH の harness が見つからないか、バージョンを読めない（{reason}）",
        reason = reason
    )
}

/// The condition of the invocation cell: the `harness` found on `PATH` could be found and its version read. A different version is a note and not a failure: it is a fact
/// about the session's `PATH`, not a defect of the clone, and it must not stop a commit or a Release made in that session.
static PATH_READ: Decl = Decl {
    id: "path.examined",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t17.cond.examined",
            "PATH の harness のバージョンを読める（固定したバージョンと違うことは注で示し、fail にしない）"
        )
    },
    exceptions: &[Exc {
        name: "unreadable",
        outcome: Outcome::NotChecked,
        arg: Arg::Reason,
        reason: unreadable_reason,
    }],
    reach: WhenReached::Always,
};

// The check reads the process's own environment and runs `--version` of one executable, so the settings and the installed cell have nothing to check.
static CONFIGURED_FIXED: Decl = fixed_pass("configured.fixed", "configured", &[]);
static INSTALLED_FIXED: Decl = fixed_pass("installed.fixed", "installed", &[]);

/// The declarations of T17, in the order they are shown.
pub static DECLS: &[&Decl] = &[&CONFIGURED_FIXED, &INSTALLED_FIXED, &PATH_READ];

/// What the check found about the `harness` on `PATH`.
#[derive(Debug, PartialEq, Eq)]
enum Reading {
    /// It could not be found, or its version could not be read (the reason).
    Unreadable(String),
    /// It is the executable this clone calls for.
    Fine,
    /// It differs: the executable, its version, the pinned version, and the bootstrap that a command is handed over to.
    Differs {
        running: String,
        version: String,
        fixed: String,
        entry: String,
    },
}

/// The conditions and the note, from the reading. Pure, so the table of cases can cover every reading without a second executable.
fn judge(reading: &Reading) -> (Conds, Option<String>) {
    let mut conds = Conds::new(DECLS);
    conds.check(&CONFIGURED_FIXED, "", true);
    conds.check(&INSTALLED_FIXED, "", true);
    match reading {
        Reading::Unreadable(reason) => {
            conds.put_exc(&PATH_READ, "", "unreadable", reason);
            (conds, None)
        }
        Reading::Fine => {
            conds.check(&PATH_READ, "", true);
            (conds, None)
        }
        Reading::Differs {
            running,
            version,
            fixed,
            entry,
        } => {
            conds.check(&PATH_READ, "", true);
            let note = crate::msg!(
                "doctor.t17.note",
                "名前で実行する harness（{running}、{version}）は、この clone の固定したバージョン（{fixed}）と違う。引き継ぎ機能のあるバージョンは、実行したサブコマンドを {entry} へ引き継ぐ。その機能が無い古いバージョンは、古い実行ファイルのまま動く。セッションの PATH に古いバージョンのディレクトリが残っているので、セッションを再起動する（{entry} restart --resume）。それまでは {entry} <サブコマンド> の形で実行する",
                running = running,
                version = version,
                fixed = fixed,
                entry = entry
            );
            (conds, Some(note))
        }
    }
}

/// The version that `exe` answers to `--version` (`agents-harness <version>`). None if it cannot be run or answers otherwise.
fn version_of(exe: &Path, root: &Path) -> Option<String> {
    if pin::exe::current_exe().is_some_and(|current| current == exe) {
        return Some(env!("CARGO_PKG_VERSION").to_string());
    }
    pin::exe::reported_version(exe, root)
}

/// The reading for the `harness` found on `PATH`, in the derived repository at `root`.
fn read(root: &Path, fixed: &str) -> Reading {
    let Some(exe) = pin::exe::which("harness").and_then(|path| path.canonicalize().ok()) else {
        return Reading::Unreadable(crate::msg!("doctor.t17.none", "PATH に harness が無い"));
    };
    let Some(version) = version_of(&exe, root) else {
        return Reading::Unreadable(crate::msg!(
            "doctor.t17.no_version",
            "{exe} の --version を読めない",
            exe = exe.display()
        ));
    };
    match handover::decide(Some("doctor"), false, root, Some(&exe), &version) {
        Some((Target::Pinned(_), entry)) => Reading::Differs {
            running: exe.display().to_string(),
            version,
            fixed: fixed.to_string(),
            entry: entry.strip_prefix(root).unwrap_or(&entry).display().to_string(),
        },
        _ => Reading::Fine,
    }
}

/// T17: whether the `harness` found on `PATH` is the executable of the pinned version. It reads only (it runs `--version` of one executable). It is `skipped` where no
/// pinned version can be read (the harness repository hands a command over to the build under `target/`, and a clone without the harness has nothing to compare with).
pub fn check_t17() -> Vec<Row> {
    let origin = here!("check_t17");
    let root = repo_root::root();
    let fixed = pin::files::read_version(root).filter(|fixed| !fixed.is_empty());
    let Some(fixed) = fixed.filter(|_| !repo_root::declares_harness(root)) else {
        // A pin file with conflict markers holds a pin that cannot be read: say so, in the words of the items that need the pinned version.
        let reason = if pin::files::has_conflict_mark(root) && !repo_root::declares_harness(root) {
            env_remediation(&harness_install().problems)
        } else {
            crate::msg!(
                "doctor.t17.not_pinned",
                "バージョンを固定した派生リポジトリではない（ハーネスのリポジトリか、固定が無い）"
            )
        };
        return vec![skipped("T17", &reason, None, origin)];
    };
    let reading = read(root, &fixed);
    let (conds, note) = judge(&reading);
    let mut evidence = J::obj();
    evidence.set("pinned", fixed.as_str());
    match &reading {
        Reading::Unreadable(reason) => {
            evidence.entry(NOT_CHECKED).set("invocation", reason.as_str());
        }
        Reading::Fine => {
            evidence.set("differs", false);
        }
        Reading::Differs {
            running,
            version,
            entry,
            ..
        } => {
            evidence
                .set("differs", true)
                .set("executable", running.as_str())
                .set("version", version.as_str())
                .set("handedOverTo", entry.as_str());
        }
    }
    vec![
        Row::new("T17", origin)
            .judged(conds)
            .evidence(evidence)
            .remediation(note.unwrap_or_default()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::doctor::row::{PASS, UNCHECKED};

    fn cells(conds: &Conds) -> [crate::agents::doctor::row::Verdict; 3] {
        [
            conds.verdict("configured"),
            conds.verdict("installed"),
            conds.verdict("invocation"),
        ]
    }

    #[test]
    fn a_different_version_is_a_note_on_a_pass_and_the_same_one_and_what_cannot_be_read_say_nothing() {
        // Failing example: the executable on PATH differs from the pin; the note names it, the pin and the bootstrap, and the cells still pass.
        let (conds, note) = judge(&Reading::Differs {
            running: "/m/installs/x/2.36.0/harness".to_string(),
            version: "2.36.0".to_string(),
            fixed: "v2.37.0".to_string(),
            entry: ".agents/harness/bin/bootstrap".to_string(),
        });
        assert_eq!(cells(&conds), [PASS, PASS, PASS]);
        let note = note.expect("there is a note");
        assert!(note.contains("2.36.0") && note.contains("v2.37.0"), "{note}");
        assert!(
            note.contains(".agents/harness/bin/bootstrap restart --resume"),
            "{note}"
        );
        // Passing examples: the same version; a PATH without harness or an unreadable version (the invocation cell is not checked).
        let (conds, note) = judge(&Reading::Fine);
        assert_eq!((cells(&conds), note), ([PASS, PASS, PASS], None));
        let (conds, note) = judge(&Reading::Unreadable("理由".to_string()));
        assert_eq!((cells(&conds), note), ([PASS, PASS, UNCHECKED], None));
    }
}
