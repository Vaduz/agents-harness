//! The list of the first stage: what will be touched, unit by unit, and the names of the results in it.

use crate::agents::template::list_separator;
use crate::agents::template::output::report::stage_paths;
use crate::agents::template::place::{overwritten_rel, seed_merge_rel};
use crate::agents::template::plan::{Action, Outcome, Plan, UnitPlan, UnitState};
use crate::delivery::template_ledger::record::RECORD;
use crate::msg;

/// The name of the result of a unit (`init` also uses it for its own display).
pub fn unit_label(unit: &UnitPlan) -> String {
    match (&unit.state, unit.outcome()) {
        (UnitState::Declining, _) => msg!(
            "template.unit_declining_label",
            "断る（--decline。記録の declined に追加する）"
        ),
        (UnitState::Declined, _) => msg!(
            "template.unit_declined_label",
            "断った（記録の declined にある。置かない）"
        ),
        (UnitState::Excluded(why), _) => msg!(
            "template.unit_excluded_label",
            "対象外（適用する条件に合わない: {why}）",
            why = why
        ),
        (_, Outcome::Apply) => msg!("template.unit_apply", "適用する"),
        (_, Outcome::Pass) => msg!("template.unit_pass", "変更なし"),
        (_, Outcome::Error) => msg!(
            "template.unit_error",
            "エラー（適用できないファイルをスキップし、ほかは適用する）"
        ),
        (_, Outcome::Declined | Outcome::Excluded) => unreachable!("decided by the state"),
    }
}

/// The line for a file that cannot be applied: how it is handled and its path. None for every other file. The reports
/// that name only those files (`install` in a cloud session, the "next steps" of `sync`) use it.
pub fn error_line(rel: &str, action: &Action) -> Option<String> {
    let label = file_label(action).filter(|_| action.is_error())?;
    Some(format!("{label}: {rel}"))
}

/// The name of how a file is handled (`init` also uses it for its own display). Returns None for the kinds of pass
/// (same, already taken in, a deleted file), which are not printed.
pub fn file_label(action: &Action) -> Option<String> {
    Some(match action {
        Action::Place => msg!("template.action_place", "置く"),
        Action::Stale => msg!("template.action_stale", "上書き（編集していない古いバージョン）"),
        Action::Scaffold => msg!(
            "template.action_scaffold",
            "置き換える（init が置いた設定ファイルのまま）"
        ),
        Action::Overwrite => msg!(
            "template.action_overwrite",
            "上書き（--overwrite。前の内容は {folder}/ に退避）",
            folder = overwritten_rel()
        ),
        Action::Merge(_) => msg!("template.action_merge", "適用する（衝突なしで 3 方向マージ）"),
        Action::Conflict(_, count) => msg!(
            "template.action_conflict",
            "衝突（{count} か所。このリポジトリのファイルは変えず、衝突のマーカー付きの結果を {folder}/ に出力する）",
            count = count,
            folder = seed_merge_rel()
        ),
        Action::NoBase => msg!(
            "template.action_no_base",
            "基点が無い（テンプレートのどのバージョンとも一致せず、3 方向マージの基にする内容が無い。同梱のバージョンを {folder}/ に出力する）",
            folder = seed_merge_rel()
        ),
        Action::LostBase => msg!(
            "template.action_lost_base",
            "基点が無い（記録にある前のバージョンの内容が、この clone の git に無い。同梱のバージョンを {folder}/ に出力する）",
            folder = seed_merge_rel()
        ),
        Action::OtherVersion { older: true } => msg!(
            "template.action_older_version",
            "記録にあるバージョンより古いバージョンと一致する（記録にあるバージョンの内容をこの clone の git から読めないので、3 方向マージしない。ファイルは変えず、同梱のバージョンを {folder}/ に出力する）",
            folder = seed_merge_rel()
        ),
        Action::OtherVersion { older: false } => msg!(
            "template.action_other_version",
            "記録にあるのと別のバージョンと一致する（このリポジトリがそのバージョンに戻したのかを、この clone では判定できないので、3 方向マージしない。ファイルは変えず、同梱のバージョンを {folder}/ に出力する）",
            folder = seed_merge_rel()
        ),
        Action::Resolved => msg!(
            "template.action_resolved",
            "手動で直したと記録する（--resolved。ファイルは変えない）"
        ),
        Action::OtherLanguage(lang) => msg!(
            "template.action_other_language",
            "前に適用したバージョンが別の言語（{code}）で、編集してある（設定の言語を変えた clone。同梱のバージョンを {folder}/ に出力する）",
            code = lang.code(),
            folder = seed_merge_rel()
        ),
        Action::Broken(_) => msg!(
            "template.action_broken",
            "3 方向マージはできるが、結果が TOML として読めない（同じ表が 2 つになったなど。マージの結果を {folder}/ に出力する）",
            folder = seed_merge_rel()
        ),
        Action::Unmergeable(why) => msg!("template.action_unmergeable", "適用できない（{why}）", why = why),
        Action::ReplaceKeep(kept) => msg!(
            "template.action_replace_keep",
            "上書き（基点が無いファイル。元のファイルは {kept} に残す）",
            kept = kept
        ),
        Action::MergeKeep(_, kept) => msg!(
            "template.action_merge_keep",
            "適用する（基点が無いファイルのマージ。衝突なし。元のファイルは {kept} に残す）",
            kept = kept
        ),
        Action::Same | Action::Taken | Action::Deleted => return None,
    })
}

/// The line under a file that is merged over another base than the version in the record. None for the other files.
pub fn older_base_note(plan: &Plan, rel: &str) -> Option<String> {
    let note = plan.older_bases.get(rel)?;
    Some(if note.listed {
        msg!(
            "template.note_older_base",
            "注意: 記録にあるバージョンの内容がこの clone の git に無いので、より古いバージョン（{base}）を基点にした。このリポジトリが削除した行が戻ることがあるので、{rel} の差分を確認する（適用できないときは、{folder}/ の下の結果を確認する）",
            base = note.base,
            rel = rel,
            folder = seed_merge_rel()
        )
    } else {
        msg!(
            "template.note_unlisted_base",
            "注意: 記録にあるバージョンが、このハーネスが持つ過去のバージョンの一覧に無いので、別のバージョン（{base}）を基点にした。このリポジトリが削除した行が戻ることがあるので、{rel} の差分を確認する（適用できないときは、{folder}/ の下の結果を確認する）",
            base = note.base,
            rel = rel,
            folder = seed_merge_rel()
        )
    })
}

/// What becomes of the record of the seeds: rewritten or created when it changes, and left or not created when it does not.
fn record_state(plan: &Plan) -> String {
    if !plan.record_changed {
        if plan.record_existed {
            msg!("template.record_unchanged", "変わらない")
        } else {
            msg!("template.record_not_created", "作らない（適用したファイルが無い）")
        }
    } else if plan.record_existed {
        msg!("template.record_rewrite", "書き換える")
    } else {
        msg!("template.record_create", "作る")
    }
}

/// The line about the record before anything is written (`init` also shows it).
pub fn planned_record_line(plan: &Plan) -> String {
    msg!(
        "template.plan_record",
        "記録（{record_file}）: {record}",
        record_file = RECORD,
        record = record_state(plan)
    )
}

/// The summary line (`init` also shows it).
pub fn summary_line(plan: &Plan) -> String {
    msg!("template.plan_summary", "要約: {summary}", summary = summary(plan))
}

/// The number of results per unit (after "Summary: " in the summary line).
pub fn summary(plan: &Plan) -> String {
    let count = |outcome: Outcome| plan.units.iter().filter(|unit| unit.outcome() == outcome).count();
    msg!(
        "template.summary",
        "適用する {applied}・変更なし {passed}・エラー {errors}・断った {declined}・対象外 {excluded}（単位 {count}）",
        applied = count(Outcome::Apply),
        passed = count(Outcome::Pass),
        errors = count(Outcome::Error),
        declined = count(Outcome::Declined),
        excluded = count(Outcome::Excluded),
        count = plan.units.len()
    )
}

/// Prints the list of the first stage.
pub fn render(plan: &Plan, checking: bool) {
    println!(
        "{}",
        msg!(
            "template.plan_head",
            "適用の予定（template apply。同梱のテンプレート: {version}。単位はまとめて適用するファイルのグループ）",
            version = plan.version
        )
    );
    for unit in &plan.units {
        println!("  {}: {}", unit.name, unit_label(unit));
        for (rel, action) in &unit.files {
            if let Some(label) = file_label(action) {
                println!("    {label}: {rel}");
            }
            if let Some(note) = older_base_note(plan, rel) {
                println!("      {note}");
            }
        }
    }
    if !plan.gone.is_empty() {
        println!(
            "{}",
            msg!(
                "template.plan_gone",
                "  テンプレートから削除されたファイル（このリポジトリには残し、記録から外す）: {count} 件",
                count = plan.gone.len()
            )
        );
        for rel in &plan.gone {
            println!("    {rel}");
        }
    }
    if !plan.unknown.is_empty() {
        println!(
            "{}",
            msg!(
                "template.plan_unknown",
                "  記録にある単位のうち、このバージョンに無いもの（記録には残す）: {units}",
                units = plan.unknown.join(&list_separator())
            )
        );
    }
    println!("  {}", planned_record_line(plan));
    println!("{}", summary_line(plan));
    if checking {
        let stage = stage_paths(plan);
        if !stage.is_empty() {
            println!();
            println!(
                "{}",
                msg!(
                    "template.check_stage",
                    "--check なしで実行すると、template apply が次のパス（置いた・上書きした・適用したファイルと記録）を git add でステージする（commit はしない）:"
                )
            );
            for rel in &stage {
                println!("  {rel}");
            }
        }
        println!();
        println!("{}", msg!("template.check_only", "--check なので何も書いていない。"));
    }
}
