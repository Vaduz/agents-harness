//! C08: automatic formatting.
//!
//! The three cells: `configured` is whether `[advisory.format]` is set and `hook post-format` is wired in PostToolUse
//! of `.claude/settings.json`; `installed` is whether the formatter exists (through `mise exec --`, the tool after
//! `--`); `invocation` is always not checked, a structural one: starting the formatter would rewrite real files, so the
//! reason is in `notCheckedHere` and no step is asked for it
//! (→ docs/decisions/doctor.md#doctor-の-c08-は整形の配線と整形器の実在を見る and
//! docs/decisions/doctor.md#doctor-の-c08-の-invocation-は構造上確認しない-unknown-にする).

use crate::agents::doctor::common::cell::note_not_checked;
use crate::agents::doctor::common::draft::Draft;
use crate::agents::doctor::common::root;
use crate::agents::doctor::common::settings::config_section;
use crate::agents::doctor::conditions::conds::{Conds, Outcome};
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Exc, Per, Reach};
use crate::agents::doctor::conditions::reused_decls::settings_readable;
use crate::agents::doctor::conditions::words::Arg;
use crate::agents::doctor::row::{FAIL, MISSING, PASS, Row, UNCHECKED, Verdict, not_set_up};
use crate::agents::doctor::words::notes;
use crate::config::{self};
use crate::delivery::required::CLAUDE_SETTINGS;
use crate::i18n::{self, Lang};
use crate::pyjson::value::Json as J;
use crate::{here, msg, msg_in, pin};

use super::files::{is_wired, read_json};
mod exec;

use exec::{explain_bare, find_through_mise, is_shim, mise_exec_tool};

/// What one condition of the formatter found: it exists (`Pass`), it is certainly not there (`Fail`, with the sentence), or it is
/// `Missing` / not checked (`Unchecked`) by the exception of the declaration `FORMATTER` that has that name, with the argument of
/// the reason sentence.
#[derive(Debug, PartialEq)]
enum Why {
    Pass,
    Fail(String),
    Missing(&'static str, String),
    Unchecked(&'static str, String),
}

impl Why {
    fn verdict(&self) -> Verdict {
        match self {
            Why::Pass => PASS,
            Why::Fail(_) => FAIL,
            Why::Missing(..) => MISSING,
            Why::Unchecked(..) => UNCHECKED,
        }
    }
}

/// What the `installed` cell found: the finding, the evidence of the formatter, and the sentence that says what to do (None
/// when it exists). A finding that is not checked (`Unchecked`) is only when mise could not answer, and the sentence then
/// holds the reason.
struct Found {
    why: Why,
    evidence: J,
    fix: Option<String>,
}

impl Found {
    fn new(why: Why, evidence: J, fix: Option<String>) -> Found {
        Found { why, evidence, fix }
    }

    #[cfg(test)]
    fn verdict(&self) -> Verdict {
        self.why.verdict()
    }
}

/// The `installed` cell: whether the formatter of `[advisory.format]` command exists. The head of the command is looked for
/// the way the hook starts it (a path in the repository, or a name on PATH); through `mise exec --`, the tool after `--`
/// is looked for through mise too. Only a path in the repository that does not exist, and a tool behind `mise exec` that
/// nothing declares while every declared tool is installed, are failures; a tool that is not installed, mise missing from
/// PATH, and a bare name that is on neither PATH nor the declaration are missing; a probe of mise that failed is not
/// checked (→ docs/decisions/doctor.md#doctor-の-c08-は整形の配線と整形器の実在を見る).
fn find_formatter(resolved: Option<&Vec<String>>) -> Found {
    let mut evidence = J::obj();
    let missing_text = || {
        msg!(
            "doctor.c08.missing",
            "[advisory.format] の command の 1 語目のプログラムが無い。依存をインストールするか、command を直す"
        )
    };
    let missing = || Found::new(Why::Fail(missing_text()), J::obj(), Some(missing_text()));
    let Some(argv) = resolved.filter(|argv| !argv.is_empty()) else {
        return Found { evidence, ..missing() };
    };
    let head = &argv[0];
    if head.contains('/') {
        // A path: resolve_argv already made it absolute when it exists in the repository.
        return if pin::exe::which(head).is_some() {
            evidence.set("found", head.as_str());
            Found::new(Why::Pass, evidence, None)
        } else {
            Found { evidence, ..missing() }
        };
    }
    let launcher = mise_exec_tool(argv);
    let program = pin::exe::which(head);
    let Some((dashes, tool)) = launcher else {
        // A bare name. Its absence, or a shim of mise standing for it, cannot be told from a misspelling.
        evidence.set("head", head.as_str());
        return match program {
            Some(path) if !is_shim(&path.to_string_lossy()) => {
                evidence.set("found", path.to_string_lossy().to_string());
                Found::new(Why::Pass, evidence, None)
            }
            found => {
                if let Some(shim) = found {
                    evidence.set("shim", shim.to_string_lossy().to_string());
                }
                explain_bare(pin::mise::find_mise().as_deref(), head, evidence)
            }
        };
    };
    evidence.set("via", "mise exec").set("tool", tool);
    let Some(mise) = program else {
        evidence.set("head", head.as_str());
        return Found::new(
            Why::Missing("no_mise", String::new()),
            evidence,
            Some(msg!(
                "doctor.c08.no_mise",
                "mise が見つからないので、mise exec で起動するフォーマッタを確認しない（mise の導入は C31 が点検する）"
            )),
        );
    };
    find_through_mise(&mise, argv, dashes, tool, evidence)
}

/// The reason that the conditions are `missing` when `[advisory.format]` is not written (also the note of the evidence).
fn empty_reason(lang: Lang) -> String {
    msg_in!(
        lang,
        "doctor.c08.empty",
        "[advisory.format] の command か extensions が空なので、整形しない（未設定）"
    )
}

/// The reason that the formatter is not started (`notCheckedHere` of `invocation`, and the reason of its condition).
fn not_run_reason(lang: Lang) -> String {
    msg_in!(
        lang,
        "doctor.c08.not_run",
        "この clone のフォーマッタは実際のファイルを書き換えるので、doctor は実行しない（PostToolUse のフックが整形のコマンドを呼ぶことは、C09 が一時リポジトリで、フォーマッタの代わりに引数を記録するツールを使って確認する。結果は evidence.formatInvoked）"
    )
}

fn empty_reason_arg(lang: Lang, _: &str) -> String {
    empty_reason(lang)
}

fn not_run_reason_arg(lang: Lang, _: &str) -> String {
    not_run_reason(lang)
}

fn unreadable_wiring_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.c08.cond.unreadable",
        "{path} が読めないので、フックの設定は確認しない",
        path = CLAUDE_SETTINGS
    )
}

fn declared_not_installed_reason(lang: Lang, names: &str) -> String {
    msg_in!(
        lang,
        "doctor.c08.cond.declared_not_installed",
        "mise に宣言したツール {names} がインストールされていない",
        names = names
    )
}

fn declared_unclear_reason(lang: Lang, names: &str) -> String {
    msg_in!(
        lang,
        "doctor.c08.cond.declared_unclear",
        "mise に宣言したツール {names} がインストールされていないので、フォーマッタが無い原因を判別できない",
        names = names
    )
}

fn not_on_path_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.c08.cond.not_on_path",
        "PATH にも mise の宣言にも無い（インストールしていないのか、綴りの誤りかは判別できない）"
    )
}

fn no_mise_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.c08.cond.no_mise",
        "mise が見つからないので、mise exec で起動するフォーマッタを確認できない"
    )
}

fn probe_failed_reason(lang: Lang, why: &str) -> String {
    msg_in!(
        lang,
        "doctor.c08.cond.probe_failed",
        "mise でフォーマッタを検索できなかった（{why}）",
        why = why
    )
}

static FORMAT_CONFIGURED: Decl = Decl {
    id: "format.configured",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c08.cond.format_configured",
            "[advisory.format] に command と extensions が書かれている"
        )
    },
    exceptions: &[Exc {
        name: "empty",
        outcome: Outcome::Missing,
        arg: Arg::None,
        reason: empty_reason_arg,
    }],
    reach: Reach::Always,
};

static SETTINGS_READABLE: Decl = settings_readable(|lang, _| {
    msg_in!(
        lang,
        "doctor.c08.cond.settings_readable",
        "{path} が読める",
        path = CLAUDE_SETTINGS
    )
});

static WIRED: Decl = Decl {
    id: "wiring.post_format",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c08.cond.wired",
            "PostToolUse に hook post-format が設定されている"
        )
    },
    exceptions: &[Exc {
        name: "unreadable",
        outcome: Outcome::NotChecked,
        arg: Arg::None,
        reason: unreadable_wiring_reason,
    }],
    reach: Reach::Always,
};

/// The exception of the conditions on the formatter (the installed and invocation cells): `[advisory.format]` has no command, so
/// there is no formatter to look for or to start.
const NOT_CONFIGURED: Exc = Exc {
    name: "not_configured",
    outcome: Outcome::Missing,
    arg: Arg::None,
    reason: empty_reason_arg,
};

static FORMATTER: Decl = Decl {
    id: "formatter.exists",
    cell: CellOf::One("installed"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c08.cond.formatter",
            "command の 1 語目のフォーマッタがある"
        )
    },
    exceptions: &[
        NOT_CONFIGURED,
        Exc {
            name: "declared_not_installed",
            outcome: Outcome::Missing,
            arg: Arg::Tool,
            reason: declared_not_installed_reason,
        },
        Exc {
            name: "declared_unclear",
            outcome: Outcome::Missing,
            arg: Arg::Tool,
            reason: declared_unclear_reason,
        },
        Exc {
            name: "not_on_path",
            outcome: Outcome::Missing,
            arg: Arg::None,
            reason: not_on_path_reason,
        },
        Exc {
            name: "no_mise",
            outcome: Outcome::Missing,
            arg: Arg::None,
            reason: no_mise_reason,
        },
        Exc {
            name: "probe_failed",
            outcome: Outcome::NotChecked,
            arg: Arg::Reason,
            reason: probe_failed_reason,
        },
    ],
    reach: Reach::Always,
};

static NOT_RUN: Decl = Decl {
    id: "formatter.started",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| msg_in!(lang, "doctor.c08.cond.started", "フォーマッタを実行すると成功する"),
    exceptions: &[
        NOT_CONFIGURED,
        Exc {
            name: "not_run",
            outcome: Outcome::NotChecked,
            arg: Arg::None,
            reason: not_run_reason_arg,
        },
    ],
    reach: Reach::Always,
};

/// The declarations of C08, in the order they are shown.
pub static DECLS: &[&Decl] = &[&FORMAT_CONFIGURED, &SETTINGS_READABLE, &WIRED, &FORMATTER, &NOT_RUN];

/// The conditions of the `configured` cell that read `.claude/settings.json`: whether the file is read, and whether `hook post-format`
/// is wired in PostToolUse. Puts them into the conditions of `draft` and returns the fix (None when wired). A clone without the file (Codex only,
/// which has no wiring of post-format) is the same as an unreadable one, as in C11. Unreadable, the wiring is not checked (the cell fails
/// by the file).
fn check_wiring(draft: &mut Draft) -> Option<String> {
    match read_json(&root().join(CLAUDE_SETTINGS)) {
        Ok(settings) => {
            let wired = is_wired(&settings, "PostToolUse", "post-format");
            draft.evidence.set("wired", wired);
            draft.conds.check(&SETTINGS_READABLE, "", true);
            draft.conds.check(&WIRED, "", wired);
            (!wired).then(|| {
                msg!(
                    "doctor.c08.fix_wiring",
                    ".claude/settings.json の PostToolUse に hook post-format を設定する（ハーネスを入れたリポジトリでは harness sync を実行する）"
                )
            })
        }
        Err(error) => {
            draft.evidence.set("wired", false).set("error", error.as_str());
            draft.conds.put(&SETTINGS_READABLE, "", Outcome::Fail, error);
            draft.conds.put_exc(&WIRED, "", "unreadable", "");
            Some(msg!(
                "doctor.c08.unreadable",
                "{path} が読めないので、JSON の書式を直す。ファイルが無ければ、ハーネスを入れたリポジトリでは harness sync を実行する",
                path = CLAUDE_SETTINGS
            ))
        }
    }
}

/// The conditions of the cells for a formatter that was looked for: the formatter's own, by what was found.
fn put_formatter(conds: &mut Conds, why: &Why) {
    match why {
        Why::Pass => {
            conds.check(&FORMATTER, "", true);
        }
        Why::Fail(reason) => conds.put(&FORMATTER, "", Outcome::Fail, reason.as_str()),
        Why::Missing(name, arg) | Why::Unchecked(name, arg) => conds.put_exc(&FORMATTER, "", name, arg),
    }
}

/// C08: whether formatting right after an edit (`[advisory.format]`) is configured, wired in PostToolUse, and the formatter
/// exists. The formatter is never started (it would rewrite real files), so `invocation` is not checked, with its reason in
/// `notCheckedHere`; the remediation holds only the fixes of the other two cells (empty when there are none). When
/// `[advisory.format]` is empty the item is not set up (all 3 cells are missing).
pub fn check_c08() -> Vec<Row> {
    let origin = || here!("check_c08");
    let advisory = crate::hooks::util::Advisory::load();
    let command_value = advisory.cfg("FORMAT_COMMAND");
    let command = advisory.strs("FORMAT_COMMAND");
    let mut extensions = advisory.strs("FORMAT_EXTENSIONS");
    extensions.sort();
    let mut draft = Draft::new(DECLS);
    draft
        .evidence
        .set("configPath", config_section("advisory"))
        .set("FORMAT_COMMAND", command.clone())
        .set("FORMAT_EXTENSIONS", extensions.clone())
        .set(
            "wiredIn",
            msg!("doctor.c08.wired_in", ".claude/settings.json の PostToolUse"),
        );
    if command.is_empty() || extensions.is_empty() {
        draft.evidence.set("note", empty_reason(i18n::language::current()));
        draft.conds.put_exc(&FORMAT_CONFIGURED, "", "empty", "");
        draft.conds.put_exc(&FORMATTER, "", "not_configured", "");
        draft.conds.put_exc(&NOT_RUN, "", "not_configured", "");
        return vec![
            not_set_up(
                "C08",
                draft.evidence,
                msg!(
                    "doctor.c08.write",
                    "{path} の [advisory.format] に command と extensions を書くと、この項目を点検する",
                    path = config::load::CONFIG_REL
                ),
                origin(),
            )
            .judged(draft.conds),
        ];
    }
    draft.conds.check(&FORMAT_CONFIGURED, "", true);
    let wiring_fix = check_wiring(&mut draft);
    let resolved = crate::hooks::util::resolve_argv(root(), &command_value);
    draft.evidence.set("resolved", resolved.clone());
    let found = find_formatter(resolved.as_ref());
    put_formatter(&mut draft.conds, &found.why);
    draft.evidence.set("formatter", found.evidence);
    if found.why.verdict() == UNCHECKED
        && let Some(fix) = &found.fix
    {
        note_not_checked(&mut draft.evidence, "installed", fix.as_str());
    }
    draft.put_not_checked(&NOT_RUN, "", "not_run", "");
    let fixes: Vec<String> = wiring_fix.into_iter().chain(found.fix).collect();
    let remediation = notes(&fixes);
    vec![draft.row("C08", origin()).remediation(remediation)]
}
