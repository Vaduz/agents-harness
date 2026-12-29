//! The ending of `init`: "next steps" and the exit code.

use std::collections::BTreeSet;
use std::env;

use super::decide::{Decision, Seeds};
use super::view::View;
use crate::agents::{sync, template};
use crate::msg;

/// Prints "next steps", numbered.
pub(super) fn print_next(
    view: &View,
    decision: &Decision,
    seeding: Option<&template::plan::Plan>,
    stage: BTreeSet<String>,
    staged: &Result<usize, String>,
    documents: Option<Vec<String>>,
) {
    let here = env::current_dir().and_then(|dir| dir.canonicalize()).ok();
    let place_note = if here.as_deref() == Some(decision.root.as_path()) {
        String::new()
    } else {
        msg!("init.run_in", "（{root} で実行する）", root = decision.root.display())
    };
    view.stage(
        6,
        &msg!("init.next_head", "次にすること{place_note}", place_note = place_note),
    );
    let stage: Vec<String> = stage.into_iter().collect();
    sync::next::print_numbered(&next_steps(
        seeding,
        matches!(decision.seeds, Seeds::Defer),
        decision.fallback_note(),
        &stage,
        staged,
        documents,
    ));
}

/// The exit code after writing: 1 if the delivery has blocked files, the sync of the pinned version returned other than 0,
/// or some seeds could not be applied.
pub(super) fn exit_code(no_blocked: bool, redelivered: Option<i32>, seeds_failed: bool) -> i32 {
    i32::from(!(no_blocked && matches!(redelivered, None | Some(0))) || seeds_failed)
}

/// The items of "next steps" (each item is a heading and the lines printed indented below it; the caller adds the numbers).
///
/// If there are files that could not be applied, the item that fixes them (`template::output::report::error_step()`; those that could not
/// be applied are not put in the staging) comes first. `staged` is what init's own `git add` returned: when it succeeded, the item says
/// how many files are staged; when it failed, the item gives the reason and the combined `git add` line for the user to run. If the seeds
/// were not applied here (the version to pin differs), an item that applies them with the pinned version is added. If the latest Release
/// could not be used (`fallback`), the item that says so comes first, so that it is not missed. `documents` is the item
/// about the documents that do not pass the checks (`init::documents`); it comes before the item that writes the settings.
fn next_steps(
    seeding: Option<&template::plan::Plan>,
    deferred: bool,
    fallback: Option<Vec<String>>,
    stage: &[String],
    staged: &Result<usize, String>,
    documents: Option<Vec<String>>,
) -> Vec<Vec<String>> {
    let mut steps: Vec<Vec<String>> = Vec::new();
    steps.extend(fallback);
    steps.extend(seeding.and_then(template::output::report::error_step));
    match staged {
        Ok(count) => steps.push(vec![msg!(
            "init.staged",
            "init が、置いた・書き換えた・消したファイルを git add でステージした（{count} 個。commit はしていない）",
            count = count
        )]),
        Err(why) => {
            let mut step = vec![msg!(
                "init.stage_failed",
                "init の git add が失敗した（{why}）。一部のパスはステージされていることがある。次の行でステージする",
                why = why
            )];
            step.extend(sync::stage::stage_command(stage).split('\n').map(str::to_string));
            steps.push(step);
        }
    }
    let kept: Vec<&str> = seeding
        .into_iter()
        .flat_map(template::plan::Plan::files)
        .filter_map(|(_, action)| action.kept_as())
        .collect();
    if !kept.is_empty() {
        let mut step = vec![if staged.is_ok() {
            msg!(
                "init.kept_head_staged",
                "元の中身を残したファイル（.orig）を確認する。ステージしていない"
            )
        } else {
            msg!(
                "init.kept_head",
                "元の中身を残したファイル（.orig）を確認する。上の git add の行には入れていない"
            )
        }];
        step.extend(kept.iter().map(ToString::to_string));
        step.push(msg!(
            "init.kept_ignore",
            "テンプレートの .gitignore は *.orig を無視する。自分の .gitignore に *.orig が無ければ追加するか、不要になったら消す"
        ));
        steps.push(step);
    }
    if deferred {
        steps.push(vec![
            msg!(
                "init.apply_seed",
                "固定したバージョンの seed（最初に 1 回置くファイル）を適用する。先に --check で結果を確認する。不要な単位（テンプレートのファイルのグループ）は --decline で断る"
            ),
            ".agents/harness/bin/bootstrap template apply --check".to_string(),
            ".agents/harness/bin/bootstrap template apply".to_string(),
        ]);
    }
    steps.extend(documents);
    steps.push(vec![
        msg!(
            "init.config",
            "設定ファイル（.config/agent-harness.toml）を書く。ターミナルで次のコマンドを実行すると、導入のときによく決めるキーを順に聞く（1 つのキーだけなら harness config set <節>.<キー> <値>）"
        ),
        "harness config".to_string(),
    ]);
    steps.push(vec![
        msg!(
            "init.verify",
            "git diff --cached で内容を確認し、harness check と harness doctor を実行してから commit する"
        ),
        sync::next::single_command(),
    ]);
    steps.push(vec![msg!(
        "init.other_clones",
        "ほかの clone では、pull した後に bootstrap が最初に起動したとき、固定したバージョンを mise がインストールする（mise が無ければ、bootstrap が https://mise.run からインストールする）"
    )]);
    steps
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pin;
    use crate::test_support::strings;

    #[test]
    fn exit_code_is_one_for_blocked_files_a_failed_handover_or_failed_seeds() {
        // Passing examples: nothing blocked, no handover or a handover that returned 0, and no failed seed.
        assert_eq!(exit_code(true, None, false), 0);
        assert_eq!(exit_code(true, Some(0), false), 0);
        // Failing examples: each of the three alone makes it 1.
        assert_eq!(exit_code(false, None, false), 1);
        assert_eq!(exit_code(true, Some(1), false), 1);
        assert_eq!(exit_code(true, None, true), 1);
    }

    #[test]
    fn next_steps_say_what_init_staged_or_hand_the_git_add_line_to_the_user() {
        let stage = strings(&[pin::CONF_D, pin::PATH]);
        // Passing example: when init staged the files, the first item says how many, and there is no `git add` line to run.
        // Without applying the seeds (--no-template) there are 4 items.
        let steps = next_steps(None, false, None, &stage, &Ok(2), None);
        assert_eq!(steps.len(), 4);
        // The item that points to `harness config` comes before the verification, which is the last but one.
        assert_eq!(steps[1][1], "harness config");
        assert_eq!(
            steps[0],
            vec![
                "init が、置いた・書き換えた・消したファイルを git add でステージした（2 個。commit はしていない）"
                    .to_string()
            ]
        );
        assert!(
            steps.iter().flatten().all(|line| !line.starts_with("git add --")),
            "{steps:?}"
        );
        // Failing example: when init's `git add` failed, the item gives the reason and the combined line for the user to run
        // (the line as it was before init staged by itself).
        let steps = next_steps(None, false, None, &stage, &Err("index.lock が在る".to_string()), None);
        assert_eq!(steps.len(), 4);
        assert!(
            steps[0][0].starts_with("init の git add が失敗した（index.lock が在る）"),
            "{:?}",
            steps[0]
        );
        assert_eq!(steps[0][1], format!("git add -- {} {}", pin::CONF_D, pin::PATH));
    }

    #[test]
    fn the_note_that_the_latest_release_was_not_used_comes_first() {
        let stage = strings(&[pin::CONF_D, pin::PATH]);
        // Failing example: when the latest Release was not used, its item is the first of "next steps". Passing example:
        // without it, the first item is the staging one.
        let note = vec!["最新を使えなかった".to_string()];
        let steps = next_steps(None, false, Some(note), &stage, &Ok(2), None);
        assert_eq!(steps.len(), 5);
        assert_eq!(steps[0], vec!["最新を使えなかった".to_string()]);
        assert!(steps[1][0].starts_with("init が、置いた"), "{:?}", steps[1]);
        assert!(next_steps(None, false, None, &stage, &Ok(2), None)[0][0].starts_with("init が、置いた"));
    }

    #[test]
    fn next_steps_put_the_documents_before_the_settings() {
        let stage = strings(&[pin::CONF_D, pin::PATH]);
        // Passing example: the item about the documents is the one before the item that points to `harness config`.
        // Failing example: without it there is no such item (4 items, as above).
        let steps = next_steps(None, false, None, &stage, &Ok(2), Some(vec!["文書".to_string()]));
        assert_eq!(steps.len(), 5);
        assert_eq!(steps[1], vec!["文書".to_string()]);
        assert_eq!(steps[2][1], "harness config");
        assert_eq!(next_steps(None, false, None, &stage, &Ok(2), None).len(), 4);
    }

    #[test]
    fn next_steps_name_the_deferred_template() {
        let stage = strings(&[pin::CONF_D, pin::PATH]);
        // If the version to pin differs and the seeds were not applied here, an item that applies them with the pinned version
        // is added after the staging item.
        let steps = next_steps(None, true, None, &stage, &Ok(2), None);
        assert_eq!(steps.len(), 5);
        assert!(
            steps[1][0].starts_with("固定したバージョンの seed（最初に 1 回置くファイル）を適用する"),
            "{:?}",
            steps[1]
        );
        assert_eq!(steps[1][2], ".agents/harness/bin/bootstrap template apply");
    }
}
