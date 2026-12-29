//! C30: the checks before commit (the settings).

use crate::agents::doctor::common::draft::Draft;
use crate::agents::doctor::common::spawn::{own_command, run_with};
use crate::agents::doctor::common::{is_harness, root};
use crate::agents::doctor::conditions::conds::{Conds, Outcome};
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Exc, Per, Reach, same_as_configured};
use crate::agents::doctor::conditions::reused_decls::PROCESS_TIMED_OUT;
use crate::agents::doctor::conditions::words::{Arg, Phrase};
use crate::agents::doctor::row::Row;
use crate::config::{self};
use crate::i18n::{self, Lang};
use crate::pyjson::value::Json as J;
use crate::{here, msg, msg_in};

use super::launch::probe_dir;
use super::pre_commit::{PreCommitSettings, pre_commit_settings};

fn never_run_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.c30.never_run",
        "steps が空で、commit 前のチェックをまだ一度も実行していない"
    )
}

/// The condition of the settings cell: the checks before commit are set up, either with `steps` or, with `steps` empty, by the
/// records of the self-check of the harness. With neither, nothing is set up and the cell is `missing`.
static SET_UP: Decl = Decl {
    id: "set_up",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c30.cond.set_up",
            "[git.pre_commit] steps に step があるか、log/test/ にハーネス自身のチェックの記録（times-*.jsonl）がある"
        )
    },
    exceptions: &[Exc {
        name: "never_run",
        outcome: Outcome::Missing,
        arg: Arg::None,
        reason: never_run_reason,
    }],
    reach: Reach::Always,
};

static INSTALLED_SAME: Decl = same_as_configured(
    "installed.same_as_configured",
    "installed",
    |lang, _| {
        msg_in!(
            lang,
            "doctor.c30.cond.installed_same",
            "「設定」と同じ条件（チェックを実行するのはこの実行ファイルなので、ほかに確認するファイルは無い）"
        )
    },
    Reach::Always,
);

static PROBE_RECORDS: Decl = Decl {
    id: "probe.records",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c30.cond.probe",
            "一時リポジトリで commit 前のチェックを実行すると、終了コード 0 で終わり、所要時間の記録が 1 行以上残る（steps に step があるとき）"
        )
    },
    exceptions: &[PROCESS_TIMED_OUT],
    reach: Reach::Always,
};

static INVOCATION_SAME: Decl = same_as_configured(
    "invocation.same_as_configured",
    "invocation",
    |lang, _| {
        msg_in!(
            lang,
            "doctor.c30.cond.invocation_same",
            "「設定」と同じ条件（steps が空のときは、実行して確認するものが無い）"
        )
    },
    Reach::When(Phrase::EmptySteps),
);

/// The declarations of C30, in the order they are shown.
pub static DECLS: &[&Decl] = &[&SET_UP, &INSTALLED_SAME, &PROBE_RECORDS, &INVOCATION_SAME];

/// C30: whether the duration of checks is kept in JSONL. A setting that turns the checks off gives `disabled`; empty
/// `steps` with no record gives `missing` (nothing is set up); empty `steps` with records gives all `pass`; `steps` set
/// gives the observation of `probe_record`: the runner of the checks before commit is started in a temporary repository
/// with one step, and the invocation cell is whether it left a record there. The records of this clone are not the
/// observation (log/ is not kept in git, so a fresh checkout never has them); they are only listed in the evidence.
pub fn check_c30() -> Vec<Row> {
    let origin = || here!("check_c30");
    let PreCommitSettings { enabled, steps, .. } = pre_commit_settings();
    if !enabled {
        return vec![crate::agents::doctor::row::disabled(
            "C30",
            &msg!(
                "doctor.c30.disabled",
                "[git.pre_commit] enabled = false（commit 前のチェックを実行しない）"
            ),
            None,
            origin(),
        )];
    }
    let mut files: Vec<String> = std::fs::read_dir(root().join("log/test")).map_or_default(|entries| {
        entries
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with("times-") && name.ends_with(".jsonl"))
            .collect()
    });
    files.sort();
    let mut evidence = J::obj();
    evidence
        .set("dir", "log/test")
        .set("files", files.clone())
        .set("writer", own_command("check"));
    if steps.is_empty() {
        if !files.is_empty() {
            let modes: Vec<String> = files
                .iter()
                .map(|name| name.trim_end_matches(".jsonl").replacen("times-", "", 1))
                .collect();
            evidence.set("modes", modes).set(
                "note",
                msg!(
                    "doctor.c30.harness_records",
                    "steps は空。記録はハーネス自身のチェックのもの"
                ),
            );
            let mut conds = Conds::new(DECLS);
            conds.put(&SET_UP, "", Outcome::Pass, "");
            conds.same_as(&INSTALLED_SAME, "configured");
            conds.same_as(&INVOCATION_SAME, "configured");
            return vec![Row::new("C30", origin()).judged(conds).evidence(evidence)];
        }
        evidence.set("note", never_run_reason(i18n::language::current(), ""));
        let remediation = if is_harness() {
            msg!(
                "doctor.c30.start_harness",
                "{path} の [git.pre_commit] steps に step を書くか、harness check --harness を実行すると、記録が残り始める",
                path = config::load::CONFIG_REL
            )
        } else {
            msg!(
                "doctor.c30.start_derived",
                "{path} の [git.pre_commit] steps に step を書く。commit 前のチェックが実行されると、記録が残り始める",
                path = config::load::CONFIG_REL
            )
        };
        let mut conds = Conds::new(DECLS);
        conds.put_exc(&SET_UP, "", "never_run", "");
        conds.same_as(&INSTALLED_SAME, "configured");
        conds.same_as(&INVOCATION_SAME, "configured");
        return vec![
            Row::new("C30", origin())
                .judged(conds)
                .evidence(evidence)
                .remediation(remediation),
        ];
    }
    vec![steps_set_row(origin(), evidence, &probe_record())]
}

/// What the probe saw: the exit code of the runner, the number of lines it left in the temporary repository's
/// `log/test/times-pre-commit.jsonl`, its output, and the process that did not end in time (if any; the exit code and
/// the output mean nothing then).
#[derive(Debug, PartialEq, Eq)]
struct Recorded {
    code: i32,
    lines: usize,
    output: String,
    timed_out: Option<String>,
}

impl Recorded {
    /// The runner ended normally and left a record.
    fn left_a_record(&self) -> bool {
        self.code == 0 && self.lines > 0
    }
}

/// Starts `check pre-commit` of this executable in a temporary repository whose settings have one step that succeeds and
/// whose index has one file (`CLAUDE_PROJECT_DIR` and the working directory both point there), and counts the lines of its
/// record of durations. Nothing of this clone is read or written.
fn probe_record() -> Recorded {
    let scratch = probe_dir("c30");
    let repo = scratch.path.join("repo");
    let _ = std::fs::create_dir_all(repo.join(".config"));
    let _ = std::fs::write(
        repo.join(config::load::CONFIG_REL),
        "[git.pre_commit]\nsteps = [{ id = \"probe\", cmd = \"true\", lane = \"static\" }]\n",
    );
    let _ = std::fs::write(repo.join("probe.txt"), "x\n");
    let mut git_timed_out = false;
    for args in [
        vec!["git", "init", "-q", "."],
        vec!["git", "add", "--", "probe.txt", config::load::CONFIG_REL],
    ] {
        git_timed_out |= run_with(&args, &repo, None, &[], true).timed_out;
    }
    let exe = crate::pin::exe::current_exe().map_or_default(|path| path.to_string_lossy().into_owned());
    let env = [("CLAUDE_PROJECT_DIR", repo.display().to_string())];
    let done = run_with(&[exe.as_str(), "check", "pre-commit"], &repo, None, &env, true);
    let lines = std::fs::read_to_string(repo.join("log/test/times-pre-commit.jsonl"))
        .map_or(0, |text| text.lines().filter(|line| line.contains("\"probe\"")).count());
    Recorded {
        code: done.code,
        lines,
        output: format!("{}{}", done.stdout, done.stderr),
        timed_out: if git_timed_out {
            Some("git".to_string())
        } else if done.timed_out {
            Some(format!("{exe} check pre-commit"))
        } else {
            None
        },
    }
}

/// The row for `steps` set: the probe decides the invocation cell, and the records of this clone go to the evidence.
/// With a record the 3 cells pass; with no record the invocation fails (the remediation has the exit code and the
/// output); if the probe did not end in time, the invocation is not checked (the reason under `NOT_CHECKED`, no
/// remediation).
fn steps_set_row(origin: crate::agents::doctor::row::Origin, evidence: J, recorded: &Recorded) -> Row {
    let mut draft = Draft::of(Conds::new(DECLS), evidence);
    draft.conds.put(&SET_UP, "", Outcome::Pass, "");
    draft.conds.same_as(&INSTALLED_SAME, "configured");
    if let Some(shown) = &recorded.timed_out {
        draft.put_timed_out(&PROBE_RECORDS, "", shown);
        return draft.row("C30", origin);
    }
    let ok = recorded.left_a_record();
    draft.evidence.set(
        "probe",
        J::obj()
            .set("exit", i64::from(recorded.code))
            .set("lines", recorded.lines as i64)
            .clone(),
    );
    let remediation = if ok {
        String::new()
    } else {
        msg!(
            "doctor.c30.probe_failed",
            "一時リポジトリで commit 前のチェックを実行しても、所要時間の記録が残らなかった（終了コード {code}・記録 {count} 行）。出力にあるエラーを直す: {output}",
            code = recorded.code,
            count = recorded.lines,
            output = recorded.output.chars().take(200).collect::<String>()
        )
    };
    draft.conds.check(&PROBE_RECORDS, "", ok);
    draft.row("C30", origin).remediation(remediation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::doctor::row::{FAIL, NOT_CHECKED, PASS, State, UNCHECKED, item_state};

    // The probe decides the invocation cell when `steps` is set: a runner that ended normally and left a record passes
    // without a note (whether or not this clone has records of its own), and one that left no record, or ended with an
    // error, fails with a note. One example per way of failing, and the pair that passes.
    #[test]
    fn the_probe_decides_the_invocation_when_steps_are_set() {
        let recorded = |code, lines| Recorded {
            code,
            lines,
            output: "boom".to_string(),
            timed_out: None,
        };
        let passing = steps_set_row(here!("tests"), J::obj(), &recorded(0, 1));
        assert_eq!(
            (passing.configured, passing.installed, passing.invocation),
            (PASS, PASS, PASS)
        );
        assert_eq!(item_state(&passing), State::Implemented);
        assert!(passing.remediation.is_empty() && passing.evidence.get(NOT_CHECKED).is_none());

        for failing in [recorded(0, 0), recorded(1, 1), recorded(127, 0)] {
            let row = steps_set_row(here!("tests"), J::obj(), &failing);
            assert_eq!((row.configured, row.installed, row.invocation), (PASS, PASS, FAIL));
            assert_eq!(item_state(&row), State::Defect);
            assert!(row.remediation.contains("boom"));
        }
    }

    // A probe that did not end in time is not checked and is not a defect; the pair is a runner that really ended with 127,
    // which fails with the exit code in the remediation.
    #[test]
    fn a_probe_that_timed_out_is_not_checked_and_a_real_127_fails() {
        let timed_out = Recorded {
            code: 127,
            lines: 0,
            output: String::new(),
            timed_out: Some("harness check pre-commit".to_string()),
        };
        let row = steps_set_row(here!("tests"), J::obj(), &timed_out);
        assert_eq!((row.configured, row.installed, row.invocation), (PASS, PASS, UNCHECKED));
        assert_eq!(item_state(&row), State::Implemented);
        assert!(row.remediation.is_empty());
        assert_eq!(row.evidence.get("timedOut"), Some(&J::Bool(true)));
        let reason = row
            .evidence
            .get(NOT_CHECKED)
            .and_then(|reasons| reasons.get("invocation"));
        assert!(reason.is_some_and(J::truthy));

        let exit_127 = Recorded {
            timed_out: None,
            ..timed_out
        };
        let row = steps_set_row(here!("tests"), J::obj(), &exit_127);
        assert_eq!(row.invocation, FAIL);
        assert!(row.evidence.get("timedOut").is_none());
    }
}
