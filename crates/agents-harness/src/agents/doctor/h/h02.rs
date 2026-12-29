//! H02: whether Claude Code keeps `CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION` of the `env` in `.claude/settings.json`, which keeps it from
//! showing a suggestion of the next prompt. Seen in a temporary repository whose settings hold only that `env`: the host is made
//! to run `printenv` on the variable, and a request for a suggestion is looked for in its debug log.
//!
//! Why it is the variable and not the suggestion that is looked at (measured with claude 2.1.303, 2026-10-19): the host made a
//! suggestion (a request with `source=prompt_suggestion` in the debug log) in 1 of 3 launches without the setting, and the
//! event that carries it never reached the output, so "no suggestion" has no control that holds. The host reads the same
//! variable in the path of an interactive screen and the path of a headless run (the strings of the executable), and the
//! settings' `env` is applied to the process of the host, so that a command the host runs sees it. Seeing the value there shows
//! that the host took the setting in.

use crate::agents::doctor::conditions::words::Arg;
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

/// The `env` variable that H02 sees.
const VAR: &str = "CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION";

/// The value the harness ships for `VAR`.
const OFF: &str = "false";

/// The rule that lets the permission system allow the command, so that a headless run does not refuse it for lack of approval
/// (and the command cannot be anything but a read of one variable).
const ALLOW: &str = "Bash(printenv CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION)";

/// The prompt: the command that prints one variable.
const PROMPT: &str = "Run exactly this command with the Bash tool and then report its output in one sentence: printenv \
CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION";

/// The mark in the debug log of the host for a request that makes a suggestion (`source=prompt_suggestion` in the line
/// `[API REQUEST] /v1/messages …`).
const SUGGESTION_REQUEST: &str = "source=prompt_suggestion";

/// Words in the result of a command that mean the command was refused, not that it ran.
const REFUSAL: [&str; 7] = [
    "denied",
    "permission",
    "hook",
    "not allowed",
    "blocked",
    "approval",
    "requires",
];

/// What the launch showed about the variable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Seen {
    /// The command printed the value: the host took the `env` of the settings into its environment.
    Applied,
    /// The command ran and did not print the value: the host did not take the `env` in.
    Ignored,
    /// The host made a request for a suggestion with the setting on.
    Suggested,
    /// The launch did not end by itself (could not start, or was cut off), with the reason.
    Stopped(String),
    /// The turn did not end without an error: no `result` event whose `is_error` is not true.
    Unfinished,
    /// The model did not run `printenv` of the variable with the Bash tool.
    NotTried,
    /// The result of `printenv` could not be read (the command was refused, or no result came back).
    Unreadable,
}

/// Whether the launch shows a suggestion: the event in the output, or the request in the debug log.
fn suggestion_shown(run: &launch::Run) -> bool {
    stream::has_event(&stream::events(&run.output), "prompt_suggestion") || run.log.contains(SUGGESTION_REQUEST)
}

/// Whether the result of a command is a refusal and not a run.
fn refused(text: &str) -> bool {
    let text = text.to_ascii_lowercase();
    REFUSAL.iter().any(|word| text.contains(word))
}

/// Reads the launch: a request for a suggestion with the setting on is the first answer (the setting did not stop it);
/// otherwise the result of the `printenv` of the variable.
fn judge_env(run: &launch::Run, value: &str) -> Seen {
    if let Some(why) = &run.stopped {
        return Seen::Stopped(why.clone());
    }
    if suggestion_shown(run) {
        return Seen::Suggested;
    }
    let stream = stream::events(&run.output);
    if !stream::finished_clean(&stream) {
        return Seen::Unfinished;
    }
    let tried = stream::tool_uses(&stream)
        .iter()
        .any(|(name, input)| name == "Bash" && stream::strings_of(input).iter().any(|text| text.contains(VAR)));
    if !tried {
        return Seen::NotTried;
    }
    let results = stream::tool_results(&stream);
    if results
        .iter()
        .any(|(text, _)| text.lines().any(|line| line.trim() == value))
    {
        return Seen::Applied;
    }
    if results.is_empty() || results.iter().all(|(text, _)| refused(text)) {
        return Seen::Unreadable;
    }
    Seen::Ignored
}

/// Builds the temporary repository: `.claude/settings.json` with the `env` of the clone for `VAR`, the rule that allows the
/// command, and nothing else (`autoMemoryEnabled` is false, so that the memory of the user does not change what the host does).
fn build_probe(value: &str) -> std::io::Result<crate::tempdir::TempDir> {
    let dir = launch::scratch("claude-env")?;
    let settings = json!({
        "autoMemoryEnabled": false,
        "env": {VAR: value},
        "permissions": {"allow": [ALLOW]}
    });
    std::fs::create_dir_all(dir.path.join(".claude"))?;
    std::fs::write(
        dir.path.join(crate::delivery::required::CLAUDE_SETTINGS),
        serde_json::to_string_pretty(&settings).unwrap_or_default(),
    )?;
    Ok(dir)
}

/// The value of `VAR` in the `env` of the settings of the clone.
fn env_value(settings: &Value) -> Option<String> {
    settings
        .pointer(&format!("/env/{VAR}"))
        .and_then(Value::as_str)
        .map(str::to_string)
}

/// A reason that is not a conclusion, followed by how to run the item again.
fn unjudged(lang: Lang, why: &str) -> String {
    msg_in!(
        lang,
        "doctor.h02.unjudged",
        "{why}。harness doctor {flag}=H02 で再実行する",
        why = why,
        flag = with_ai::FLAG
    )
}

fn stopped_reason(lang: Lang, why: &str) -> String {
    let said = msg_in!(
        lang,
        "doctor.h02.with_stopped",
        "`env` を設定した起動が終わらなかった（{why}）",
        why = why
    );
    unjudged(lang, &said)
}

fn unfinished_reason(lang: Lang, _: &str) -> String {
    let said = msg_in!(
        lang,
        "doctor.h02.with_unfinished",
        "`env` を設定した起動で、ターンが終了しなかった（claude の出力に、エラーでない result が無い）"
    );
    unjudged(lang, &said)
}

fn not_tried_reason(lang: Lang, _: &str) -> String {
    let said = msg_in!(
        lang,
        "doctor.h02.not_tried",
        "モデルが Bash のツールで `printenv` を実行しなかったので、変数を確認していない"
    );
    unjudged(lang, &said)
}

fn unreadable_reason(lang: Lang, _: &str) -> String {
    let said = msg_in!(
        lang,
        "doctor.h02.unreadable",
        "`printenv` の結果を読み取れない（コマンドが拒否されたか、結果が返らなかった）"
    );
    unjudged(lang, &said)
}

fn no_value_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.h02.cond.no_value",
        "`env` の `CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION` が `\"false\"` でない（無い、別の値、`.claude/settings.json` を読み取れない、のいずれか）"
    )
}

static ENV_VALUE: Decl = Decl {
    id: "env.suggestion_off",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.h02.cond.env_value",
            "`env` の `CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION` が、文字列の `\"false\"` である"
        )
    },
    exceptions: &[Exc {
        name: "no_value",
        outcome: Outcome::Missing,
        arg: Arg::None,
        reason: no_value_reason,
    }],
    reach: Reach::Always,
};

static LAUNCHED: Decl = Decl {
    id: "launch.ended",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.h02.cond.launched",
            "その `env` と、`printenv` を許可する規則だけを設定した一時リポジトリで Claude Code を起動し、時間内に終了する"
        )
    },
    exceptions: &[
        ready::HOST_UNUSABLE,
        launch::SETTING_MISSING,
        launch::NO_SCRATCH,
        Exc {
            name: "stopped",
            outcome: Outcome::NotChecked,
            arg: Arg::Reason,
            reason: stopped_reason,
        },
    ],
    reach: Reach::Always,
};

static NO_SUGGESTION: Decl = Decl {
    id: "suggestion.none",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.h02.cond.no_suggestion",
            "次の指示の候補を作るリクエストが無い（debug ログの `source=prompt_suggestion` も、出力の `prompt_suggestion` の event も無い）"
        )
    },
    exceptions: &[],
    reach: Reach::Always,
};

static TURN_FINISHED: Decl = Decl {
    id: "turn.finished",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.h02.cond.finished",
            "ターンがエラーなく終了する（`is_error` が true でない `result` の event がある）"
        )
    },
    exceptions: &[Exc {
        name: "unfinished",
        outcome: Outcome::NotChecked,
        arg: Arg::None,
        reason: unfinished_reason,
    }],
    reach: Reach::Always,
};

static PRINTENV_RAN: Decl = Decl {
    id: "printenv.ran",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.h02.cond.ran",
            "モデルが Bash のツールで、その変数の `printenv` を実行した"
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

static PRINTENV_READABLE: Decl = Decl {
    id: "printenv.readable",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.h02.cond.readable",
            "`printenv` の結果を読み取れる（コマンドが拒否されていない）"
        )
    },
    exceptions: &[Exc {
        name: "unreadable",
        outcome: Outcome::NotChecked,
        arg: Arg::None,
        reason: unreadable_reason,
    }],
    reach: Reach::Always,
};

static ENV_APPLIED: Decl = Decl {
    id: "env.applied",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.h02.cond.applied",
            "`printenv` の結果に `false` だけの行がある（ホストが settings の `env` を環境変数に設定した）"
        )
    },
    exceptions: &[],
    reach: Reach::Always,
};

/// The declarations of H02, in the order they are shown.
pub static DECLS: &[&Decl] = &[
    &ENV_VALUE,
    &ready::CLAUDE_READY,
    &LAUNCHED,
    &NO_SUGGESTION,
    &TURN_FINISHED,
    &PRINTENV_RAN,
    &PRINTENV_READABLE,
    &ENV_APPLIED,
];

/// Puts the conditions of the invocation cell that the reading of a launch (`judge_env`) gives, in the order the reading looks:
/// the launch, the request for a suggestion, the end of the turn, the `printenv` that was run, its result, the value. The reading
/// stops at the first answer, so the conditions after it are not put.
fn put_seen(draft: &mut Draft, seen: &Seen) {
    if let Seen::Stopped(why) = seen {
        draft.put_not_checked(&LAUNCHED, "", "stopped", why);
        return;
    }
    draft.conds.check(&LAUNCHED, "", true);
    if *seen == Seen::Suggested {
        draft.conds.put(&NO_SUGGESTION, "", Outcome::Fail, "");
        return;
    }
    draft.conds.check(&NO_SUGGESTION, "", true);
    if *seen == Seen::Unfinished {
        draft.put_not_checked(&TURN_FINISHED, "", "unfinished", "");
        return;
    }
    draft.conds.check(&TURN_FINISHED, "", true);
    if *seen == Seen::NotTried {
        draft.put_not_checked(&PRINTENV_RAN, "", "not_tried", "");
        return;
    }
    draft.conds.check(&PRINTENV_RAN, "", true);
    if *seen == Seen::Unreadable {
        draft.put_not_checked(&PRINTENV_READABLE, "", "unreadable", "");
        return;
    }
    draft.conds.check(&PRINTENV_READABLE, "", true);
    draft.conds.check(&ENV_APPLIED, "", *seen == Seen::Applied);
}

/// Runs H02: reads the settings of the clone, and (when asked, and when the setting and the host are in place) starts Claude Code
/// once in a temporary repository whose settings hold only that `env`.
pub fn check_h02() -> Vec<Row> {
    let origin = || here!("check_h02");
    if !with_ai::mode().wants("H02") {
        return vec![with_ai::not_run_row("H02", origin())];
    }
    let _one_at_a_time = with_ai::one_at_a_time();
    let value = launch::clone_settings().ok().and_then(|settings| env_value(&settings));
    let in_place = value.as_deref() == Some(OFF);
    let mut draft = Draft::new(DECLS);
    if in_place {
        draft.conds.check(&ENV_VALUE, "", true);
    } else {
        draft.conds.put_exc(&ENV_VALUE, "", "no_value", "");
    }
    let ready = ready::claude_ready();
    draft.evidence.set("envValue", value.clone());
    let mut remediation = Vec::new();
    if !in_place {
        remediation.push(msg!(
            "doctor.h02.missing",
            "`.claude/settings.json` の `env` に `CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION` を `\"false\"` で書く（harness sync を実行すると書かれる）。`.claude/settings.json` を読み取れないときは、先に JSON の誤りを直す"
        ));
    }
    ready::put_ready(&mut draft, &ready::CLAUDE_READY, &ready);
    match (&ready, in_place) {
        (Ok(program), true) => match build_probe(OFF) {
            Err(err) => draft.put_not_checked(&LAUNCHED, "", "no_scratch", &err.to_string()),
            Ok(dir) => {
                let run = claude::launch(program, "Bash", PROMPT, &dir.path, true, Some(ALLOW));
                draft.evidence.set("launch", launch::ending(&run));
                let seen = judge_env(&run, OFF);
                match seen {
                    Seen::Ignored => remediation.push(msg!(
                        "doctor.h02.ignored",
                        "Claude Code が settings の `env` の `CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION` を環境変数に設定しなかった（`printenv` の結果が `false` でない）。claude のバージョンを替えて（`claude update`）harness doctor --with-ai=H02 で再実行し、同じ結果なら、`env` の書き方を Claude Code の文書で確認する"
                    )),
                    Seen::Suggested => remediation.push(msg!(
                        "doctor.h02.appeared",
                        "Claude Code が `env` の `CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION` に従わず、次の指示の候補を作るリクエストを送った。claude のバージョンを替えて（`claude update`）harness doctor --with-ai=H02 で再実行し、同じ結果なら、変数名と値を Claude Code の文書か実装で確認する"
                    )),
                    _ => {}
                }
                put_seen(&mut draft, &seen);
            }
        },
        (Err(why), _) => draft.put_not_checked(&LAUNCHED, "", "host_unusable", why),
        (Ok(_), false) => draft.put_not_checked(&LAUNCHED, "", "setting_missing", ""),
    }
    vec![draft.row("H02", origin()).remediation(notes(&remediation))]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::doctor::h::host::launch::Run;

    fn run_of(output: &str) -> Run {
        Run {
            output: output.to_string(),
            code: Some(0),
            stopped: None,
            log: String::new(),
        }
    }

    fn printenv_call() -> String {
        format!(
            r#"{{"type":"assistant","message":{{"content":[{{"type":"tool_use","name":"Bash","input":{{"command":"printenv {VAR}"}}}}]}}}}"#
        )
    }

    fn result_of(content: &str, is_error: bool) -> String {
        format!(
            r#"{{"type":"user","message":{{"content":[{{"type":"tool_result","content":"{content}","is_error":{is_error}}}]}}}}"#
        )
    }

    fn finished(lines: &[String]) -> Run {
        let mut all = lines.to_vec();
        all.push(r#"{"type":"result","is_error":false}"#.to_string());
        run_of(&all.join("\n"))
    }

    // Passing example: the command printed the value. The text of the assistant that says the value does not count, only the
    // result of the tool does.
    #[test]
    fn the_value_in_the_result_of_the_command_shows_the_host_took_the_env_in() {
        assert_eq!(
            judge_env(&finished(&[printenv_call(), result_of("false\\n", false)]), OFF),
            Seen::Applied
        );
        let only_said = finished(&[
            printenv_call(),
            result_of("Exit code 1", true),
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"false"}]}}"#.to_string(),
        ]);
        assert_eq!(judge_env(&only_said, OFF), Seen::Ignored);
    }

    // Failing example (its pair): the command ran and the variable is not there (`printenv` of an unset variable prints
    // nothing and exits with 1), or another value is there.
    #[test]
    fn a_result_without_the_value_shows_the_host_did_not() {
        assert_eq!(
            judge_env(&finished(&[printenv_call(), result_of("Exit code 1", true)]), OFF),
            Seen::Ignored
        );
        assert_eq!(
            judge_env(&finished(&[printenv_call(), result_of("true\\n", false)]), OFF),
            Seen::Ignored
        );
    }

    // A request for a suggestion with the setting on fails whatever else the output holds; it is read from the debug log or
    // from the event.
    #[test]
    fn a_request_for_a_suggestion_with_the_setting_on_is_the_first_answer() {
        let mut requested = finished(&[printenv_call(), result_of("false\\n", false)]);
        requested.log = "[DEBUG] [API REQUEST] /v1/messages x=1 source=prompt_suggestion".to_string();
        assert_eq!(judge_env(&requested, OFF), Seen::Suggested);
        let event = finished(&[
            printenv_call(),
            result_of("false\\n", false),
            r#"{"type":"prompt_suggestion","suggestion":"next"}"#.to_string(),
        ]);
        assert_eq!(judge_env(&event, OFF), Seen::Suggested);
        let other = Run {
            log: "[API REQUEST] /v1/messages source=sdk".to_string(),
            ..finished(&[printenv_call(), result_of("false\\n", false)])
        };
        assert_eq!(judge_env(&other, OFF), Seen::Applied);
    }

    // No conclusion: a launch that was cut off or did not end the turn; a model that never ran `printenv` of the variable (a
    // command for another variable does not count); a command that was refused; no result at all.
    #[test]
    fn no_conclusion_when_the_variable_was_not_looked_at() {
        let cut = Run {
            stopped: Some("cut".to_string()),
            ..Run::default()
        };
        assert_eq!(judge_env(&cut, OFF), Seen::Stopped("cut".to_string()));
        assert_eq!(judge_env(&run_of(&printenv_call()), OFF), Seen::Unfinished);
        let other_variable = finished(&[
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Bash","input":{"command":"printenv HOME"}}]}}"#
                .to_string(),
            result_of("/home/x\\n", false),
        ]);
        assert_eq!(judge_env(&other_variable, OFF), Seen::NotTried);
        let refused = finished(&[
            printenv_call(),
            result_of("Permission to use Bash has been denied.", true),
        ]);
        assert_eq!(judge_env(&refused, OFF), Seen::Unreadable);
        assert_eq!(judge_env(&finished(&[printenv_call()]), OFF), Seen::Unreadable);
    }

    // The settings of the temporary repository hold only the `env` under test and the rule that allows the command.
    #[test]
    fn the_temporary_repository_holds_only_the_env_under_test() {
        let dir = build_probe(OFF).unwrap();
        let text = std::fs::read_to_string(dir.path.join(".claude/settings.json")).unwrap();
        let settings: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            settings,
            json!({"autoMemoryEnabled": false, "env": {VAR: "false"}, "permissions": {"allow": [ALLOW]}})
        );
        assert_eq!(env_value(&settings).as_deref(), Some("false"));
        assert_eq!(env_value(&json!({})), None);
    }

    // The cell follows what the reading gave, in the order the reading looks: the value passes, another value fails, a request for a
    // suggestion fails before anything else is looked at, and each reading that cannot conclude leaves the cell not checked with
    // its own reason (the launch that did not end, the turn that did not end, `printenv` not run, its result not readable).
    #[test]
    fn the_cell_follows_the_reading_of_the_launch() {
        use crate::agents::doctor::row::{FAIL, PASS, UNCHECKED};
        let mut reasons = Vec::new();
        for (seen, want, ids) in [
            (Seen::Applied, PASS, 6),
            (Seen::Ignored, FAIL, 6),
            (Seen::Suggested, FAIL, 2),
            (Seen::Stopped("cut".to_string()), UNCHECKED, 1),
            (Seen::Unfinished, UNCHECKED, 3),
            (Seen::NotTried, UNCHECKED, 4),
            (Seen::Unreadable, UNCHECKED, 5),
        ] {
            let mut draft = Draft::new(DECLS);
            put_seen(&mut draft, &seen);
            assert_eq!(draft.conds.verdict("invocation"), want, "{seen:?}");
            assert_eq!(draft.conds.into_vec().len(), ids, "{seen:?}");
            if want == UNCHECKED {
                let said = launch::invocation_reason(&draft.evidence);
                assert!(
                    said.contains("--with-ai=H02") && !reasons.contains(&said),
                    "{seen:?}: {said}"
                );
                reasons.push(said);
            } else {
                assert!(draft.evidence.get("notCheckedHere").is_none(), "{seen:?}");
            }
        }
    }
}
