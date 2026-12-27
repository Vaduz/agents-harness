//! The conditions that C16 to C19 declare (the four checkers are judged by the same four), and the sentences of their exceptions.

use crate::agents::doctor::conditions::conds::Outcome as Cond;
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Exc, Per, Reach};
use crate::agents::doctor::conditions::words::{Arg, Phrase};
use crate::i18n::Lang;
use crate::msg_in;

use super::run::RUN_TIMEOUT;

fn not_set_up_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.node.cond.not_set_up",
        "[node] checks が空で、[node.commands] にも登録が無い（まだ何も設定していない）"
    )
}

fn no_modules_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.node.cond.no_modules",
        "node_modules が無い（依存を入れていない）"
    )
}

fn script_missing_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.node.cond.script_missing",
        "同梱の検査器が無いので、見ていない"
    )
}

fn not_run_script_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.node.cond.not_run_script",
        "同梱の検査器が無いので、回していない"
    )
}

fn not_run_modules_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.node.cond.not_run_modules",
        "node_modules が無いので、回していない"
    )
}

fn not_found_reason(lang: Lang, command: &str) -> String {
    msg_in!(
        lang,
        "doctor.node.cond.not_found",
        "{command} が見つからないか、bun・typescript が無い（終了コード 127）",
        command = command
    )
}

fn timed_out_reason(lang: Lang, command: &str) -> String {
    msg_in!(
        lang,
        "doctor.node.cond.timed_out",
        "{command} が {seconds} 秒で終わらなかったので、動作は確認していない（doctor は {seconds} 秒より長い検査を待たない。doctor に確認させるなら、{seconds} 秒以内に終わる範囲へ絞ったコマンドを、この検査器の名前で [node.commands] に登録する）",
        command = command,
        seconds = RUN_TIMEOUT
    )
}

/// The exception of the conditions of a checker that nothing is set up for: `[node] checks` is empty and `[node.commands]` has no
/// entry, so the condition is `missing`.
const NOT_SET_UP: Exc = Exc {
    name: "not_set_up",
    outcome: Cond::Missing,
    arg: Arg::None,
    reason: not_set_up_reason,
};

pub(super) static LISTED: Decl = Decl {
    id: "listed",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.node.cond.listed",
            "この検査器の名前が [node] checks に並んでいるか、[node.commands] に登録してある"
        )
    },
    exceptions: &[NOT_SET_UP],
    reach: Reach::Always,
};

pub(super) static CHECKER_FILE: Decl = Decl {
    id: "checker.file",
    cell: CellOf::One("installed"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.node.cond.checker_file",
            "同梱の検査器が package に在る（派生リポジトリでは実行ファイルへの同梱、ハーネスのリポジトリでは clone の中のファイル）"
        )
    },
    exceptions: &[],
    reach: Reach::When(Phrase::BundledChecker),
};

pub(super) static MODULES_PRESENT: Decl = Decl {
    id: "node_modules.present",
    cell: CellOf::One("installed"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.node.cond.modules",
            "clone に node_modules が在る（依存を入れてある。登録したコマンドを回すときも要る）"
        )
    },
    exceptions: &[
        Exc {
            name: "no_modules",
            outcome: Cond::Missing,
            arg: Arg::None,
            reason: no_modules_reason,
        },
        NOT_SET_UP,
        Exc {
            name: "script_missing",
            outcome: Cond::NotChecked,
            arg: Arg::None,
            reason: script_missing_reason,
        },
    ],
    reach: Reach::Always,
};

pub(super) static EXIT_ZERO: Decl = Decl {
    id: "exit.zero",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.node.cond.exit_zero",
            "登録したコマンド（無ければ同梱の検査器）を回すと、終了コード 0 で終わる（標準入力を閉じ、GIT_* を渡さない）"
        )
    },
    exceptions: &[
        Exc {
            name: "not_found",
            outcome: Cond::Missing,
            arg: Arg::Command,
            reason: not_found_reason,
        },
        NOT_SET_UP,
        Exc {
            name: "no_script",
            outcome: Cond::NotChecked,
            arg: Arg::None,
            reason: not_run_script_reason,
        },
        Exc {
            name: "no_modules",
            outcome: Cond::NotChecked,
            arg: Arg::None,
            reason: not_run_modules_reason,
        },
        Exc {
            name: "timed_out",
            outcome: Cond::NotChecked,
            arg: Arg::Command,
            reason: timed_out_reason,
        },
    ],
    reach: Reach::Always,
};

/// The declarations of C16 to C19 (the four checkers are judged the same way), in the order they are shown.
pub static DECLS: &[&Decl] = &[&LISTED, &CHECKER_FILE, &MODULES_PRESENT, &EXIT_ZERO];
