//! Clears the working directories of a Worker whose task is over, and says what it did (→ docs/decisions/tmp-clean.md#担当が終わった-worker-の作業用のディレクトリは破棄する). `harness tmp-clean` calls it, and so does `harness restart --worker <number>` with `--closed` or `--new`
//! once the pane has been handed to tmux.
//!
//! It never stops a restart: the exit code is for the command. A reading that cannot be made (the settings, the records or ids of the sessions, `tmp` that is a link) deletes nothing and says why. `--check` says what would go and deletes nothing.

use std::path::Path;

use crate::config::{self, defaults};
use crate::msg;
use crate::tmp_clean::core::judge::{Entry, Keep, Skip, Verdict, gate, judge};
use crate::tmp_clean::io::{owners, remove, scan};

/// The key of `[harness]` that turns the clearing off.
const KEY: &str = "WORKER_TMP_CLEAN";

/// What was decided for the entries of a clone's `tmp/`.
#[derive(Debug, PartialEq, Eq)]
pub struct Decided {
    pub delete: Vec<String>,
    pub keep: Vec<(String, Keep)>,
}

/// Decides for each entry of `clone/tmp`. The Err is the sentence for a reading that could not be made. `owner_of` gives the owner for a prefix of 8 characters.
pub fn decide(
    clone: &Path,
    owner_of: &dyn Fn(&str) -> crate::tmp_clean::core::judge::Owner,
) -> Result<Decided, String> {
    let entries: Vec<Entry> = scan::read(clone, owner_of)?;
    let mut decided = Decided {
        delete: Vec::new(),
        keep: Vec::new(),
    };
    for entry in entries {
        match judge(&entry) {
            Verdict::Delete => decided.delete.push(entry.name),
            Verdict::Keep(why) => decided.keep.push((entry.name, why)),
        }
    }
    Ok(decided)
}

fn why(keep: Keep) -> String {
    match keep {
        Keep::NotDirectory => msg!("tmp_clean.keep_not_directory", "ディレクトリでない"),
        Keep::NoOwnerInName => msg!("tmp_clean.keep_no_owner", "名前に持ち主が無い"),
        Keep::Tracked => msg!("tmp_clean.keep_tracked", "git が追跡するファイルを含む"),
        Keep::OwnerAlive => msg!("tmp_clean.keep_alive", "持ち主が生きている"),
    }
}

fn skipped(skip: Skip) -> String {
    match skip {
        Skip::NotWorkerClone => msg!("tmp_clean.skip_not_worker", "Worker の clone でない"),
        Skip::NoTask => msg!("tmp_clean.skip_no_task", "担当の記録が無い"),
        Skip::Working => msg!(
            "tmp_clean.skip_working",
            "担当が作業中か差し戻しの後で、異常終了した後の復旧に使う"
        ),
        Skip::Reported => msg!("tmp_clean.skip_reported", "担当が報告済みで、受け入れを待っている"),
    }
}

/// Whether `[harness] worker_tmp_clean` of the settings of the clone that ran the command (the one `harness` is in) is on. A setting that cannot be read is the Err, with the reason.
fn setting_on() -> Result<bool, String> {
    let values = config::section::values_strict("harness", &defaults::defaults("harness"))?;
    Ok(config::typed::truthy(&values, KEY))
}

/// Clears the working directories of the Worker clone `clone`, and prints what it did. `ending_pid` is the agent that a restart ends (-1 when none). With `apply` false, prints what would go and deletes nothing. The exit code: 1 when
/// the settings or the sessions could not be read, or a deletion failed; 0 otherwise (also when nothing is deleted for a reason that is said).
pub fn run(clone: &Path, ending_pid: i64, apply: bool) -> i32 {
    match setting_on() {
        Ok(true) => {}
        Ok(false) => {
            println!(
                "{}",
                msg!(
                    "tmp_clean.setting_off",
                    "作業用のディレクトリは消さない（設定の [harness] worker_tmp_clean = false）"
                )
            );
            return 0;
        }
        Err(problem) => {
            println!(
                "{}",
                msg!(
                    "tmp_clean.setting_unreadable",
                    "作業用のディレクトリは消さない（設定を読めない: {why}）",
                    why = problem
                )
            );
            return 1;
        }
    }
    let (place, phase) = crate::tasks::io::clone_task::task_phase(clone);
    if let Err(skip) = gate(&place, phase) {
        println!(
            "{}",
            msg!(
                "tmp_clean.skipped",
                "作業用のディレクトリは消さない: {why}",
                why = skipped(skip)
            )
        );
        return 0;
    }
    let reading = owners::read_now(clone, ending_pid);
    if let Some(gap) = &reading.gap {
        println!(
            "{}",
            msg!(
                "tmp_clean.records_unread",
                "作業用のディレクトリは消さない: セッションの記録を読めない: {why}",
                why = gap.sentence()
            )
        );
        return 1;
    }
    let Some(ids) = owners::running_ids(&reading.seen(), ending_pid) else {
        println!(
            "{}",
            msg!(
                "tmp_clean.no_session_id",
                "作業用のディレクトリは消さない: その clone のセッションの会話の id を読めないので、持ち主が動いているかが分からない"
            )
        );
        return 1;
    };
    match decide(clone, &|prefix| owners::owner_of(&ids, prefix)) {
        Ok(decided) => report(clone, &decided, apply),
        Err(problem) => {
            println!(
                "{}",
                msg!(
                    "tmp_clean.unreadable",
                    "作業用のディレクトリは消さない: {why}",
                    why = problem
                )
            );
            1
        }
    }
}

fn report(clone: &Path, decided: &Decided, apply: bool) -> i32 {
    if decided.delete.is_empty() {
        println!(
            "{}",
            msg!(
                "tmp_clean.nothing",
                "消す作業用のディレクトリは無い（残すもの {kept} 個）",
                kept = decided.keep.len()
            )
        );
        return 0;
    }
    if !apply {
        println!(
            "{}",
            msg!(
                "tmp_clean.would",
                "消す作業用のディレクトリ（{count} 個。--check なので消さない）: {names}",
                count = decided.delete.len(),
                names = decided.delete.join(" ")
            )
        );
        return 0;
    }
    let mut gone = Vec::new();
    let mut failed = false;
    for name in &decided.delete {
        match remove::remove(clone, name) {
            Ok(()) => gone.push(name.clone()),
            Err(problem) => {
                failed = true;
                println!(
                    "{}",
                    msg!(
                        "tmp_clean.failed",
                        "作業用のディレクトリを消せなかった: {name}（{why}）",
                        name = name,
                        why = problem
                    )
                );
            }
        }
    }
    println!(
        "{}",
        msg!(
            "tmp_clean.removed",
            "作業用のディレクトリを消した（{count} 個）: {names}。残したもの {kept} 個",
            count = gone.len(),
            names = gone.join(" "),
            kept = decided.keep.len()
        )
    );
    for (name, keep) in decided.keep.iter().filter(|(_, keep)| *keep != Keep::NoOwnerInName) {
        println!(
            "{}",
            msg!(
                "tmp_clean.kept_one",
                "  残した: {name}（{why}）",
                name = name,
                why = why(*keep)
            )
        );
    }
    i32::from(failed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;
    use crate::tmp_clean::core::judge::Owner;
    use std::fs;

    #[test]
    fn the_entries_of_an_ended_owner_are_chosen_and_the_others_are_kept_with_their_reason() {
        let scratch = TempDir::new("tmp-clean-run-").unwrap();
        let clone = scratch.path.join("clone");
        for name in [
            "claude-aaaaaaaa-gone",
            "claude-bbbbbbbb-alive",
            "claude-cccccccc-other",
            "material",
        ] {
            fs::create_dir_all(clone.join("tmp").join(name)).unwrap();
        }
        fs::write(clone.join("tmp/file"), "x").unwrap();
        let owner = |prefix: &str| match prefix {
            "aaaaaaaa" => Owner::Ended,
            _ => Owner::Alive,
        };
        // The clone is not a git repository here, so git cannot answer and every directory counts as tracked: nothing is chosen.
        let decided = decide(&clone, &owner).unwrap();
        assert!(decided.delete.is_empty(), "{decided:?}");
        // In a git repository the ended one is chosen.
        assert!(
            std::process::Command::new("git")
                .arg("-C")
                .arg(&clone)
                .args(["init", "-q", "."])
                .status()
                .unwrap()
                .success()
        );
        let decided = decide(&clone, &owner).unwrap();
        assert_eq!(decided.delete, ["claude-aaaaaaaa-gone"]);
        assert_eq!(
            decided.keep,
            [
                ("claude-bbbbbbbb-alive".to_string(), Keep::OwnerAlive),
                ("claude-cccccccc-other".to_string(), Keep::OwnerAlive),
                ("file".to_string(), Keep::NotDirectory),
                ("material".to_string(), Keep::NoOwnerInName),
            ]
        );
    }
}
