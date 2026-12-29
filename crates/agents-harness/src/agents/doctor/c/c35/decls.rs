//! The declarations of C35, and the sentences of their exceptions.

use crate::agents::doctor::conditions::conds::Outcome;
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Exc, Form, Per, Reach};
use crate::agents::doctor::conditions::words::Arg;
use crate::i18n::Lang;
use crate::msg_in;
use crate::size::tools::PROBE_TIMEOUT;

use crate::agents::doctor::c::language_tools::{
    has_language_installed, has_language_invocation, language_tools, language_works, no_language,
};
use crate::agents::doctor::c::tools::INSTALL_LAUNCHABLE;

fn no_language_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.c35.no_language",
        "コードの大きさを計測する言語が 1 つも無い（Rust は Cargo.toml があること、TypeScript は Node の言語ガードが有効なことが条件）"
    )
}

fn no_step_reason(lang: Lang, step: &str) -> String {
    msg_in!(
        lang,
        "doctor.c35.cond.no_step",
        "size を実行する step が無い（追加する: {step}）",
        step = step
    )
}

fn no_steps_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.c35.cond.no_steps",
        "[git.pre_commit] steps が空なので、確認する step が無い（steps が空であることは C13 が出力する）"
    )
}

fn pre_commit_off_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.c35.cond.pre_commit_off",
        "[git.pre_commit] enabled = false（設定で無効）なので、commit 前のチェックを実行しない"
    )
}

fn has_language_text(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.c35.cond.has_language",
        "コードの大きさを計測する言語がある"
    )
}

/// The exception of the installed and invocation conditions that look at the languages: no language is present, so there is
/// nothing to look up.
pub(super) const NO_LANGUAGE: Exc = no_language(no_language_reason);

pub(super) static EXEMPT_VALID: Decl = Decl {
    id: "exempt.valid",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c35.cond.exempt",
            "[size.exempt] のすべての行に、空でない文字列の理由がある"
        )
    },
    exceptions: &[],
    reach: Reach::Always,
};

pub(super) static ARGS_VALID: Decl = Decl {
    id: "args.valid",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c35.cond.args",
            "[size.<言語>] の args が、すべて文字列の配列"
        )
    },
    exceptions: &[],
    reach: Reach::Always,
};

/// The condition that `[git.pre_commit] steps` has a step that runs `size` and stops. It is only in a derived repository: the harness
/// repository runs its own check (`check --harness`), which has the stage.
pub(super) static STEP_PRESENT: Decl = Decl {
    id: "step.present",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c35.cond.step",
            "[git.pre_commit] steps に、size を実行して commit を止める step がある"
        )
    },
    exceptions: &[
        Exc {
            name: "no_step",
            outcome: Outcome::Missing,
            arg: Arg::AddedStep,
            reason: no_step_reason,
        },
        Exc {
            name: "no_steps",
            outcome: Outcome::NotChecked,
            arg: Arg::None,
            reason: no_steps_reason,
        },
        Exc {
            name: "pre_commit_off",
            outcome: Outcome::NotChecked,
            arg: Arg::None,
            reason: pre_commit_off_reason,
        },
    ],
    reach: Reach::Only(Form::Package),
};

pub(super) static HAS_LANGUAGE_INSTALLED: Decl = has_language_installed(has_language_text, &[NO_LANGUAGE]);

pub(super) static LANGUAGE_TOOLS: Decl = language_tools(|lang, language| {
    msg_in!(
        lang,
        "doctor.c35.cond.tools",
        "{language} のコードの大きさの計測に必要なツールがすべてある",
        language = language
    )
});

pub(super) static HAS_LANGUAGE_INVOCATION: Decl = has_language_invocation(has_language_text, &[NO_LANGUAGE]);

pub(super) static LANGUAGE_WORKS: Decl = language_works::<PROBE_TIMEOUT>(|lang, language| {
    msg_in!(
        lang,
        "doctor.c35.cond.works",
        "{language} のコードの大きさを計測するツールが、バージョンの表示を求めると起動する",
        language = language
    )
});

/// The declarations of C35, in the order they are shown.
pub static DECLS: &[&Decl] = &[
    &EXEMPT_VALID,
    &ARGS_VALID,
    &STEP_PRESENT,
    &INSTALL_LAUNCHABLE,
    &HAS_LANGUAGE_INSTALLED,
    &LANGUAGE_TOOLS,
    &HAS_LANGUAGE_INVOCATION,
    &LANGUAGE_WORKS,
];
