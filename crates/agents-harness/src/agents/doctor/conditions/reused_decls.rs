//! The exceptions and the declaration that the items of several groups use, with their sentences. An item whose process has a limit
//! of its own, or whose sentence is its own, declares its own `Exc` instead.

use super::conds::Outcome;
use super::decl::{CellOf, Decl, Exc, Per, Reach};
use crate::agents::doctor::common::cell::{reason_as_given, timed_out_reason_in};
use crate::agents::doctor::common::install::cascade_env_reason;
use crate::agents::doctor::conditions::words::Arg;
use crate::i18n::Lang;
use crate::msg_in;

/// The exception of a condition that needs the answer of an external process: it did not end in time, so the condition is not
/// checked. The one argument is the process as the reader would type it. An item whose process has a limit of its own, or whose
/// sentence is its own, declares its own `Exc` instead.
pub const PROCESS_TIMED_OUT: Exc = Exc {
    name: "timed_out",
    outcome: Outcome::NotChecked,
    arg: Arg::Process,
    reason: timed_out_reason_in,
};

/// The sentence of `same_as_configured` for the items whose 3 cells hold the same value (T03 and T04).
pub fn same_values_text(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.cond.same_values",
        "「設定」と同じ条件（3 つは同じ結果になる）"
    )
}

/// The exception of a condition that the "invocation" cell would check through the pinned version, when the pinned version cannot
/// be launched (the "installed" cell failed): the condition is not checked. `INSTALL_PROBLEM` is the same exception under the name
/// the items that launch hooks and subcommands of the pinned version use.
pub const CASCADE_ENV: Exc = Exc {
    name: "cascade_env",
    outcome: Outcome::NotChecked,
    arg: Arg::None,
    reason: cascade_env_reason,
};

/// See `CASCADE_ENV`.
pub const INSTALL_PROBLEM: Exc = Exc {
    name: "install_problem",
    outcome: Outcome::NotChecked,
    arg: Arg::None,
    reason: cascade_env_reason,
};

/// The exception of a condition that needs bootstrap, in a clone in the package form that has none: the condition is `missing`, and
/// the one argument is the sentence that says why (and that sync delivers it). `BOOTSTRAP_MISSING` is the same exception under the
/// name that C05 and C06 use.
pub const NO_BOOTSTRAP: Exc = Exc {
    name: "no_bootstrap",
    outcome: Outcome::Missing,
    arg: Arg::Reason,
    reason: reason_as_given,
};

/// See `NO_BOOTSTRAP`.
pub const BOOTSTRAP_MISSING: Exc = Exc {
    name: "bootstrap_missing",
    outcome: Outcome::Missing,
    arg: Arg::Reason,
    reason: reason_as_given,
};

/// The reason of a condition that a seed file settles, when the file is not in this clone: the template places it. The one argument is
/// the path (or the paths, joined) of what is missing.
fn absent_template_reason(lang: Lang, path: &str) -> String {
    msg_in!(
        lang,
        "doctor.cond.absent_template",
        "{path} がこの clone に無い（テンプレートが置くファイル）",
        path = path
    )
}

/// The exception of a condition that a seed file settles: the template places the file, so when it is not in this clone the
/// condition is `missing`.
pub const SEED_ABSENT: Exc = Exc {
    name: "seed_absent",
    outcome: Outcome::Missing,
    arg: Arg::Path,
    reason: absent_template_reason,
};

/// `SEED_ABSENT` under the name that `SEED_PLACED` and the items with a file of their own use.
pub const ABSENT: Exc = Exc {
    name: "absent",
    outcome: Outcome::Missing,
    arg: Arg::Path,
    reason: absent_template_reason,
};

/// The condition that makes the whole item `missing` when the only cause is a seed file that is not in this clone: one for each
/// cell, so that a cell whose conditions all hold (such as `installed` when only a file that the other cells read is missing) is
/// `missing` too. The conditions that were checked stay in the row with their results.
pub static SEED_PLACED: Decl = Decl {
    id: "absent_seed",
    cell: CellOf::All3,
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.cond.seed_placed",
            "テンプレートが置くファイルがこの clone にある"
        )
    },
    exceptions: &[ABSENT],
    reach: Reach::Branch,
};

/// The sentence of a condition that git tracks a file (`path`).
pub fn tracked_text(lang: Lang, path: &str) -> String {
    msg_in!(lang, "doctor.cond.tracked", "{path} を git が追跡している", path = path)
}

/// The sentence of a condition that a file (`path`) exists.
pub fn exists_text(lang: Lang, path: &str) -> String {
    msg_in!(lang, "doctor.cond.exists", "{path} がある", path = path)
}

/// The sentence of a condition that the executable of the pinned version can be launched (the sentence has no argument).
pub fn pin_launchable_text(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.cond.pin_launchable",
        "固定したバージョンの実行ファイルを起動できる"
    )
}

/// The reason when the latest Release cannot be asked (`why` is what the asked tool answered).
fn no_latest_reason(lang: Lang, why: &str) -> String {
    msg_in!(
        lang,
        "doctor.cond.no_latest",
        "最新の Release が分からない（{why}）",
        why = why
    )
}

/// The exception of a condition that compares with the latest Release, when the latest Release cannot be asked: the condition is
/// not checked (it depends on the network).
pub const NO_LATEST: Exc = Exc {
    name: "no_latest",
    outcome: Outcome::NotChecked,
    arg: Arg::Reason,
    reason: no_latest_reason,
};

/// The declaration of the configured cell's condition that the settings file of Claude Code is read (C08 and C11). Nothing is
/// excepted. `text` is the sentence of each item, which has a key of its own.
pub const fn settings_readable(text: fn(Lang, &str) -> String) -> Decl {
    Decl {
        id: "settings.readable",
        cell: CellOf::One("configured"),
        per: Per::One,
        text,
        exceptions: &[],
        reach: Reach::Always,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_readable_takes_only_the_sentence() {
        // Built at run time too (the items' own are evaluated by the compiler).
        let built = settings_readable(|_, _| "読める".to_string());
        assert_eq!((built.id, built.reach), ("settings.readable", Reach::Always));
        assert!(matches!(built.cell, CellOf::One("configured")) && matches!(built.per, Per::One));
        assert!(built.exceptions.is_empty());
        assert_eq!((built.text)(Lang::Ja, ""), "読める");
    }
}
