//! What "next steps" says about the seeds when they are behind the version that sync has delivered (→
//! docs/decisions/sync.md#seed-が古いときは次にすることと自動のバージョンアップの知らせが-template-apply-を挙げる). Sync never
//! writes a seed: a seed belongs to the repository. It only reads the plan of `template apply --check`.

use std::path::Path;

use crate::agents::template::output::list::error_line;
use crate::agents::template::plan::Plan;
use crate::agents::template::ready::look;
use crate::delivery::template_ledger::record::RECORD;
use crate::msg;

/// The command of the item that says the seeds are behind, as it is printed. The automatic upgrade looks for it in the output
/// of the sync of the new version, to add the same step to its notice. **It is a promise between versions**: the version
/// that runs the automatic upgrade is older than the one that prints it, so later versions keep this exact text. No other
/// line that sync prints may hold it. The bootstrap is named, because the `harness` of a running session can still be the
/// old version.
pub const APPLY_STEP: &str = "`.agents/harness/bin/bootstrap template apply`";

/// The seeds of the clone, compared with the bundle of the running executable.
#[derive(Debug, PartialEq, Eq)]
pub enum Seeds {
    /// Nothing to say: the clone has no record of applied seeds, or `template apply` would write no seed and every seed
    /// can be applied.
    Current,
    /// `template apply` writes something. `unapplied` are the lines of the files it cannot apply.
    Behind { unapplied: Vec<String> },
    /// `template apply` writes nothing, and these files cannot be applied.
    Unapplied(Vec<String>),
    /// The plan cannot be made (the reason).
    Unknown(String),
}

/// Compares the seeds of the clone at `root`. **Writes nothing.** A clone without a record is not compared: `template
/// apply` would place every missing seed there, which nothing asked for.
pub fn of(root: &Path) -> Seeds {
    if !root.join(RECORD).exists() {
        return Seeds::Current;
    }
    match look(root) {
        Ok(plan) => judge(&plan),
        Err(why) => Seeds::Unknown(why),
    }
}

/// The answer for a plan. A plan that only changes the record is `Current`: no seed file is behind.
fn judge(plan: &Plan) -> Seeds {
    let unapplied: Vec<String> = plan
        .files()
        .filter_map(|(rel, action)| error_line(rel, action))
        .collect();
    if plan.has_writes() {
        Seeds::Behind { unapplied }
    } else if unapplied.is_empty() {
        Seeds::Current
    } else {
        Seeds::Unapplied(unapplied)
    }
}

impl Seeds {
    /// The item of "next steps" (its heading and the lines under it), or None when there is nothing to say.
    pub fn step(&self) -> Option<Vec<String>> {
        let with = |heading: String, lines: &[String]| {
            let mut step = vec![heading];
            step.extend(lines.iter().cloned());
            step
        };
        match self {
            Self::Current => None,
            Self::Behind { unapplied } => {
                let mut step = vec![msg!(
                    "sync.seeds_behind",
                    "このリポジトリの seed は、このバージョンより古い。seed のリンクが、このバージョンで名前が変わった見出しを指していることがあり、その場合は commit 前のチェックが失敗する。commit の前に {command} を実行する",
                    command = APPLY_STEP
                )];
                if !unapplied.is_empty() {
                    step.push(msg!(
                        "sync.seeds_behind_unapplied",
                        "次のファイルは適用できず、そのまま残る（template apply は終了コード 1 で終わる）。手で直してから template apply --resolved <パス> で記録する。直すまで、そのファイルのリンクで commit 前のチェックが失敗することがある。"
                    ));
                    step.extend(unapplied.iter().cloned());
                }
                Some(step)
            }
            Self::Unapplied(unapplied) => Some(with(
                msg!(
                    "sync.seeds_unapplied",
                    "次の seed は template apply で適用できない（理由は .agents/harness/bin/bootstrap template apply --check で確認する）。直してから template apply --resolved <パス> で記録する。意図して変えたファイルも同じで、以後適用しないなら template apply --decline <単位> を実行する。どちらかをするまで、毎回このように出る。"
                ),
                unapplied,
            )),
            Self::Unknown(why) => Some(vec![msg!(
                "sync.seeds_unknown",
                "seed がこのバージョンより古いかを確認できない: {why}",
                why = why
            )]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines() -> Vec<String> {
        vec!["conflict: AGENTS.md".to_string()]
    }

    /// The automatic upgrade finds `APPLY_STEP` in the output of sync. Passing examples: seeds that `template apply` writes,
    /// with and without files it cannot apply. Failing examples: nothing behind, files it cannot apply only, and a plan that
    /// cannot be made.
    #[test]
    fn only_the_item_for_seeds_that_are_behind_holds_the_apply_step() {
        let rows = [
            (Seeds::Behind { unapplied: Vec::new() }, true),
            (Seeds::Behind { unapplied: lines() }, true),
            (Seeds::Current, false),
            (Seeds::Unapplied(lines()), false),
            (Seeds::Unknown("why".to_string()), false),
        ];
        for (seeds, held) in rows {
            let step = seeds.step().unwrap_or_default().join("\n");
            assert_eq!(step.contains(APPLY_STEP), held, "{seeds:?}: {step}");
        }
    }

    #[test]
    fn the_files_that_cannot_be_applied_are_named() {
        // Passing examples: both items that have such files name them. Failing example: an item without them does not.
        for seeds in [Seeds::Behind { unapplied: lines() }, Seeds::Unapplied(lines())] {
            assert_eq!(seeds.step().unwrap().last(), lines().last(), "{seeds:?}");
        }
        let behind = Seeds::Behind { unapplied: Vec::new() };
        assert_eq!(behind.step().unwrap().len(), 1);
    }

    #[test]
    fn a_clone_without_a_record_is_not_compared() {
        // A directory that is not even a repository: without the record nothing is read.
        let dir = crate::tempdir::TempDir::new("agents-harness-sync-seeds-").unwrap();
        assert_eq!(of(&dir.path), Seeds::Current);
    }
}
