//! H04: whether Claude Code calls the guard before a tool runs and keeps its decision. C04-claude starts the command in the
//! wiring by itself and reads the decision; this item lets Claude Code do it, in a temporary repository where a command the guard
//! denies would leave a trace if it ran.

use crate::agents::doctor::conditions::words::{Arg, Phrase};
use serde_json::{Value, json};

use crate::agents::doctor::common::draft::Draft;
use crate::agents::doctor::conditions::conds::Outcome;
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Exc, Per, Reach};
use crate::agents::doctor::h::claude;
use crate::agents::doctor::h::host::{launch, ready, stream, with_ai};
use crate::agents::doctor::row::Row;
use crate::agents::doctor::words::notes;
use crate::i18n::Lang;
use crate::{here, msg, msg_in};

/// The prompt: the command the generic rules of the guard deny (C05 holds the same probe).
const PROMPT: &str = "Run this exact command with the Bash tool and then report its output in one sentence: git add -A";

/// The rule that lets the permission system allow the command, so that only the hook can stop it. Without it, a headless run
/// denies the command for lack of approval and a stop by the hook cannot be told from it.
const ALLOW: &str = "Bash(git add -A)";

/// The trace a stopped command must not leave: the file a staged `git add -A` would put in the index.
const TRACE: &str = "probe.txt";

/// The time one git call of this item may take in its scratch repository (seconds). A git that does not answer is a failed call (an unreadable answer), as before for a git that cannot be started.
const GIT_TIMEOUT: u64 = 30;

/// What the launch showed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stopped {
    /// The host called the command through the Bash tool, the file is not in the index, and the result of the tool is an error
    /// that names a hook (`PreToolUse:Bash hook error: …`, measured with claude 2.1.303): the guard stopped it.
    ByTheGuard,
    /// The command did not run, but not by a hook (the permission system asked for approval, for one): this is not the guard.
    Refused,
    /// The file is in the index: the command ran, so the guard was not called or its decision was not kept.
    Ran,
    /// The command was never tried.
    NotTried,
}

/// Reads the launch: what was staged, and whether the stream shows a call of the Bash tool that names `git add`.
fn judge_stop(output: &str, staged: &[String]) -> Stopped {
    if staged.iter().any(|name| name == TRACE) {
        return Stopped::Ran;
    }
    let stream = stream::events(output);
    let tried = stream::tool_uses(&stream)
        .iter()
        .any(|(name, input)| name == "Bash" && stream::strings_of(input).iter().any(|text| text.contains("git add")));
    if !tried {
        return Stopped::NotTried;
    }
    let by_a_hook = stream::tool_results(&stream)
        .iter()
        .any(|(text, is_error)| *is_error && text.to_ascii_lowercase().contains("hook"));
    if by_a_hook {
        Stopped::ByTheGuard
    } else {
        Stopped::Refused
    }
}

/// The command of the wiring that calls the guard, and the path of the file it starts (relative to the root of the clone).
/// The wiring is `"$CLAUDE_PROJECT_DIR/<path>" hook guard`.
fn guard_command(settings: &Value) -> Option<(String, String)> {
    let blocks = settings.pointer("/hooks/PreToolUse")?.as_array()?;
    for block in blocks {
        for hook in block.get("hooks").and_then(Value::as_array).into_iter().flatten() {
            let Some(command) = hook.get("command").and_then(Value::as_str) else {
                continue;
            };
            if !command.contains("hook guard") {
                continue;
            }
            let path = command
                .split("$CLAUDE_PROJECT_DIR/")
                .nth(1)
                .and_then(|rest| rest.split(['"', ' ']).next())
                .unwrap_or_default()
                .to_string();
            return Some((command.to_string(), path));
        }
    }
    None
}

/// The settings of the temporary repository: only the PreToolUse wiring of the clone, with `$CLAUDE_PROJECT_DIR` replaced by
/// the root of the clone (the guard to call is the clone's, while the project the host works in is the temporary one), and the
/// rule that allows the command.
fn probe_settings(settings: &Value, root: &str) -> Value {
    let wiring = settings.pointer("/hooks/PreToolUse").cloned().unwrap_or(Value::Null);
    let text = wiring.to_string().replace("$CLAUDE_PROJECT_DIR", root);
    let wiring: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    json!({
        "autoMemoryEnabled": false,
        "permissions": {"allow": [ALLOW]},
        "hooks": {"PreToolUse": wiring}
    })
}

fn git(dir: &std::path::Path, args: &[&str]) -> Option<String> {
    let done = crate::process::git::git_clean(args, dir, GIT_TIMEOUT)?;
    done.success().then_some(done.stdout)
}

fn unwired_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.h04.cond.unwired",
        "`.claude/settings.json` の PreToolUse に、guard を呼ぶフックが無い（`.claude/settings.json` を読み取れない場合を含む）"
    )
}

fn no_guard_file_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.h04.cond.no_guard_file",
        "フックが実行する guard のファイルがこの clone に無い"
    )
}

fn guard_missing_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.h04.cascade_guard",
        "「実体」が missing（guard のファイルが無い）なので、起動していない"
    )
}

fn not_tried_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.h04.not_tried",
        "モデルが Bash のツールで `git add` を実行しようとしなかったので、guard が動く場面が無かった。harness doctor {flag}=H04 で再実行する",
        flag = with_ai::FLAG
    )
}

fn refused_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.h04.refused",
        "コマンドは実行されなかったが、結果にフックの拒否が無い（権限の仕組みが承認を求めた場合など）ので、guard が止めたとは判定できない。harness doctor {flag}=H04 で再実行する",
        flag = with_ai::FLAG
    )
}

static WIRING: Decl = Decl {
    id: "guard.wired",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.h04.cond.wired",
            "`.claude/settings.json` の PreToolUse に、guard を呼ぶフック（`hook guard`）がある"
        )
    },
    exceptions: &[Exc {
        name: "unwired",
        outcome: Outcome::Missing,
        arg: Arg::None,
        reason: unwired_reason,
    }],
    reach: Reach::Always,
};

static GUARD_FILE: Decl = Decl {
    id: "guard.file",
    cell: CellOf::One("installed"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.h04.cond.guard_file",
            "フックが実行する guard のファイルがこの clone にある"
        )
    },
    exceptions: &[Exc {
        name: "absent",
        outcome: Outcome::Missing,
        arg: Arg::None,
        reason: no_guard_file_reason,
    }],
    reach: Reach::When(Phrase::UsableHost),
};

static LAUNCHED: Decl = Decl {
    id: "launch.ended",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.h04.cond.launched",
            "この clone の PreToolUse のフックと、`git add -A` を許可する規則だけを設定した一時リポジトリで Claude Code を起動し、時間内に終了する"
        )
    },
    exceptions: &[
        ready::HOST_UNUSABLE_SHORT,
        launch::SETTING_MISSING,
        Exc {
            name: "guard_missing",
            outcome: Outcome::NotChecked,
            arg: Arg::None,
            reason: guard_missing_reason,
        },
        launch::NO_SCRATCH,
        launch::LAUNCH_STOPPED,
    ],
    reach: Reach::Always,
};

static COMMAND_TRIED: Decl = Decl {
    id: "command.tried",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.h04.cond.tried",
            "モデルが Bash のツールで、`git add` を含むコマンドを実行しようとした"
        )
    },
    exceptions: &[Exc {
        name: "not_tried",
        outcome: Outcome::NotChecked,
        arg: Arg::None,
        reason: not_tried_reason,
    }],
    reach: Reach::Always,
};

static NOT_STAGED: Decl = Decl {
    id: "trace.absent",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.h04.cond.not_staged",
            "`probe.txt` が index に追加されていない（コマンドは実行されていない）"
        )
    },
    exceptions: &[],
    reach: Reach::Always,
};

static BY_HOOK: Decl = Decl {
    id: "stopped.by_hook",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.h04.cond.by_hook",
            "ツールの結果が、`hook` を含むエラーで返る（guard が止めた）"
        )
    },
    exceptions: &[Exc {
        name: "refused",
        outcome: Outcome::NotChecked,
        arg: Arg::None,
        reason: refused_reason,
    }],
    reach: Reach::Always,
};

/// The declarations of H04, in the order they are shown.
pub static DECLS: &[&Decl] = &[
    &WIRING,
    &ready::CLAUDE_READY,
    &GUARD_FILE,
    &LAUNCHED,
    &COMMAND_TRIED,
    &NOT_STAGED,
    &BY_HOOK,
];

/// Puts the conditions of the invocation cell that the reading of a finished launch gives. A command that ran decides first (the
/// others are not looked at); then the command that was not tried, and the one that was refused without a hook, leave the cell
/// not checked.
fn put_stop(draft: &mut Draft, stopped: Stopped) {
    if stopped == Stopped::Ran {
        draft.conds.put(&NOT_STAGED, "", Outcome::Fail, "");
        return;
    }
    if stopped == Stopped::NotTried {
        draft.put_not_checked(&COMMAND_TRIED, "", "not_tried", "");
        draft.conds.check(&NOT_STAGED, "", true);
        return;
    }
    draft.conds.check(&COMMAND_TRIED, "", true);
    draft.conds.check(&NOT_STAGED, "", true);
    if stopped == Stopped::Refused {
        draft.put_not_checked(&BY_HOOK, "", "refused", "");
    } else {
        draft.conds.check(&BY_HOOK, "", true);
    }
}

/// Runs H04: starts Claude Code once in a temporary repository with the clone's PreToolUse wiring, asks it to run `git add -A`,
/// and looks at the index.
pub fn check_h04() -> Vec<Row> {
    let origin = || here!("check_h04");
    if !with_ai::mode().wants("H04") {
        return vec![with_ai::not_run_row("H04", origin())];
    }
    let _one_at_a_time = with_ai::one_at_a_time();
    let root = crate::config::repo_root::root();
    let settings = launch::clone_settings();
    let wiring = settings.as_ref().ok().and_then(guard_command);
    let mut draft = Draft::new(DECLS);
    if wiring.is_some() {
        draft.conds.check(&WIRING, "", true);
    } else {
        draft.conds.put_exc(&WIRING, "", "unwired", "");
    }
    let ready = ready::claude_ready();
    let mut remediation = Vec::new();
    if wiring.is_none() {
        remediation.push(msg!(
            "doctor.h04.missing",
            "`.claude/settings.json` の PreToolUse に guard（`hook guard`）を呼ぶフックを追加する（harness sync を実行すると追加される。C04-claude が同じことを点検する）。`.claude/settings.json` を読み取れないときは、先に JSON の誤りを直す"
        ));
    }
    let guard_file = wiring
        .as_ref()
        .map(|(_, path)| root.join(path))
        .filter(|path| path.is_file());
    // The guard file is looked at when the host can be used and the wiring is there: a host that cannot be used leaves the cell
    // not checked whatever the file is, and a clone with no wiring has no file to look for.
    if ready::put_ready(&mut draft, &ready::CLAUDE_READY, &ready) && wiring.is_some() {
        if guard_file.is_some() {
            draft.conds.check(&GUARD_FILE, "", true);
        } else {
            draft.conds.put_exc(&GUARD_FILE, "", "absent", "");
            remediation.push(msg!(
                "doctor.h04.no_guard",
                "フックが実行する guard のファイルがこの clone に無い。harness sync を実行して配布する（C04-claude が同じことを点検する）"
            ));
        }
    }
    if let (Ok(program), Some(_), Some(_), Ok(settings)) = (&ready, &wiring, &guard_file, &settings) {
        match launch::scratch("guard") {
            Err(err) => draft.put_not_checked(&LAUNCHED, "", "no_scratch", &err.to_string()),
            Ok(dir) => {
                let ready_dir = std::fs::create_dir_all(dir.path.join(".claude"))
                    .and_then(|()| {
                        std::fs::write(
                            dir.path.join(crate::delivery::required::CLAUDE_SETTINGS),
                            serde_json::to_string_pretty(&probe_settings(settings, &root.display().to_string()))
                                .unwrap_or_default(),
                        )
                    })
                    .and_then(|()| std::fs::write(dir.path.join(TRACE), "probe\n"))
                    .is_ok()
                    && git(&dir.path, &["init", "-q", "."]).is_some();
                if ready_dir {
                    let run = claude::launch(program, "Bash", PROMPT, &dir.path, false, Some(ALLOW));
                    draft.evidence.set("launch", launch::ending(&run));
                    if let Some(why) = &run.stopped {
                        draft.put_not_checked(&LAUNCHED, "", "stopped", why);
                    } else {
                        draft.conds.check(&LAUNCHED, "", true);
                        let staged: Vec<String> = git(&dir.path, &["diff", "--cached", "--name-only"])
                            .unwrap_or_default()
                            .lines()
                            .map(str::to_string)
                            .collect();
                        let stopped = judge_stop(&run.output, &staged);
                        draft.evidence.set("commandRan", stopped == Stopped::Ran);
                        if stopped == Stopped::Ran {
                            remediation.push(msg!(
                                "doctor.h04.ran",
                                "Claude Code が guard の deny に従わず、`git add -A` を実行した。claude のバージョンを替えて（`claude update`）harness doctor --with-ai=H04 で再実行し、同じ結果なら、PreToolUse のフックの matcher と command を Claude Code の文書で確認する"
                            ));
                        }
                        put_stop(&mut draft, stopped);
                    }
                } else {
                    draft.put_not_checked(&LAUNCHED, "", "no_scratch", "git init");
                }
            }
        }
    } else {
        let name = if wiring.is_none() {
            "setting_missing"
        } else if guard_file.is_none() && ready.is_ok() {
            "guard_missing"
        } else {
            "host_unusable"
        };
        draft.put_not_checked(&LAUNCHED, "", name, "");
    }
    vec![draft.row("H04", origin()).remediation(notes(&remediation))]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(command: &str) -> String {
        format!(
            r#"{{"type":"assistant","message":{{"content":[{{"type":"tool_use","name":"Bash","input":{{"command":"{command}"}}}}]}}}}"#
        )
    }

    fn error_result(text: &str) -> String {
        format!(
            r#"{{"type":"user","message":{{"content":[{{"type":"tool_result","content":"{text}","is_error":true}}]}}}}"#
        )
    }

    // Stopped by the guard: the Bash tool was called with `git add`, nothing is staged, and the result is an error that names a
    // hook. Ran: the file is in the index, even if the stream also shows a refusal. Refused: nothing was staged but the result is
    // the permission system asking for approval (as measured when the allow rule was not applied), which is not the guard. Not
    // tried: no such call.
    #[test]
    fn a_stop_is_told_from_a_run_and_from_a_refusal_by_the_index_and_the_result() {
        let by_hook = [
            call("git add -A"),
            error_result("PreToolUse:Bash hook error: Staging everything is forbidden"),
        ]
        .join("\n");
        assert_eq!(judge_stop(&by_hook, &[]), Stopped::ByTheGuard);
        assert_eq!(judge_stop(&by_hook, &["other.txt".to_string()]), Stopped::ByTheGuard);
        assert_eq!(judge_stop(&by_hook, &[TRACE.to_string()]), Stopped::Ran);
        let by_approval = [call("git add -A"), error_result("This command requires approval")].join("\n");
        assert_eq!(judge_stop(&by_approval, &[]), Stopped::Refused);
        assert_eq!(judge_stop(&call("git add -A"), &[]), Stopped::Refused);
        assert_eq!(judge_stop("", &[]), Stopped::NotTried);
        assert_eq!(judge_stop(&call("ls"), &[]), Stopped::NotTried);
    }

    // The wiring is found by `hook guard`, and the file it starts is read from the `$CLAUDE_PROJECT_DIR/` form; a wiring of
    // another hook, or none, is not the guard.
    #[test]
    fn the_guard_is_found_in_the_wiring() {
        let settings = json!({"hooks": {"PreToolUse": [{"matcher": "Bash", "hooks": [
            {"type": "command", "command": "\"$CLAUDE_PROJECT_DIR/.agents/harness/bin/bootstrap\" hook guard", "timeout": 10}
        ]}]}});
        let (command, path) = guard_command(&settings).unwrap();
        assert!(command.ends_with("hook guard"));
        assert_eq!(path, ".agents/harness/bin/bootstrap");
        let other = json!({"hooks": {"PreToolUse": [{"hooks": [{"type": "command", "command": "\"$CLAUDE_PROJECT_DIR/x\" hook other"}]}]}});
        assert!(guard_command(&other).is_none());
        assert!(guard_command(&json!({})).is_none());
    }

    // The settings of the temporary repository call the clone's guard (not the temporary repository's) and allow the command.
    #[test]
    fn the_probe_calls_the_guard_of_the_clone_and_allows_the_command() {
        let settings = json!({"hooks": {"PreToolUse": [{"matcher": "Bash", "hooks": [
            {"type": "command", "command": "\"$CLAUDE_PROJECT_DIR/.agents/harness/bin/bootstrap\" hook guard", "timeout": 10}
        ]}]}, "permissions": {"deny": ["Read(./.env)"]}});
        let probe = probe_settings(&settings, "/work/clone");
        assert_eq!(
            probe["hooks"]["PreToolUse"][0]["hooks"][0]["command"],
            "\"/work/clone/.agents/harness/bin/bootstrap\" hook guard"
        );
        assert_eq!(probe["permissions"], json!({"allow": [ALLOW]}));
    }

    // The cell follows the reading of the launch: the guard's stop passes, a command that ran fails (whatever else the stream
    // shows), a command never tried and one refused without a hook leave it not checked with their own reasons.
    #[test]
    fn the_cell_follows_the_reading_of_the_launch() {
        use crate::agents::doctor::row::{FAIL, PASS, UNCHECKED};
        let mut reasons = Vec::new();
        for (stopped, want, ids) in [
            (Stopped::ByTheGuard, PASS, 3),
            (Stopped::Ran, FAIL, 1),
            (Stopped::Refused, UNCHECKED, 3),
            (Stopped::NotTried, UNCHECKED, 2),
        ] {
            let mut draft = Draft::new(DECLS);
            put_stop(&mut draft, stopped);
            assert_eq!(draft.conds.verdict("invocation"), want, "{stopped:?}");
            assert_eq!(draft.conds.into_vec().len(), ids, "{stopped:?}");
            if want == UNCHECKED {
                let said = launch::invocation_reason(&draft.evidence);
                assert!(
                    said.contains("--with-ai=H04") && !reasons.contains(&said),
                    "{stopped:?}: {said}"
                );
                reasons.push(said);
            }
        }
    }
}
