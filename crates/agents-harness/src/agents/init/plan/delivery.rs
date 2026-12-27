//! The items of the stage 4 of the plan: the delivered files and the wiring, in the judgment of sync.

use crate::agents::init::view::{Mark, View};
use crate::agents::sync;
use crate::agents::sync::plan::render::{Section, create_label, kept_seeds_label, sections};
use crate::{githooks, msg, pin};

/// One item of stage 4 with a list under it: the count, and a line for each path.
fn print_listed(view: &View, mark: Mark, label: &str, items: &[String]) {
    if items.is_empty() {
        return;
    }
    view.item(
        mark,
        &msg!(
            "init.delivery_count",
            "{label}: {count} 件",
            label = label,
            count = items.len()
        ),
    );
    for item in items {
        view.note(item);
    }
}

/// The items of stage 4: the delivered files and the wiring, in the judgment of sync. What differs is written (`→`); a
/// file that cannot be written is a problem (`✗`); what is left alone but worth a look is `?`; if nothing differs, one
/// passed item. The stages, in the order they are written: the lists of the plan (`sections`, `section_item`), the wiring
/// of the hooks (`hooks_path_item`), the lines of the record (`record_items`), and the passed item (`same_item`).
pub(super) fn print_delivery_items(view: &View, plan: &sync::plan::Plan) {
    for (section, items) in sections(plan) {
        let (mark, label) = section_item(section);
        print_listed(view, mark, &label, &items);
    }
    let (mark, text) = hooks_path_item(plan);
    view.item(mark, &text);
    for (mark, text) in record_items(plan) {
        view.item(mark, &text);
    }
    if let Some((mark, text)) = same_item(plan) {
        view.item(mark, &text);
    }
}

/// The mark and the label of a list of the plan: what is written is `→`, what cannot be written is `✗`, and what is left
/// alone but worth a look is `?`. The labels of the last three say more than those of `sync`: what to do about them.
fn section_item(section: Section) -> (Mark, String) {
    match section {
        Section::Delete => (
            Mark::Write,
            msg!(
                "init.delivery_delete",
                "消す（前に届けて、このバージョンでは届けないもの）"
            ),
        ),
        Section::Overwrite => (
            Mark::Write,
            msg!("init.delivery_overwrite", "上書きする（中身か実行権限が違う）"),
        ),
        Section::Create => (Mark::Write, create_label()),
        Section::Symlink => (Mark::Write, msg!("init.delivery_symlink", "張る・張り直す symlink")),
        Section::Merge => (
            Mark::Write,
            msg!("init.delivery_merge", "一部のキーだけ混ぜる（ハーネスが持つキー）"),
        ),
        Section::Blocked => (
            Mark::Problem,
            msg!(
                "init.delivery_blocked",
                "書けないもの（実体が在るか、親に symlink が挟まる。中身は消さない。整えてから打ち直す）"
            ),
        ),
        Section::Unsafe => (
            Mark::Ask,
            msg!(
                "init.delivery_unsafe",
                "記録に在るが消さないもの（絶対パス・.. ・.git の中。見て手で整える）"
            ),
        ),
        Section::Stray => (
            Mark::Ask,
            msg!(
                "init.delivery_stray",
                "届ける置き場に在る、届けていないもの（消さない。見て要るか決める）"
            ),
        ),
        Section::KeptSeeds => (Mark::Ask, kept_seeds_label()),
    }
}

/// The item of the place of the git hooks: written (`→`) when `core.hooksPath` is pointed again, passed when it already
/// points at the place, and `?` when it is not pointed (the reason is shown).
fn hooks_path_item(plan: &sync::plan::Plan) -> (Mark, String) {
    match plan.hooks_path {
        githooks::State::Write => (
            Mark::Write,
            msg!(
                "init.delivery_hooks_path",
                "git の hook の置き場: この clone の core.hooksPath を {hooks_dir} にする",
                hooks_dir = githooks::HOOKS_DIR
            ),
        ),
        githooks::State::Set => (
            Mark::Pass,
            msg!(
                "init.delivery_hooks_path_set",
                "git の hook の置き場: core.hooksPath はもう {hooks_dir} を指している",
                hooks_dir = githooks::HOOKS_DIR
            ),
        ),
        githooks::State::Skip => (
            Mark::Ask,
            msg!(
                "init.delivery_hooks_path_skip",
                "git の hook の置き場: 向けない（{reason}）。点検の C12 が手順を出す",
                reason = plan.hooks_path_reason
            ),
        ),
    }
}

/// The lines written last: the list of what was delivered (when it changes), then the language of the delivered documents
/// (when it changes). Both are `→`.
fn record_items(plan: &sync::plan::Plan) -> Vec<(Mark, String)> {
    let mut items = Vec::new();
    if plan.record_changed {
        items.push((
            Mark::Write,
            msg!(
                "init.delivery_record",
                "最後に書く: {pin_file} の {delivered}（前に届けた一覧。{count} 件）",
                pin_file = pin::PATH,
                delivered = pin::DELIVERED,
                count = plan.record.len()
            ),
        ));
    }
    if plan.language_changed {
        items.push((
            Mark::Write,
            msg!(
                "init.delivery_language",
                "最後に書く: {pin_file} の {language}（届ける文書の言語。{code}）",
                pin_file = pin::PATH,
                language = pin::LANGUAGE,
                code = plan.language.code()
            ),
        ));
    }
    items
}

/// The passed item for when nothing is written: shown when the plan has no difference (`Plan::has_diff()`, the one
/// judgement of sync) and nothing is blocked. `None` otherwise.
fn same_item(plan: &sync::plan::Plan) -> Option<(Mark, String)> {
    if plan.has_diff() {
        return None;
    }
    Some((
        Mark::Pass,
        msg!("init.delivery_same", "届けるファイルと配線は、もう一致している"),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Lang;
    use crate::test_support::strings;

    fn empty_plan() -> sync::plan::Plan {
        sync::plan::Plan {
            delete: Vec::new(),
            unsafe_paths: Vec::new(),
            overwrite: Vec::new(),
            create: Vec::new(),
            symlink: Vec::new(),
            blocked: Vec::new(),
            merge: Vec::new(),
            stray: Vec::new(),
            kept_seeds: Vec::new(),
            record: Vec::new(),
            record_changed: false,
            language: Lang::Ja,
            language_changed: false,
            hooks_path: githooks::State::Set,
            hooks_path_reason: String::new(),
        }
    }

    #[test]
    fn section_item_marks_blocked_as_a_problem_and_the_rest_as_a_look() {
        // Passing example: the lists that are written are `→`, what cannot be written is `✗`, and what is left alone is
        // `?`. Failing example: no list that is left alone is `→`.
        let plan = empty_plan();
        let marks: Vec<Mark> = sections(&plan)
            .iter()
            .map(|(section, _)| section_item(*section).0)
            .collect();
        let expected = [
            [Mark::Write; 5].as_slice(),
            &[Mark::Problem, Mark::Ask, Mark::Ask, Mark::Ask],
        ]
        .concat();
        assert_eq!(marks, expected);
    }

    #[test]
    fn hooks_path_item_follows_the_state() {
        // Passing example: pointing again is written, an already pointed place is passed, and a place that is not
        // pointed is `?` with the reason.
        let mut plan = empty_plan();
        plan.hooks_path = githooks::State::Write;
        let (mark, text) = hooks_path_item(&plan);
        assert_eq!(mark, Mark::Write);
        assert!(text.contains(githooks::HOOKS_DIR) && text.contains("にする"));
        plan.hooks_path = githooks::State::Set;
        let (mark, text) = hooks_path_item(&plan);
        assert_eq!(mark, Mark::Pass);
        assert!(text.contains("もう") && text.contains(githooks::HOOKS_DIR));
        plan.hooks_path = githooks::State::Skip;
        plan.hooks_path_reason = "別の値が在る".to_string();
        let (mark, text) = hooks_path_item(&plan);
        assert_eq!(mark, Mark::Ask);
        assert!(text.contains("向けない（別の値が在る）"));
    }

    #[test]
    fn record_items_write_only_what_changes() {
        // Passing example: the record line comes before the language line, and each comes only when it changes.
        // Failing example: when neither changes, there is no line.
        let mut plan = empty_plan();
        assert!(record_items(&plan).is_empty());
        plan.record = strings(&["a", "b", "c"]);
        plan.record_changed = true;
        let items = record_items(&plan);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].0, Mark::Write);
        assert!(items[0].1.contains(pin::DELIVERED) && items[0].1.contains("3 件"));
        plan.record_changed = false;
        plan.language_changed = true;
        plan.language = Lang::En;
        let items = record_items(&plan);
        assert_eq!(items.len(), 1);
        assert!(items[0].1.contains(pin::LANGUAGE) && items[0].1.contains("en"));
        plan.record_changed = true;
        let items = record_items(&plan);
        assert_eq!(items.len(), 2);
        assert!(items[0].1.contains(pin::DELIVERED) && items[1].1.contains(pin::LANGUAGE));
    }

    #[test]
    fn same_item_is_only_for_when_nothing_is_written_or_blocked() {
        // Passing example: with nothing to write and nothing blocked, the passed item comes (a stray or an unsafe path
        // alone does not stop it).
        // Failing examples: a list of what is written, a blocked path, a new `core.hooksPath`, a record that changes and
        // a language that changes each stop it.
        let mut plan = empty_plan();
        plan.stray = strings(&["s"]);
        plan.unsafe_paths = strings(&["/abs"]);
        let (mark, text) = same_item(&plan).unwrap();
        assert_eq!(mark, Mark::Pass);
        assert!(text.contains("もう一致している"));
        let with_create = {
            let mut plan = empty_plan();
            plan.create = strings(&["n"]);
            plan
        };
        assert!(same_item(&with_create).is_none());
        let mut with_overwrite = empty_plan();
        with_overwrite.overwrite = vec![sync::plan::Overwrite::content("o")];
        assert!(same_item(&with_overwrite).is_none());
        let stops: [fn(&mut sync::plan::Plan); 4] = [
            |p| p.blocked = vec!["b".to_string()],
            |p| p.hooks_path = githooks::State::Write,
            |p| p.record_changed = true,
            |p| p.language_changed = true,
        ];
        for stop in stops {
            let mut plan = empty_plan();
            stop(&mut plan);
            assert!(same_item(&plan).is_none());
        }
        // A `core.hooksPath` that is not pointed does not stop it.
        let mut plan = empty_plan();
        plan.hooks_path = githooks::State::Skip;
        assert!(same_item(&plan).is_some());
    }

    // Passing example: a plan that differs in none of the fields `has_diff` reads gives the passed item. Failing examples:
    // a plan that differs in exactly one of them does not, and the item is present exactly when `has_diff` is false.
    #[test]
    fn same_item_is_present_exactly_when_the_plan_has_no_difference() {
        let one_field: [fn(&mut sync::plan::Plan); 10] = [
            |p| p.delete = vec!["d".to_string()],
            |p| p.overwrite = vec![sync::plan::Overwrite::mode_only("o")],
            |p| p.create = vec!["c".to_string()],
            |p| p.symlink = vec!["l".to_string()],
            |p| p.blocked = vec!["b".to_string()],
            |p| {
                p.merge = vec![sync::merge::Merged {
                    rel: "m.json".to_string(),
                    data: crate::pyjson::value::Json::Null,
                    keys: vec!["k".to_string()],
                    missing: false,
                }];
            },
            |p| p.record_changed = true,
            |p| p.language_changed = true,
            |p| p.hooks_path = githooks::State::Write,
            |_| {},
        ];
        for change in one_field {
            let mut plan = empty_plan();
            change(&mut plan);
            assert_eq!(same_item(&plan).is_some(), !plan.has_diff());
        }
        assert!(same_item(&empty_plan()).is_some());
    }
}
