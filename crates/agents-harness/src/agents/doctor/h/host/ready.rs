//! Whether a host CLI can be started and is logged in, and the conditions of the H items that say so.

use crate::agents::doctor::conditions::words::Arg;
use std::path::Path;
use std::sync::OnceLock;

use serde_json::Value;

use crate::agents::doctor::common::cell::reason_as_given;
use crate::agents::doctor::common::draft::Draft;
use crate::agents::doctor::conditions::conds::Outcome;
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Exc, Per, Reach};
use crate::i18n::Lang;
use crate::process;
use crate::{msg, msg_in};

/// The longest wait (seconds) for the commands that read the login state (they do not call AI).
const STATUS_TIMEOUT: u64 = 20;

/// The exception of a condition that is not checked because the host cannot be used: the reason is the sentence `claude_ready` or
/// `codex_ready` gave (it already says which case it is: not found, not logged in, status not readable).
const UNAVAILABLE: Exc = Exc {
    name: "unavailable",
    outcome: Outcome::NotChecked,
    arg: Arg::Reason,
    reason: reason_as_given,
};

fn cascade_installed_reason(lang: Lang, why: &str) -> String {
    msg_in!(
        lang,
        "doctor.h.cascade_installed",
        "ホストを使えないので、起動していない（{why}）",
        why = why
    )
}

fn cascade_installed_short_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.h.cascade_installed_short",
        "ホストを使えないので、起動していない"
    )
}

pub const HOST_UNUSABLE: Exc = Exc {
    name: "host_unusable",
    outcome: Outcome::NotChecked,
    arg: Arg::Reason,
    reason: cascade_installed_reason,
};
pub const HOST_UNUSABLE_SHORT: Exc = Exc {
    name: "host_unusable",
    outcome: Outcome::NotChecked,
    arg: Arg::Reason,
    reason: cascade_installed_short_reason,
};

/// The declaration of the installed cell of an H item that starts a host: it can be started and is logged in. `text` is the
/// sentence of each host, which has a key of its own.
const fn host_ready(text: fn(Lang, &str) -> String) -> Decl {
    Decl {
        id: "host.ready",
        cell: CellOf::One("installed"),
        per: Per::One,
        text,
        exceptions: &[UNAVAILABLE],
        reach: Reach::Always,
    }
}

/// The installed cell of the items that start Claude Code: it can be started and is logged in.
pub static CLAUDE_READY: Decl = host_ready(|lang, _| {
    msg_in!(
        lang,
        "doctor.h.cond.claude_ready",
        "Claude Code を起動でき、認証済みである（`claude` が mise か PATH にあり、`claude auth status` が認証済みと答える）"
    )
});

/// The installed cell of the item that starts Codex: it can be started and is logged in.
pub static CODEX_READY: Decl = host_ready(|lang, _| {
    msg_in!(
        lang,
        "doctor.h.cond.codex_ready",
        "Codex を起動でき、認証済みである（`codex` が mise か PATH にあり、`codex login status` が成功する）"
    )
});

/// Puts the installed condition of an H item from the readiness of the host. Not usable puts the condition as not checked, with
/// the reason also in `notCheckedHere`. Returns whether the host can be used.
pub fn put_ready(draft: &mut Draft, decl: &'static Decl, ready: &Ready) -> bool {
    match ready {
        Ok(_) => draft.conds.check(decl, "", true),
        Err(why) => {
            draft.put_not_checked(decl, "", "unavailable", why);
            false
        }
    }
}

/// Whether a host CLI can be started and is logged in. `Err` is the reason it cannot be used, in the words of a cell that is
/// not checked.
pub type Ready = Result<String, String>;

/// The path of a host CLI, resolved the way the tools of the harness are (mise first, then PATH). Empty when absent.
fn path_of(name: &str) -> String {
    crate::languages::tools::resolve(crate::config::repo_root::root(), name).0
}

/// Claude Code is started and logged in (`claude auth status --json`, which does not call AI). Read once per run.
pub fn claude_ready() -> Ready {
    static READY: OnceLock<Ready> = OnceLock::new();
    READY
        .get_or_init(|| {
            let path = path_of("claude");
            if path.is_empty() {
                return Err(msg!(
                    "doctor.h.no_claude",
                    "claude が見つからない。Claude Code をインストールするか、claude か mise を PATH に入れる"
                ));
            }
            match process::timed::run(
                Path::new(&path),
                &["auth", "status", "--json"],
                Path::new("/"),
                STATUS_TIMEOUT,
            ) {
                Ok(done) if done.success() => {
                    let logged_in = serde_json::from_str::<Value>(&done.stdout)
                        .ok()
                        .and_then(|value| value.get("loggedIn").and_then(Value::as_bool))
                        .unwrap_or(false);
                    if logged_in {
                        Ok(path)
                    } else {
                        Err(msg!(
                            "doctor.h.claude_logged_out",
                            "claude が認証されていない（claude auth login で認証する）"
                        ))
                    }
                }
                _ => Err(msg!(
                    "doctor.h.claude_status_failed",
                    "claude auth status が失敗したか時間内に終わらないので、認証されているかを判定できない。claude auth status を実行して確認する"
                )),
            }
        })
        .clone()
}

/// Codex is started and logged in (`codex login status`, which does not call AI). Read once per run.
pub fn codex_ready() -> Ready {
    static READY: OnceLock<Ready> = OnceLock::new();
    READY
        .get_or_init(|| {
            let path = path_of("codex");
            if path.is_empty() {
                return Err(msg!(
                    "doctor.h.no_codex",
                    "codex が見つからない。Codex をインストールするか、codex か mise を PATH に入れる"
                ));
            }
            match process::timed::run(Path::new(&path), &["login", "status"], Path::new("/"), STATUS_TIMEOUT) {
                Ok(done) if done.success() => Ok(path),
                Ok(_) => Err(msg!(
                    "doctor.h.codex_logged_out",
                    "codex が認証されていない（codex login で認証する）"
                )),
                Err(_) => Err(msg!(
                    "doctor.h.codex_status_failed",
                    "codex login status を実行できないか時間内に終わらないので、認証されているかを判定できない。codex login status を実行して確認する"
                )),
            }
        })
        .clone()
}

/// The version text of a host CLI (the first line of `<program> --version`, which does not call AI). `None` when it cannot be read.
pub fn version_of(program: &str) -> Option<String> {
    let done = process::timed::run(Path::new(program), &["--version"], Path::new("/"), STATUS_TIMEOUT).ok()?;
    if !done.success() {
        return None;
    }
    done.stdout
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_ready_takes_only_the_sentence() {
        // Built at run time too (`CLAUDE_READY` and `CODEX_READY` are evaluated by the compiler).
        let built = host_ready(|_, _| "起動できる".to_string());
        assert_eq!((built.id, built.reach), ("host.ready", Reach::Always));
        assert!(matches!(built.cell, CellOf::One("installed")) && matches!(built.per, Per::One));
        assert_eq!(built.exceptions.len(), 1);
        assert_eq!(built.exceptions[0].name, "unavailable");
        assert_eq!((built.text)(Lang::Ja, ""), "起動できる");
    }
}
