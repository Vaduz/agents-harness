//! The second stage: what was done and what to do next (the files to stage, the files that could not be applied), and the
//! message when a write failed.

use crate::agents::sync;
use crate::agents::template::list_separator;
use crate::agents::template::place::{overwritten_rel, seed_merge_rel};
use crate::agents::template::plan::{Action, Outcome, Plan};
use crate::delivery::template_ledger::record::RECORD;
use crate::msg;

/// What to stage (the files written, the files recorded as hand-fixed, the files the same as the current version that the
/// record newly holds, and the record that was written; sorted). Files that could not be applied are not included. The
/// hand-fixed content and the record go into the same commit. The files the record newly holds are the ones a run that
/// stopped halfway wrote, and the next run reads as the same: without them in the commit, the record would name files
/// that the commit lacks.
pub fn stage_paths(plan: &Plan) -> Vec<String> {
    let mut paths: Vec<String> = plan
        .files()
        .filter(|(_, action)| action.writes() || *action == Action::Resolved)
        .map(|(rel, _)| rel.clone())
        .chain(plan.adopted.iter().cloned())
        .collect();
    if plan.record_changed {
        paths.push(RECORD.to_string());
    }
    paths.sort();
    paths
}

/// The message when a write failed and the run stopped: the reason, then what state it left and what to do. The files
/// already written are not rolled back and the record is not written, so the run is typed again after the cause is fixed
/// (→ docs/decisions/template.md#seed-を当てる途中で書けなくなったときは戻さず打ち直しで収束させる).
pub fn failure(why: &str) -> String {
    msg!(
        "template.write_stopped",
        "{why}\n途中で止めた。書いたファイルは戻していない。記録（{record_file}）は書いていない。\n次にすること: 書けない原因を直して、harness template apply をもう一度実行する。書いたファイルは変更なしと判定し、残りのファイルを置いて記録を作る（残りは harness template apply --check で確認できる）",
        why = why,
        record_file = RECORD
    )
}

/// One item of "What to do next" when there are files that could not be applied (a heading and the lines under it; the
/// caller adds the number). None if there are none.
pub fn error_step(plan: &Plan) -> Option<Vec<String>> {
    let names: Vec<&str> = plan
        .units
        .iter()
        .filter(|unit| unit.outcome() == Outcome::Error)
        .map(|unit| unit.name.as_str())
        .collect();
    if names.is_empty() {
        return None;
    }
    let mut step = vec![msg!(
        "template.error_head",
        "適用できなかったファイルを直す（単位: {units}。単位は、まとめて適用するファイルのグループ）",
        units = names.join(&list_separator())
    )];
    if plan.files().any(|(_, action)| matches!(action, Action::Conflict(..))) {
        step.push(msg!(
            "template.error_conflict",
            "- 衝突したファイルは、{folder}/ の下の衝突のマーカー付きの結果を参考に手動で直し、harness template apply --resolved <パス> で記録する（テンプレートの行をそのまま採ったときは、記録しなくても次の実行で反映済みになる）",
            folder = seed_merge_rel()
        ));
    }
    if plan
        .files()
        .any(|(_, action)| matches!(action, Action::NoBase | Action::LostBase))
    {
        step.push(msg!(
            "template.error_no_base",
            "- 基点（3 方向マージの基にする内容）が無いファイルは、{folder}/ の下の同梱のバージョンと比較して手動で直し、harness template apply --resolved <パス> で記録する（直すだけでは基点ができないので、記録するまでエラーが続く）",
            folder = seed_merge_rel()
        ));
    }
    if plan
        .files()
        .any(|(_, action)| matches!(action, Action::OtherVersion { .. }))
    {
        step.push(msg!(
            "template.error_other_version",
            "- 記録と別のバージョンと一致するファイルは、今の内容を残すなら harness template apply --resolved <パス> で記録し、同梱のバージョンにするなら下の --overwrite を使う"
        ));
    }
    if plan
        .files()
        .any(|(_, action)| matches!(action, Action::OtherLanguage(_)))
    {
        step.push(msg!(
            "template.error_other_language",
            "- 設定の言語を変えた clone で編集してあるファイルは、{folder}/ の下の同梱のバージョン（新しい言語）に自分の変更をコピーして harness template apply --resolved <パス> で記録するか、--overwrite で単位ごと同梱のバージョンにしてから、退避したファイルから変更をコピーする",
            folder = seed_merge_rel()
        ));
    }
    if plan.files().any(|(_, action)| matches!(action, Action::Broken(_))) {
        step.push(msg!(
            "template.error_broken",
            "- マージの結果が TOML として読めないファイルは、{folder}/ の下の結果を参考に手動で直し、harness template apply --resolved <パス> で記録する",
            folder = seed_merge_rel()
        ));
    }
    step.push(msg!(
        "template.error_decline",
        "- 単位を断る（以後は置かない）: harness template apply --decline <単位>"
    ));
    step.push(msg!(
        "template.error_overwrite",
        "- 単位を同梱のバージョンにそろえる（この clone の内容は {folder}/ に退避する。ユーザの確認を求められる）: harness template apply --overwrite <単位>",
        folder = overwritten_rel()
    ));
    Some(step)
}

/// How many of the files looked at have an action that `hit` accepts.
fn count_actions(plan: &Plan, hit: fn(&Action) -> bool) -> usize {
    plan.files().filter(|(_, action)| hit(action)).count()
}

/// The "placed" line of "what was done". It is always shown.
fn placed_line(plan: &Plan) -> String {
    msg!(
        "template.done_placed",
        "  置いた: {placed} 件",
        placed = count_actions(plan, |action| *action == Action::Place)
    )
}

/// The "overwritten because only out of date or still the init scaffold" line. It is always shown.
fn stale_line(plan: &Plan) -> String {
    msg!(
        "template.done_stale",
        "  上書きした（編集していない古いバージョン・init が置いた設定ファイル）: {stale} 件",
        stale = count_actions(plan, |action| matches!(action, Action::Stale | Action::Scaffold))
    )
}

/// The "overwritten by `--overwrite`" line. None when there is no such file.
fn overwritten_line(plan: &Plan) -> Option<String> {
    let overwritten = count_actions(plan, |action| *action == Action::Overwrite);
    (overwritten > 0).then(|| {
        msg!(
            "template.done_overwritten",
            "  上書きした（--overwrite。前の内容は {folder}/ の下）: {overwritten} 件",
            folder = overwritten_rel(),
            overwritten = overwritten
        )
    })
}

/// The "applied by the three-way merge" line. It is always shown.
fn merged_line(plan: &Plan) -> String {
    msg!(
        "template.done_merged",
        "  適用した（3 方向マージ）: {merged} 件",
        merged = count_actions(plan, |action| matches!(action, Action::Merge(_)))
    )
}

/// The "applied with the original kept as .orig" line. None when there is no such file.
fn kept_line(plan: &Plan) -> Option<String> {
    let kept = count_actions(plan, |action| action.kept_as().is_some());
    (kept > 0).then(|| {
        msg!(
            "template.done_kept",
            "  元のファイルを .orig に残して適用した（基点が無いファイルの上書き・マージ。init で選んだもの）: {count} 件",
            count = kept
        )
    })
}

/// The "recorded as arranged by hand" line. None when there is no such file.
fn resolved_line(plan: &Plan) -> Option<String> {
    let resolved = count_actions(plan, |action| *action == Action::Resolved);
    (resolved > 0).then(|| {
        msg!(
            "template.done_resolved",
            "  手動で直したと記録した（--resolved。次のバージョンの基点にするため、同梱の内容をこの clone の git の object に書いた）: {resolved} 件",
            resolved = resolved
        )
    })
}

/// The "skipped (could not be applied)" line. It is always shown; the note on where the results are put is added
/// only when there is a skipped file.
fn skipped_line(plan: &Plan) -> String {
    let skipped = count_actions(plan, Action::is_error);
    let place = if skipped == 0 {
        String::new()
    } else {
        msg!(
            "template.done_place",
            "（{folder}/ の下に確認用のファイルを出力した。直すのはこのリポジトリのファイル）",
            folder = seed_merge_rel()
        )
    };
    msg!(
        "template.done_skipped",
        "  スキップした（適用できない）: {skipped} 件{place}",
        skipped = skipped,
        place = place
    )
}

/// The "record" line: whether the record file was left as it was, rewritten, or newly written. It is always shown.
fn record_line(plan: &Plan) -> String {
    let record = match (plan.record_changed, plan.record_existed) {
        (false, _) => msg!("template.record_kept", "変えていない"),
        (true, true) => msg!("template.record_rewritten", "書き換えた"),
        (true, false) => msg!("template.record_created", "作った"),
    };
    msg!(
        "template.done_record",
        "  記録（{record_file}）: {record}",
        record_file = RECORD,
        record = record
    )
}

/// "What was done" of the second stage. The head, then the lines in this order: placed, overwritten (out of date),
/// overwritten (`--overwrite`, only if any), merged, kept as .orig (only if any), recorded as arranged by hand (only
/// if any), skipped, record. Each line reads only the plan and does not depend on the others.
pub fn report_done(plan: &Plan) {
    println!("{}", msg!("template.done_head", "やったこと"));
    println!("{}", placed_line(plan));
    println!("{}", stale_line(plan));
    if let Some(line) = overwritten_line(plan) {
        println!("{line}");
    }
    println!("{}", merged_line(plan));
    if let Some(line) = kept_line(plan) {
        println!("{line}");
    }
    if let Some(line) = resolved_line(plan) {
        println!("{line}");
    }
    println!("{}", skipped_line(plan));
    println!("{}", record_line(plan));
}

/// The item of "What to do next" about staging (a heading and the lines under it; the caller adds the number). `staged` is
/// what `sync::stage::stage_in_index()` returned for `paths`: when it succeeded, the item says how many files are staged; when
/// it failed, the item gives the reason and the combined `git add` line for the user to run. None if there is nothing to stage.
fn stage_step(plan: &Plan, paths: &[String], staged: &Result<usize, String>) -> Option<Vec<String>> {
    if paths.is_empty() {
        return None;
    }
    let resolved = plan.files().any(|(_, action)| *action == Action::Resolved);
    Some(match staged {
        Ok(count) if resolved => vec![msg!(
            "template.staged_resolved",
            "置いた・適用した・手動で直したファイルと記録を、template apply が git add でステージした（{count} 個。commit はしていない）",
            count = count
        )],
        Ok(count) => vec![msg!(
            "template.staged",
            "置いた・適用したファイルと記録を、template apply が git add でステージした（{count} 個。commit はしていない）",
            count = count
        )],
        Err(why) => {
            let mut step = vec![msg!(
                "template.stage_failed",
                "template apply の git add が失敗した（{why}）。一部のパスはステージされていることがある。次の行で、置いた・適用したファイルと記録をステージする",
                why = why
            )];
            step.extend(sync::stage::stage_command(paths).split('\n').map(str::to_string));
            step
        }
    })
}

/// The whole second stage (what was done and what to do next). `staged` is what the staging by template apply returned (see
/// `stage_step()`).
pub(in crate::agents::template) fn report(plan: &Plan, staged: &Result<usize, String>) {
    report_done(plan);
    let paths = stage_paths(plan);
    println!();
    println!("{}", msg!("template.next_head", "次にすること:"));
    let mut steps: Vec<Vec<String>> = Vec::new();
    steps.extend(error_step(plan));
    steps.extend(stage_step(plan, &paths, staged));
    steps.push(vec![msg!(
        "template.verify",
        "git diff --cached で内容を確認し、harness check と harness doctor を実行してから commit する"
    )]);
    sync::next::print_numbered(&steps);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::template::output::list::older_base_note;
    use crate::agents::template::output::test_support::plan_of;
    use crate::agents::template::plan::OlderBase;

    /// A plan with one unit holding `actions`, and a record that changed (`record_changed`) or not.
    fn plan_with(actions: Vec<Action>, record_changed: bool, record_existed: bool) -> Plan {
        let files = actions
            .into_iter()
            .enumerate()
            .map(|(number, action)| (format!("file{number}"), action))
            .collect();
        let mut plan = plan_of(files, record_changed);
        plan.record_existed = record_existed;
        plan
    }

    #[test]
    fn count_actions_counts_only_the_accepted_actions() {
        let plan = plan_with(vec![Action::Place, Action::Place, Action::Same], false, true);
        assert_eq!(count_actions(&plan, |action| *action == Action::Place), 2);
        assert_eq!(count_actions(&plan, |action| *action == Action::Overwrite), 0);
    }

    #[test]
    fn error_step_has_its_own_item_for_a_file_of_another_version() {
        // Passing example: the item of the file of another version, and not the one for a file with no base.
        let plan = plan_with(vec![Action::OtherVersion { older: true }], false, true);
        let step = error_step(&plan).unwrap().join("\n");
        assert!(
            step.contains("記録と別のバージョンと一致するファイル") && step.contains("--resolved"),
            "{step}"
        );
        assert!(
            !step.contains("基点（3 方向マージの基にする内容）が無いファイル"),
            "{step}"
        );
        // Failing example: without such a file the item is not there.
        let plan = plan_with(vec![Action::NoBase], false, true);
        assert!(!error_step(&plan).unwrap().join("\n").contains("記録と別のバージョン"));
    }

    #[test]
    fn the_note_of_an_older_base_is_said_under_its_file_only() {
        let mut plan = plan_of(vec![("doc.md", Action::Merge(Vec::new()))], true);
        let note = |listed| OlderBase {
            base: "0123456789ab".to_string(),
            listed,
        };
        // Failing example: a plan with no older base says nothing.
        assert_eq!(older_base_note(&plan, "doc.md"), None);
        // Passing examples: the file, the base and why, which differs for a version that is not in the column.
        plan.older_bases.insert("doc.md".to_string(), note(true));
        let listed = older_base_note(&plan, "doc.md").unwrap();
        assert!(listed.contains("doc.md") && listed.contains("0123456789ab") && listed.contains("より古いバージョン"));
        plan.older_bases.insert("doc.md".to_string(), note(false));
        let unlisted = older_base_note(&plan, "doc.md").unwrap();
        assert!(unlisted.contains("一覧に無い") && !unlisted.contains("より古い"));
        assert_eq!(older_base_note(&plan, "other.md"), None);
    }

    #[test]
    fn counted_lines_carry_their_own_count() {
        // A line counts only its own actions: Stale and Scaffold are one line, Merge another.
        let plan = plan_with(
            vec![
                Action::Place,
                Action::Stale,
                Action::Scaffold,
                Action::Stale,
                Action::Merge(Vec::new()),
            ],
            false,
            true,
        );
        assert!(placed_line(&plan).contains('1'), "{}", placed_line(&plan));
        assert!(stale_line(&plan).contains('3'), "{}", stale_line(&plan));
        assert!(merged_line(&plan).contains('1'), "{}", merged_line(&plan));
    }

    #[test]
    fn optional_lines_appear_only_with_their_action() {
        // Fails when the action is there; passes (None) when it is not.
        let none = plan_with(vec![Action::Place, Action::Same], false, true);
        assert_eq!(overwritten_line(&none), None);
        assert_eq!(kept_line(&none), None);
        assert_eq!(resolved_line(&none), None);

        let overwritten = plan_with(vec![Action::Overwrite, Action::Overwrite], false, true);
        let line = overwritten_line(&overwritten).expect("the --overwrite line");
        assert!(line.contains('2') && line.contains(&overwritten_rel()), "{line}");
        assert_eq!(kept_line(&overwritten), None);

        let kept = plan_with(vec![Action::ReplaceKeep("a.orig".to_string())], false, true);
        assert!(kept_line(&kept).expect("the .orig line").contains('1'));
        assert_eq!(overwritten_line(&kept), None);

        let resolved = plan_with(vec![Action::Resolved], false, true);
        assert!(resolved_line(&resolved).expect("the --resolved line").contains('1'));
        assert_eq!(resolved_line(&none), None);
    }

    #[test]
    fn skipped_line_names_the_place_only_with_a_skipped_file() {
        let place = seed_merge_rel();
        let clean = plan_with(vec![Action::Place], false, true);
        assert!(!skipped_line(&clean).contains(&place), "{}", skipped_line(&clean));

        let broken = plan_with(
            vec![Action::Place, Action::Conflict(Vec::new(), 1), Action::NoBase],
            false,
            true,
        );
        let line = skipped_line(&broken);
        assert!(line.contains(&place) && line.contains('2'), "{line}");
    }

    #[test]
    fn record_line_tells_kept_rewritten_and_created_apart() {
        let kept = record_line(&plan_with(Vec::new(), false, true));
        let kept_new = record_line(&plan_with(Vec::new(), false, false));
        let rewritten = record_line(&plan_with(Vec::new(), true, true));
        let created = record_line(&plan_with(Vec::new(), true, false));
        // Unchanged is the same whether or not the file existed; the two changes differ from it and from each other.
        assert_eq!(kept, kept_new);
        assert_ne!(kept, rewritten);
        assert_ne!(kept, created);
        assert_ne!(rewritten, created);
        assert!(created.contains(RECORD), "{created}");
    }

    #[test]
    fn stage_step_tells_how_many_are_staged_or_why_git_add_failed() {
        // Passing example: when template apply staged the paths, the item says how many and has no `git add` line. Failing
        // example: when `git add` failed, the item gives the reason and the line for the user to run (some paths may be
        // staged). Nothing to stage gives no item.
        let plan = plan_of(vec![("b.md", Action::Place)], true);
        let paths = stage_paths(&plan);

        let done = stage_step(&plan, &paths, &Ok(2)).expect("the item for staged files");
        assert!(done[0].contains("ステージした") && done[0].contains('2'), "{done:?}");
        assert_eq!(done.len(), 1, "{done:?}");

        let failed =
            stage_step(&plan, &paths, &Err("index.lock が在る".to_string())).expect("the item for the failure");
        assert!(failed[0].contains("失敗した（index.lock が在る）"), "{failed:?}");
        assert!(
            failed[1].starts_with("git add -- ") && failed[1].contains("b.md"),
            "{failed:?}"
        );

        assert_eq!(
            stage_step(&plan_of(vec![("a.md", Action::Same)], false), &[], &Ok(0)),
            None
        );
    }

    #[test]
    fn stage_step_names_the_hand_arranged_files_only_when_there_are_some() {
        // Passing example: with a `--resolved` file, the heading names the hand-arranged files. Failing example: without
        // one, it does not.
        let resolved = plan_of(vec![("a.md", Action::Resolved)], true);
        let plain = plan_of(vec![("a.md", Action::Place)], true);
        let with = stage_step(&resolved, &stage_paths(&resolved), &Ok(1)).unwrap();
        let without = stage_step(&plain, &stage_paths(&plain), &Ok(1)).unwrap();
        assert!(with[0].contains("手動で直した"), "{with:?}");
        assert!(!without[0].contains("手動で直した"), "{without:?}");
    }

    #[test]
    fn stage_paths_name_the_files_the_record_newly_holds_and_failure_tells_what_to_do() {
        // Passing example: a file the same as the current version that the record newly holds is staged with the record
        // (an earlier run that stopped halfway wrote it). Failing example: without it in `adopted`, only the file written
        // in this run and the record are staged, and the record names a file the commit lacks.
        let mut plan = plan_of(vec![("b.md", Action::Place), ("a.md", Action::Same)], true);
        assert_eq!(stage_paths(&plan), [RECORD.to_string(), "b.md".to_string()]);
        plan.adopted = vec!["a.md".to_string()];
        assert_eq!(
            stage_paths(&plan),
            [RECORD.to_string(), "a.md".to_string(), "b.md".to_string()]
        );
        // The message names the reason, that nothing was rolled back or recorded, and the command to type again. The
        // reason comes first.
        let said = failure("x を書けない: 理由");
        assert!(said.starts_with("x を書けない: 理由\n"), "{said}");
        assert!(
            said.contains("戻していない") && said.contains(RECORD) && said.contains("harness template apply"),
            "{said}"
        );
    }
}
