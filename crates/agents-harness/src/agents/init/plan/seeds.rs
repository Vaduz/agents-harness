//! The items of the stage 5 of the plan: the template seeds.

use crate::agents::init::ask::Asking;
use crate::agents::init::decide::{Decision, Seeds};
use crate::agents::init::view::{Mark, View};
use crate::agents::template;
use crate::msg;

/// The mark of a file of a seed unit by how it is handled.
fn file_mark(action: &template::plan::Action) -> Mark {
    if action.is_error() {
        Mark::Problem
    } else if action.writes() || *action == template::plan::Action::Resolved {
        Mark::Write
    } else {
        Mark::Pass
    }
}

/// The items of stage 5: the seeds. A unit is `✓` (passed, declined, not applicable), `→` (it applies) or `✗` (a file
/// cannot be applied). A file with no base is `?` when init will ask about it, and `✗` when it will not (standard input
/// is not a terminal: the file is skipped). The stages, in the order they are shown: the reason the plan is not shown
/// (`seed_plan`; when there is one, it is the only item), each unit and its files (`print_seed_units`), what vanished from
/// the template (`print_seed_gone`), the record (`seed_record_item`), and the summary.
pub(super) fn print_seed_items(
    view: &View,
    decision: &Decision,
    preview: Option<&template::plan::Plan>,
    asking: Asking,
) {
    let plan = match seed_plan(decision, preview) {
        Ok(plan) => plan,
        Err((mark, text)) => {
            view.item(mark, &text);
            return;
        }
    };
    print_seed_units(view, plan, asking);
    print_seed_gone(view, plan);
    let (mark, text) = seed_record_item(plan);
    view.item(mark, &text);
    view.item(Mark::Pass, &template::output::list::summary_line(plan));
}

/// The plan to show the seeds from, or the one item that shows why there is none: the seeds are left to the pinned
/// version (`?`), `--no-template` is given (`✓`), or the list could not be made (`?`), checked in this order.
fn seed_plan<'a>(
    decision: &Decision,
    preview: Option<&'a template::plan::Plan>,
) -> Result<&'a template::plan::Plan, (Mark, String)> {
    match decision.seeds {
        Seeds::Defer => {
            return Err((
                Mark::Ask,
                msg!(
                    "init.plan_seed_later",
                    "固定するバージョン（{version}）が実行中のバージョン（{running}）と違うので、ここでは適用しない（書いた後に、固定したバージョンで適用する）",
                    version = decision.version,
                    running = decision.running
                ),
            ));
        }
        Seeds::Handover => {
            return Err((
                Mark::Ask,
                msg!(
                    "init.plan_seed_handover",
                    "固定する最新の Release（{version}）が実行中のバージョン（{running}）と違う。書くときは、そのバージョンをインストールして、その init に続きを任せ、その seed を適用する（--dry は任せず、何もインストールしない）",
                    version = decision.version,
                    running = decision.running
                ),
            ));
        }
        Seeds::Off => {
            return Err((
                Mark::Pass,
                msg!("init.seed_off", "--no-template を指定したので、seed は適用しない"),
            ));
        }
        Seeds::Apply(_) => {}
    }
    preview.ok_or_else(|| {
        (
            Mark::Ask,
            msg!(
                "init.seed_no_preview",
                "一覧を作れなかった（書いた後に、理由を表示して終わる）"
            ),
        )
    })
}

/// The mark of a unit, from its result and its files. `?` only when the unit is an error because of files with no base
/// alone and init will ask about them; an error of any other file, or no asking (standard input is not a terminal), is `✗`.
fn unit_mark(outcome: template::plan::Outcome, files: &[(String, template::plan::Action)], asking: Asking) -> Mark {
    let asks = files.iter().any(|(_, action)| action.lacks_base());
    let others = files
        .iter()
        .any(|(_, action)| action.is_error() && !action.lacks_base());
    match outcome {
        template::plan::Outcome::Pass | template::plan::Outcome::Declined | template::plan::Outcome::Excluded => {
            Mark::Pass
        }
        template::plan::Outcome::Apply => Mark::Write,
        template::plan::Outcome::Error if asks && !others && asking != Asking::NotTerminal => Mark::Ask,
        template::plan::Outcome::Error => Mark::Problem,
    }
}

/// The line of a unit: its name and what becomes of it. When the mark is `?`, it is the choice about the files with no
/// base; otherwise `label` (called only then) gives the state of the unit.
fn unit_text(name: &str, mark: Mark, label: impl FnOnce() -> String) -> String {
    let label = if mark == Mark::Ask {
        msg!(
            "init.unit_ask",
            "基点の無いファイルの扱いを選ぶ（ほかのファイルは適用する）"
        )
    } else {
        label()
    };
    format!("{name}: {label}")
}

/// The line under a unit for one file: a file with no base is `?` (`✗` when init will not ask), the other files show
/// how they are handled, and a file with nothing to show has no line.
fn seed_file_item(rel: &str, action: &template::plan::Action, asking: Asking) -> Option<(Mark, String)> {
    if action.lacks_base() {
        let mark = if asking == Asking::NotTerminal {
            Mark::Problem
        } else {
            Mark::Ask
        };
        Some((mark, no_base_line(rel, action, asking)))
    } else {
        template::output::list::file_label(action).map(|label| (file_mark(action), format!("{label}: {rel}")))
    }
}

/// Each unit and the lines of its files.
fn print_seed_units(view: &View, plan: &template::plan::Plan, asking: Asking) {
    for unit in &plan.units {
        let mark = unit_mark(unit.outcome(), &unit.files, asking);
        view.item(
            mark,
            &unit_text(&unit.name, mark, || template::output::list::unit_label(unit)),
        );
        for (rel, action) in &unit.files {
            if let Some((mark, text)) = seed_file_item(rel, action, asking) {
                view.detail(mark, &text);
            }
            if let Some(note) = template::output::list::older_base_note(plan, rel) {
                view.note(&note);
            }
        }
    }
}

/// What vanished from the template: the count, then a line for each path. Nothing is shown when nothing vanished.
fn print_seed_gone(view: &View, plan: &template::plan::Plan) {
    if plan.gone.is_empty() {
        return;
    }
    view.item(
        Mark::Ask,
        &msg!(
            "init.seed_gone",
            "テンプレートから無くなったファイル（このリポジトリには残し、記録から外す）: {count} 件",
            count = plan.gone.len()
        ),
    );
    for rel in &plan.gone {
        view.note(rel);
    }
}

/// The item of the record of the seeds: `→` when it changes and `✓` when it does not. The line is the one of the list of
/// `template apply`.
fn seed_record_item(plan: &template::plan::Plan) -> (Mark, String) {
    (
        if plan.record_changed { Mark::Write } else { Mark::Pass },
        template::output::list::planned_record_line(plan),
    )
}

/// The line about a file with no base, by whether init asks about it. A file of another version than the one in the
/// record gives its own reason, because it does match a version of the template.
fn no_base_line(rel: &str, action: &template::plan::Action, asking: Asking) -> String {
    if matches!(action, template::plan::Action::OtherVersion { .. }) {
        return other_version_line(rel, action, asking);
    }
    match asking {
        Asking::Terminal => msg!(
            "init.no_base_ask",
            "{rel}: 基点が無い（テンプレートのどのバージョンとも一致せず、3 方向マージの基にする内容が無い）。この後で「上書き / マージ / スキップ」を選ぶ",
            rel = rel
        ),
        Asking::Dry => msg!(
            "init.no_base_dry",
            "{rel}: 基点が無い（テンプレートのどのバージョンとも一致せず、3 方向マージの基にする内容が無い）。--dry なしでターミナルから実行すると、ここで「上書き / マージ / スキップ」を選ぶ（ターミナルでなければ聞かずにスキップする）",
            rel = rel
        ),
        Asking::NotTerminal => msg!(
            "init.no_base_skip",
            "{rel}: 基点が無い（テンプレートのどのバージョンとも一致せず、3 方向マージの基にする内容が無い）。ターミナルでないので聞かずにスキップし、同梱のバージョンを {folder}/ に出力する",
            rel = rel,
            folder = template::place::seed_merge_rel()
        ),
    }
}

/// `no_base_line` for a file of another version than the one in the record.
fn other_version_line(rel: &str, action: &template::plan::Action, asking: Asking) -> String {
    let then = match asking {
        Asking::Terminal => msg!("init.other_version_ask", "この後で「上書き / マージ / スキップ」を選ぶ"),
        Asking::Dry => msg!(
            "init.other_version_dry",
            "--dry なしでターミナルから実行すると、ここで「上書き / マージ / スキップ」を選ぶ（ターミナルでなければ聞かずにスキップする）"
        ),
        Asking::NotTerminal => msg!(
            "init.other_version_skip",
            "ターミナルでないので聞かずにスキップし、同梱のバージョンを {folder}/ に出力する",
            folder = template::place::seed_merge_rel()
        ),
    };
    msg!(
        "init.other_version",
        "{rel}: {reason}（記録にあるバージョンを基点にできないので、3 方向マージしない）。{then}",
        rel = rel,
        reason = action.describe(),
        then = then
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::init::decide::Origin;
    use crate::delivery;
    use crate::delivery::template_ledger::record::RECORD;
    use crate::i18n::Lang;
    use std::path::PathBuf;

    #[test]
    fn no_base_line_says_whether_init_asks() {
        // Passing example: on a terminal it says it asks after the plan; with --dry it says it will ask on a terminal.
        // Failing example: without a terminal it says it skips and names the place of the output (it never says it asks).
        assert!(
            no_base_line("README.md", &template::plan::Action::NoBase, Asking::Terminal)
                .contains("この後で「上書き / マージ / スキップ」を選ぶ")
        );
        let dry = no_base_line("README.md", &template::plan::Action::NoBase, Asking::Dry);
        assert!(dry.contains("ターミナルから実行すると") && dry.contains("ターミナルでなければ聞かずにスキップする"));
        let skip = no_base_line("README.md", &template::plan::Action::NoBase, Asking::NotTerminal);
        assert!(skip.contains("ターミナルでないので聞かずにスキップし") && skip.contains("-harness-seed-merge/"));
        assert!(!skip.contains("選ぶ"));
    }

    #[test]
    fn a_file_of_another_version_is_asked_about_with_its_own_reason() {
        let older = template::plan::Action::OtherVersion { older: true };
        let files = vec![("a".to_string(), older.clone())];
        // Passing example: init asks about it like a file with no base, and does not say that it matches no version.
        assert_eq!(
            unit_mark(template::plan::Outcome::Error, &files, Asking::Terminal),
            Mark::Ask
        );
        let line = no_base_line("README.md", &older, Asking::Terminal);
        assert!(
            line.contains("記録より古いバージョンと一致する")
                && line.contains("この後で「上書き / マージ / スキップ」を選ぶ")
        );
        assert!(!line.contains("どのバージョンとも一致せず"));
        let other = template::plan::Action::OtherVersion { older: false };
        assert!(no_base_line("README.md", &other, Asking::Dry).contains("記録と別のバージョンと一致する"));
        // Failing example: without a terminal it says it skips, and never says it asks.
        let skip = no_base_line("README.md", &older, Asking::NotTerminal);
        assert!(skip.contains("ターミナルでないので聞かずにスキップし") && !skip.contains("選ぶ"));
        assert_eq!(
            unit_mark(template::plan::Outcome::Error, &files, Asking::NotTerminal),
            Mark::Problem
        );
    }

    fn decision_for_seeds(seeds: Seeds) -> Decision {
        Decision {
            root: PathBuf::new(),
            config_missing: false,
            current: Some("v1.0.0".to_string()),
            running: "v2.0.0".to_string(),
            version: "v1.0.0".to_string(),
            origin: Origin::Current,
            lang: Lang::Ja,
            lang_origin: String::new(),
            seeds,
            mise: None,
            env_ready: false,
        }
    }

    fn empty_seed_plan() -> template::plan::Plan {
        template::plan::Plan {
            version: "v1.0.0".to_string(),
            units: Vec::new(),
            gone: Vec::new(),
            unknown: Vec::new(),
            record_existed: false,
            record: delivery::template_ledger::record::Record::default(),
            record_changed: false,
            adopted: Vec::new(),
            older_bases: std::collections::BTreeMap::new(),
        }
    }

    #[test]
    fn seed_plan_gives_the_reason_when_the_seeds_are_not_shown() {
        // Passing example: with the seeds applied here and a list, the plan itself comes.
        // Failing examples: seeds left to the pinned version (`?`, with both versions), seeds not applied (`✓`,
        // `--no-template`), and a list that could not be made (`?`).
        let plan = empty_seed_plan();
        let ready = decision_for_seeds(Seeds::Apply(template::source::Source::bundled(Lang::Ja).unwrap()));
        assert!(std::ptr::eq(seed_plan(&ready, Some(&plan)).unwrap(), &raw const plan));
        let (mark, text) = seed_plan(&decision_for_seeds(Seeds::Defer), Some(&plan)).err().unwrap();
        assert_eq!(mark, Mark::Ask);
        assert!(text.contains("v1.0.0") && text.contains("v2.0.0") && text.contains("ここでは適用しない"));
        let (mark, text) = seed_plan(&decision_for_seeds(Seeds::Handover), Some(&plan))
            .err()
            .unwrap();
        assert_eq!(mark, Mark::Ask);
        assert!(text.contains("続きを任せ") && text.contains("--dry は任せず"));
        let (mark, text) = seed_plan(&decision_for_seeds(Seeds::Off), Some(&plan)).err().unwrap();
        assert_eq!(mark, Mark::Pass);
        assert!(text.contains("--no-template"));
        let (mark, text) = seed_plan(&ready, None).err().unwrap();
        assert_eq!(mark, Mark::Ask);
        assert!(text.contains("一覧を作れなかった"));
    }

    #[test]
    fn unit_mark_asks_only_for_files_with_no_base_alone() {
        // Passing examples: a pass, a declined and an excluded unit are `✓`; one to apply is `→`; an error made of files
        // with no base alone is `?` when init asks (a terminal, or `--dry`).
        // Failing examples: the same error is `✗` when init does not ask, and `✗` when another error file is in it.
        let no_base = vec![("a".to_string(), template::plan::Action::NoBase)];
        let lost_base = vec![("a".to_string(), template::plan::Action::LostBase)];
        let broken = vec![("a".to_string(), template::plan::Action::Unmergeable("x".to_string()))];
        let mixed = vec![
            ("a".to_string(), template::plan::Action::NoBase),
            ("b".to_string(), template::plan::Action::Unmergeable("x".to_string())),
        ];
        for outcome in [
            template::plan::Outcome::Pass,
            template::plan::Outcome::Declined,
            template::plan::Outcome::Excluded,
        ] {
            assert_eq!(
                unit_mark(outcome, &no_base, Asking::Terminal),
                Mark::Pass,
                "{outcome:?}"
            );
        }
        assert_eq!(
            unit_mark(template::plan::Outcome::Apply, &[], Asking::Terminal),
            Mark::Write
        );
        for asking in [Asking::Terminal, Asking::Dry] {
            assert_eq!(
                unit_mark(template::plan::Outcome::Error, &no_base, asking),
                Mark::Ask,
                "{asking:?}"
            );
            assert_eq!(
                unit_mark(template::plan::Outcome::Error, &lost_base, asking),
                Mark::Ask,
                "{asking:?}"
            );
            assert_eq!(
                unit_mark(template::plan::Outcome::Error, &broken, asking),
                Mark::Problem,
                "{asking:?}"
            );
            assert_eq!(
                unit_mark(template::plan::Outcome::Error, &mixed, asking),
                Mark::Problem,
                "{asking:?}"
            );
        }
        assert_eq!(
            unit_mark(template::plan::Outcome::Error, &no_base, Asking::NotTerminal),
            Mark::Problem
        );
    }

    #[test]
    fn unit_text_names_the_choice_only_when_init_asks() {
        // Passing example: with `?` the line says the files with no base are chosen, and the label is not asked for.
        // Failing example: with another mark the line shows the label that was given.
        let asked = unit_text("docs", Mark::Ask, || panic!("the label is not used"));
        assert!(asked.starts_with("docs: ") && asked.contains("基点の無いファイルの扱いを選ぶ"));
        assert_eq!(unit_text("docs", Mark::Write, || "当てる".to_string()), "docs: 当てる");
        assert_eq!(unit_text("docs", Mark::Problem, || "衝突".to_string()), "docs: 衝突");
    }

    #[test]
    fn seed_file_item_shows_a_file_by_how_it_is_handled() {
        // Passing examples: a file with no base is `?` with the line of `no_base_line` (`✗` when init does not ask); a file
        // that is written is `→` with its label and path; one that cannot be applied is `✗`.
        // Failing example: a file that is the same, taken in or deleted has no line.
        for (asking, mark) in [
            (Asking::Terminal, Mark::Ask),
            (Asking::Dry, Mark::Ask),
            (Asking::NotTerminal, Mark::Problem),
        ] {
            assert_eq!(
                seed_file_item("README.md", &template::plan::Action::NoBase, asking),
                Some((mark, no_base_line("README.md", &template::plan::Action::NoBase, asking)))
            );
        }
        let (mark, text) = seed_file_item("a/b.md", &template::plan::Action::Place, Asking::Terminal).unwrap();
        assert_eq!(mark, Mark::Write);
        assert!(text.ends_with(": a/b.md"));
        let (mark, _) = seed_file_item(
            "a/b.md",
            &template::plan::Action::Unmergeable("x".to_string()),
            Asking::Terminal,
        )
        .unwrap();
        assert_eq!(mark, Mark::Problem);
        for action in [
            template::plan::Action::Same,
            template::plan::Action::Taken,
            template::plan::Action::Deleted,
        ] {
            assert_eq!(seed_file_item("a/b.md", &action, Asking::Terminal), None);
        }
    }

    #[test]
    fn seed_record_item_follows_whether_the_record_exists_and_changes() {
        // Passing examples: a record that changes is `→` ("rewritten" if it existed, "created" if not).
        // Failing examples: a record that does not change is `✓` ("the same" if it existed, "not created" if not).
        let cases = [
            (true, true, Mark::Write, "書き換える"),
            (true, false, Mark::Write, "作る"),
            (false, true, Mark::Pass, "変わらない"),
            (false, false, Mark::Pass, "作らない（適用したファイルが無い）"),
        ];
        for (changed, existed, mark, word) in cases {
            let mut plan = empty_seed_plan();
            plan.record_changed = changed;
            plan.record_existed = existed;
            let (shown, text) = seed_record_item(&plan);
            assert_eq!(shown, mark, "{changed} {existed}");
            assert_eq!(text, format!("記録（{RECORD}）: {word}"), "{changed} {existed}");
        }
    }
}
