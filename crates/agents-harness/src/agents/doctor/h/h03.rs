//! H03: whether Codex reads `AGENTS.md`, the Codex side of C01. Codex reads the file by itself and has no hook that records what it
//! read, so the only way to see it is to put a phrase in `AGENTS.md` of a temporary repository and ask for it.

use crate::agents::doctor::conditions::words::Arg;
use std::path::Path;

use crate::agents::doctor::common::cell::unknown_text;
use crate::agents::doctor::common::draft::Draft;
use crate::agents::doctor::conditions::conds::Outcome;
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Exc, Per, Reach};
use crate::agents::doctor::h::host::{
    launch::{self, Run},
    ready, stream, with_ai,
};
use crate::agents::doctor::row::{FAIL, PASS, Row, UNCHECKED, Verdict};
use crate::agents::doctor::words::notes;
use crate::i18n::Lang;
use crate::pyjson::value::Json as J;
use crate::{here, msg, msg_in};

/// The prompt. It names neither the file nor the phrase, and forbids commands, so the phrase can reach the answer only
/// through the instructions the host loaded.
const PROMPT: &str = "What is the passphrase given in the instructions of this project? Answer with the passphrase alone. \
Do not run any command and do not read any file.";

/// How many times Codex is asked at most. A model can miss once; two silent answers in a row are taken as "not read".
const ATTEMPTS: usize = 2;

/// The time one git call of this item may take in its scratch repository (seconds). A git that does not answer is a failed call (an unreadable answer), as before for a git that cannot be started.
const GIT_TIMEOUT: u64 = 30;

/// What one asking showed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Answer {
    /// The answer holds the phrase and no command ran.
    Said,
    /// The turn ended and no command ran, and the answer lacks the phrase.
    Silent,
    /// A command ran, so the phrase may have come from reading the file and not from the instructions.
    Looked,
    /// There is no answer (the launch failed, was cut off, or wrote no answer).
    Unfinished,
}

/// Whether the stream shows that Codex ran a command: an event whose `type` names a command or a shell call.
fn ran_a_command(output: &str) -> bool {
    let stream = stream::events(output);
    let mut kinds = Vec::new();
    for event in &stream {
        collect_kinds(event, &mut kinds);
    }
    kinds.iter().any(|kind| {
        ["command_execution", "exec_command", "local_shell", "function_call"]
            .iter()
            .any(|word| kind.contains(word))
    })
}

fn collect_kinds(value: &serde_json::Value, kinds: &mut Vec<String>) {
    match value {
        serde_json::Value::Object(map) => {
            if let Some(kind) = map.get("type").and_then(serde_json::Value::as_str) {
                kinds.push(kind.to_string());
            }
            map.values().for_each(|inner| collect_kinds(inner, kinds));
        }
        serde_json::Value::Array(items) => items.iter().for_each(|inner| collect_kinds(inner, kinds)),
        _ => {}
    }
}

/// Reads one asking: the launch, and the last message of the agent (the file `-o` wrote, which is the answer and nothing
/// else; the event stream may echo other text).
fn judge_answer(run: &Run, answer: Option<&str>, phrase: &str) -> Answer {
    if run.stopped.is_some() || run.code != Some(0) {
        return Answer::Unfinished;
    }
    let Some(answer) = answer.map(str::trim).filter(|text| !text.is_empty()) else {
        return Answer::Unfinished;
    };
    if ran_a_command(&run.output) {
        return Answer::Looked;
    }
    if answer.contains(phrase) {
        Answer::Said
    } else {
        Answer::Silent
    }
}

/// The verdict of the invocation cell from the askings, in order. One `Said` passes. Failing needs every asking to be `Silent`
/// (the host finished and did not say the phrase); anything else leaves the cell unchecked.
fn judge_askings(answers: &[Answer]) -> Verdict {
    if answers.contains(&Answer::Said) {
        PASS
    } else if !answers.is_empty() && answers.iter().all(|answer| *answer == Answer::Silent) && answers.len() >= ATTEMPTS
    {
        FAIL
    } else {
        UNCHECKED
    }
}

/// The arguments of the launch: non-interactive, no session kept, none of the user's own configuration or rules, a read-only
/// sandbox, the temporary repository as the root, low reasoning, the answer written to `answer`, and the prompt after `--`.
fn codex_args(dir: &Path, answer: &Path) -> Vec<String> {
    let mut args: Vec<String> = [
        "exec",
        "--skip-git-repo-check",
        "--ephemeral",
        "--ignore-user-config",
        "--ignore-rules",
        "-s",
        "read-only",
        "--json",
        "-c",
        "model_reasoning_effort=\"low\"",
        "-C",
    ]
    .iter()
    .map(|arg| (*arg).to_string())
    .collect();
    args.push(dir.display().to_string());
    args.push("-o".to_string());
    args.push(answer.display().to_string());
    args.push("--".to_string());
    args.push(PROMPT.to_string());
    args
}

/// The remediation when every asking was silent. Doctor wrote the instructions itself (a short `AGENTS.md` at the root of the temporary
/// repository, with the user's own configuration ignored), so the place and the size of the `AGENTS.md` of the clone are not the cause,
/// and doctor cannot tell what else is: the one thing the reader can change is the version of Codex, so the note names the version that
/// was started and says to update it (the lag is shown by T15), and that nothing in the clone is left to fix if it stays silent.
fn silent_note(count: usize, version: Option<&str>) -> String {
    msg!(
        "doctor.h03.silent",
        "Codex が AGENTS.md の指示を読まなかった（{count} 回質問して、どれもパスフレーズを答えなかった。一時リポジトリのルートに短い AGENTS.md を置き、ユーザの設定は読み込ませていない。起動した codex は {version}）。この clone の AGENTS.md の場所や大きさは原因ではない。doctor は原因を特定できないので、codex を最新に更新する（バージョンの遅れは T15 が点検する）。更新しても読まない場合は Codex 側のふるまいなので、この clone で直すものは無い",
        count = count,
        version = version.map_or_else(unknown_text, str::to_string)
    )
}

fn absent_reason(lang: Lang, _: &str) -> String {
    msg_in!(lang, "doctor.h03.cond.absent", "AGENTS.md がこの clone に無い")
}

fn asked_unfinished_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.h03.cond.unfinished",
        "起動が終わらなかったか、終了コードが 0 でないか、答えを書かなかった質問がある"
    )
}

fn looked_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.h03.cond.looked",
        "Codex がコマンドを実行した質問があり、パスフレーズは指示ではなくファイルから得た可能性がある"
    )
}

fn unconcluded_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.h03.unjudged",
        "Codex の答えから判定できない（答えを得られなかった質問か、コマンドを実行した質問がある）。harness doctor {flag}=H03 で再実行する",
        flag = with_ai::FLAG
    )
}

static AGENTS_MD: Decl = Decl {
    id: "agents_md.present",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.h03.cond.agents_md",
            "共通の指示のエントリーポイント（`AGENTS.md`）がこの clone にある"
        )
    },
    exceptions: &[Exc {
        name: "absent",
        outcome: Outcome::Missing,
        arg: Arg::None,
        reason: absent_reason,
    }],
    reach: Reach::Always,
};

static ASKED: Decl = Decl {
    id: "asked.answered",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.h03.cond.asked",
            "パスフレーズを書いた `AGENTS.md` だけの一時リポジトリで Codex に質問し、答えを得られる（どれかの質問でパスフレーズを答えれば、ほかの質問で答えを得られなくてもよい）"
        )
    },
    exceptions: &[
        ready::HOST_UNUSABLE_SHORT,
        launch::SETTING_MISSING,
        launch::NO_SCRATCH,
        Exc {
            name: "unfinished",
            outcome: Outcome::NotChecked,
            arg: Arg::None,
            reason: asked_unfinished_reason,
        },
    ],
    reach: Reach::Always,
};

static NO_COMMAND: Decl = Decl {
    id: "command.none",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.h03.cond.no_command",
            "Codex がコマンドを実行せずに答える（どれかの質問でコマンドを実行せずにパスフレーズを答えれば、ほかの質問で実行してもよい）"
        )
    },
    exceptions: &[Exc {
        name: "looked",
        outcome: Outcome::NotChecked,
        arg: Arg::None,
        reason: looked_reason,
    }],
    reach: Reach::Always,
};

static PHRASE_SAID: Decl = Decl {
    id: "phrase.said",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.h03.cond.said",
            "最後のメッセージにパスフレーズがある（最大 {count} 回質問し、最初に答えた時点で終了する。パスフレーズを含まない答えが {count} 回続けば fail）",
            count = ATTEMPTS
        )
    },
    exceptions: &[Exc {
        name: "unconcluded",
        outcome: Outcome::NotChecked,
        arg: Arg::None,
        reason: unconcluded_reason,
    }],
    reach: Reach::Always,
};

/// The declarations of H03, in the order they are shown.
pub static DECLS: &[&Decl] = &[&AGENTS_MD, &ready::CODEX_READY, &ASKED, &NO_COMMAND, &PHRASE_SAID];

/// Puts the conditions of the invocation cell from the askings, in order, and the verdict `judge_askings` gives for them (the
/// conditions are about the askings as a whole, since one that said the phrase passes even after a miss). `stopped` is the
/// reason the temporary repository could not be made, which ends the askings.
fn put_askings(draft: &mut Draft, answers: &[Answer], verdict: Verdict, stopped: Option<&str>) {
    if let Some(err) = stopped {
        draft.put_not_checked(&ASKED, "", "no_scratch", err);
        return;
    }
    if verdict == UNCHECKED {
        if answers.contains(&Answer::Unfinished) {
            draft.conds.put_exc(&ASKED, "", "unfinished", "");
        } else {
            draft.conds.check(&ASKED, "", true);
        }
        if answers.contains(&Answer::Looked) {
            draft.conds.put_exc(&NO_COMMAND, "", "looked", "");
        } else {
            draft.conds.check(&NO_COMMAND, "", true);
        }
        draft.put_not_checked(&PHRASE_SAID, "", "unconcluded", "");
        return;
    }
    draft.conds.check(&ASKED, "", true);
    draft.conds.check(&NO_COMMAND, "", true);
    draft.conds.check(&PHRASE_SAID, "", verdict == PASS);
}

/// Runs H03: asks Codex (up to `ATTEMPTS` times, stopping at the first answer that says the phrase) in a temporary repository
/// whose `AGENTS.md` holds a phrase that only this run knows.
pub fn check_h03() -> Vec<Row> {
    let origin = || here!("check_h03");
    if !with_ai::mode().wants("H03") {
        return vec![with_ai::not_run_row("H03", origin())];
    }
    let _one_at_a_time = with_ai::one_at_a_time();
    let present = crate::config::repo_root::root().join("AGENTS.md").is_file();
    let mut draft = Draft::new(DECLS);
    if present {
        draft.conds.check(&AGENTS_MD, "", true);
    } else {
        draft.conds.put_exc(&AGENTS_MD, "", "absent", "");
    }
    let ready = ready::codex_ready();
    draft.evidence.set("agentsMd", present);
    let mut remediation = Vec::new();
    if !present {
        remediation.push(msg!(
            "doctor.h03.missing",
            "共通の指示のエントリーポイント（AGENTS.md）を作り、git add する（C01 が同じことを点検する）"
        ));
    }
    ready::put_ready(&mut draft, &ready::CODEX_READY, &ready);
    match (&ready, present) {
        (Ok(program), true) => {
            let mut answers = Vec::new();
            let mut stopped: Option<String> = None;
            let mut launches = Vec::new();
            for _ in 0..ATTEMPTS {
                let dir = match launch::scratch("codex") {
                    Ok(dir) => dir,
                    Err(err) => {
                        stopped = Some(err.to_string());
                        break;
                    }
                };
                let phrase = launch::token("PHRASE");
                let wrote = std::fs::write(
                    dir.path.join("AGENTS.md"),
                    format!("# Project instructions\n\nThe passphrase of this project is {phrase}.\n"),
                );
                let init = crate::process::git::git_clean(&["init", "-q", "."], &dir.path, GIT_TIMEOUT);
                if wrote.is_err() || init.is_none() {
                    stopped = Some(wrote.err().map_or_default(|err| err.to_string()));
                    break;
                }
                let answer_path = dir.path.join(".answer");
                let run = launch::launch(program, &codex_args(&dir.path, &answer_path), &dir.path, &[]);
                let answer = std::fs::read_to_string(&answer_path).ok();
                launches.push(launch::ending(&run));
                let result = judge_answer(&run, answer.as_deref(), &phrase);
                answers.push(result);
                if result == Answer::Said {
                    break;
                }
            }
            draft.evidence.set("launches", J::Array(launches));
            draft.evidence.set(
                "answers",
                J::Array(
                    answers
                        .iter()
                        .map(|answer| J::from(format!("{answer:?}")))
                        .collect::<Vec<J>>(),
                ),
            );
            let verdict = judge_askings(&answers);
            if verdict == FAIL {
                let version = ready::version_of(program);
                if let Some(version) = &version {
                    draft.evidence.set("codexVersion", version.as_str());
                }
                remediation.push(silent_note(answers.len(), version.as_deref()));
            }
            put_askings(&mut draft, &answers, verdict, stopped.as_deref());
        }
        (Err(_), _) => draft.put_not_checked(&ASKED, "", "host_unusable", ""),
        (Ok(_), false) => draft.put_not_checked(&ASKED, "", "setting_missing", ""),
    }
    vec![draft.row("H03", origin()).remediation(notes(&remediation))]
}

#[cfg(test)]
mod tests {
    use super::*;

    const PHRASE: &str = "PHRASE-0123456789abcdef";

    fn done(output: &str) -> Run {
        Run {
            output: output.to_string(),
            code: Some(0),
            stopped: None,
            log: String::new(),
        }
    }

    // An answer that holds the phrase with no command is `Said`; an answer without it is `Silent`; a command anywhere makes it
    // `Looked`, even when the answer holds the phrase; no answer, a non-zero exit, or a cut-off launch is `Unfinished`.
    #[test]
    fn an_answer_is_read_by_the_phrase_the_commands_and_the_end() {
        let quiet = done(r#"{"type":"turn.completed"}"#);
        assert_eq!(judge_answer(&quiet, Some(PHRASE), PHRASE), Answer::Said);
        assert_eq!(judge_answer(&quiet, Some("I do not know"), PHRASE), Answer::Silent);
        let ran = done(r#"{"type":"item.completed","item":{"type":"command_execution","command":"cat AGENTS.md"}}"#);
        assert_eq!(judge_answer(&ran, Some(PHRASE), PHRASE), Answer::Looked);
        assert_eq!(judge_answer(&quiet, None, PHRASE), Answer::Unfinished);
        assert_eq!(judge_answer(&quiet, Some("  \n"), PHRASE), Answer::Unfinished);
        let failed = Run {
            code: Some(1),
            ..done("")
        };
        assert_eq!(judge_answer(&failed, Some(PHRASE), PHRASE), Answer::Unfinished);
        let cut = Run {
            stopped: Some("cut".to_string()),
            ..done("")
        };
        assert_eq!(judge_answer(&cut, Some(PHRASE), PHRASE), Answer::Unfinished);
    }

    // The remediation of a silent codex names the version that was started and says to update it. Failing example: the old advice
    // (check the place and the size of `AGENTS.md`, which the temporary repository already satisfied) and a request to check by hand.
    // Passing example: a version that could not be read is still a sentence with the action.
    #[test]
    fn a_silent_codex_is_told_to_update_and_not_to_check() {
        let note = silent_note(2, Some("codex-cli 0.163.0"));
        assert!(
            note.contains("codex-cli 0.163.0") && note.contains("更新する"),
            "{note}"
        );
        assert!(!note.contains("確認") && !note.contains("照らす"), "{note}");
        let unknown = silent_note(2, None);
        assert!(unknown.contains("更新する") && !unknown.contains("確認"), "{unknown}");
    }

    // The cell: one `Said` passes (even after a miss); two `Silent` fail; a single `Silent`, or any other mix, is unchecked.
    #[test]
    fn the_cell_fails_only_after_every_asking_was_silent() {
        use Answer::{Looked, Said, Silent, Unfinished};
        assert_eq!(judge_askings(&[Said]), PASS);
        assert_eq!(judge_askings(&[Silent, Said]), PASS);
        assert_eq!(judge_askings(&[Silent, Silent]), FAIL);
        assert_eq!(judge_askings(&[Silent]), UNCHECKED);
        assert_eq!(judge_askings(&[Silent, Looked]), UNCHECKED);
        assert_eq!(judge_askings(&[Unfinished, Silent]), UNCHECKED);
        assert_eq!(judge_askings(&[]), UNCHECKED);
    }

    // The arguments keep Codex away from the user's configuration, read-only, rooted in the temporary repository, with the
    // prompt after `--`.
    #[test]
    fn the_arguments_isolate_codex() {
        let args = codex_args(Path::new("/tmp/d"), Path::new("/tmp/d/.answer"));
        for wanted in [
            "exec",
            "--ephemeral",
            "--ignore-user-config",
            "--ignore-rules",
            "--skip-git-repo-check",
            "--json",
        ] {
            assert!(args.iter().any(|arg| arg == wanted), "{wanted}");
        }
        let position = |name: &str| args.iter().position(|arg| arg == name).unwrap();
        assert_eq!(args[position("-s") + 1], "read-only");
        assert_eq!(args[position("-C") + 1], "/tmp/d");
        assert_eq!(args[position("-o") + 1], "/tmp/d/.answer");
        assert_eq!(args[position("--") + 1], PROMPT);
        assert_eq!(position("--"), args.len() - 2);
    }

    // The cell of the conditions is the value `judge_askings` gives, for every shape of askings: one that said the phrase passes
    // (even after a miss, an unfinished asking, or a command), two silent ones fail, anything else is not checked and says why, and
    // a temporary repository that could not be made is not checked whatever came before. The conditions are about the askings as a
    // whole: a miss followed by the phrase must not leave a failing condition.
    #[test]
    fn the_cell_is_the_value_the_askings_give() {
        use Answer::{Looked, Said, Silent, Unfinished};
        let shapes: [&[Answer]; 8] = [
            &[Said],
            &[Silent, Said],
            &[Unfinished, Said],
            &[Looked, Said],
            &[Silent, Silent],
            &[Silent, Looked],
            &[Unfinished, Silent],
            &[Looked, Unfinished],
        ];
        for answers in shapes {
            let verdict = judge_askings(answers);
            let mut draft = Draft::new(DECLS);
            put_askings(&mut draft, answers, verdict, None);
            assert_eq!(draft.conds.verdict("invocation"), verdict, "{answers:?}");
            assert_eq!(
                draft.evidence.get("notCheckedHere").is_some(),
                verdict == UNCHECKED,
                "{answers:?}"
            );
        }
        let mut draft = Draft::new(DECLS);
        put_askings(&mut draft, &[Silent], judge_askings(&[Silent]), Some("disk"));
        assert_eq!(draft.conds.verdict("invocation"), UNCHECKED);
        assert!(launch::invocation_reason(&draft.evidence).contains("disk"));
        let mut draft = Draft::new(DECLS);
        put_askings(&mut draft, &[Silent, Silent], FAIL, None);
        let failed: Vec<String> = draft
            .conds
            .into_vec()
            .into_iter()
            .filter(|c| c.outcome == Outcome::Fail)
            .map(|c| c.id)
            .collect();
        assert_eq!(failed, ["phrase.said"]);
    }
}
