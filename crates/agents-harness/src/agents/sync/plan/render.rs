//! The first-stage output of the plan (`render()`): the sections of "what will be touched", and the place of git hooks.

use super::Plan;
use crate::agents::sync::{check_only, list_separator};
use crate::{githooks, msg, pin};

/// The first-stage "what will be touched". With `--check`, `stage` (what a run without it would stage; see
/// `stage::paths_to_stage()`) is listed before the note.
///
/// The output is made of these stages, in order: the heading; a section for each list of the plan (`sections`,
/// `section_label`, `print_section`); the place of git hooks (`hooks_path_lines`); the two lines for what is written last
/// (`record_line`, `language_line`); the note for `--check`.
pub fn render(plan: &Plan, checking: bool, title: &str, stage: &[String]) {
    println!("{title}");
    for (section, items) in sections(plan) {
        let (label, shown_when_empty) = section_label(section);
        if shown_when_empty || !items.is_empty() {
            print_section(&label, &items);
        }
    }
    for line in hooks_path_lines(plan, checking) {
        println!("{line}");
    }
    for line in record_line(plan).into_iter().chain(language_line(plan)) {
        println!("{line}");
    }
    if checking {
        if !stage.is_empty() {
            println!();
            println!(
                "{}",
                msg!(
                    "sync.check_stage",
                    "--check を付けずに実行すると、配布・書き換え・削除するファイルを、sync が次のパスで git add してステージする（commit はしない）:"
                )
            );
            for rel in stage {
                println!("  {rel}");
            }
        }
        println!();
        println!("{}", check_only());
    }
}

/// A list of the plan. `sync` shows each as a section and `init` as an item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Delete,
    Overwrite,
    Create,
    Symlink,
    Merge,
    Blocked,
    Unsafe,
    Stray,
    KeptSeeds,
}

/// Every list of the plan with its lines, in the order `sync` and `init` show them.
pub fn sections(plan: &Plan) -> [(Section, Vec<String>); 9] {
    [
        (Section::Delete, plan.delete.clone()),
        (Section::Overwrite, overwrite_items(plan)),
        (Section::Create, plan.create.clone()),
        (Section::Symlink, plan.symlink.clone()),
        (Section::Merge, merge_items(plan)),
        (Section::Blocked, plan.blocked.clone()),
        (Section::Unsafe, plan.unsafe_paths.clone()),
        (Section::Stray, plan.stray.clone()),
        (Section::KeptSeeds, plan.kept_seeds.clone()),
    ]
}

/// The lines of the overwrite list: a path whose content is the same and only the executable bit differs says so.
fn overwrite_items(plan: &Plan) -> Vec<String> {
    plan.overwrite
        .iter()
        .map(|item| {
            if item.mode_only {
                msg!("sync.mode_only", "{rel}（実行権限だけが違う）", rel = item.rel)
            } else {
                item.rel.clone()
            }
        })
        .collect()
}

/// The lines of the merge list: the file, the keys, and a note when the file itself is missing.
fn merge_items(plan: &Plan) -> Vec<String> {
    plan.merge
        .iter()
        .map(|item| {
            msg!(
                "sync.merge_item",
                "{file} の {keys}{note}",
                file = item.rel,
                keys = item.keys.join(&list_separator()),
                note = if item.missing {
                    msg!("sync.merge_missing", "（ファイルごと無いので置く）")
                } else {
                    String::new()
                }
            )
        })
        .collect()
}

/// The label of the list of new files, the same in `sync` and `init`.
pub fn create_label() -> String {
    msg!("sync.section.create", "新しく置く")
}

/// The label of the list of the earlier seed copies that are kept, the same in `sync` and `init`.
pub fn kept_seeds_label() -> String {
    msg!(
        "sync.section.kept_seeds",
        "前の seed のコピーで、編集してあるか、単位を断ってあるもの（削除しない。要らなければ手動で削除する）"
    )
}

/// The label of a section of `sync`, and whether the section is shown when its list is empty (with the count 0).
fn section_label(section: Section) -> (String, bool) {
    match section {
        Section::Delete => (
            msg!(
                "sync.section.delete",
                "削除する（前に配布して、このバージョンでは配布しないもの）"
            ),
            true,
        ),
        Section::Overwrite => (
            msg!("sync.section.overwrite", "上書きする（中身か実行権限が違う）"),
            true,
        ),
        Section::Create => (create_label(), true),
        Section::Symlink => (msg!("sync.section.symlink", "作る・作り直す symlink"), true),
        Section::Merge => (
            msg!(
                "sync.section.merge",
                "一部のキーだけマージする（ハーネスが管理するキー）"
            ),
            true,
        ),
        Section::Blocked => (
            msg!(
                "sync.section.blocked",
                "書けないもの（実体があるか、親が symlink。中身は削除しない）"
            ),
            false,
        ),
        Section::Unsafe => (
            msg!(
                "sync.section.unsafe",
                "記録にあるが削除しないもの（絶対パス・.. ・.git の中）"
            ),
            false,
        ),
        Section::Stray => (
            msg!(
                "sync.section.stray",
                "配布先のディレクトリにある、配布していないもの（削除しない）"
            ),
            false,
        ),
        Section::KeptSeeds => (kept_seeds_label(), false),
    }
}

/// The heading line of a section, with its count.
fn section_heading(label: &str, count: usize) -> String {
    msg!(
        "sync.section_count",
        "  {label}: {count} 件",
        label = label,
        count = count
    )
}

/// Prints a section: the heading, then one line per item.
fn print_section(label: &str, items: &[String]) {
    println!("{}", section_heading(label, items.len()));
    for item in items {
        println!("    {item}");
    }
}

/// The lines for the place of git hooks. The note that the repointing is not counted in the exit code is shown only for
/// `--check` and only when core.hooksPath will be written.
fn hooks_path_lines(plan: &Plan, checking: bool) -> Vec<String> {
    match plan.hooks_path {
        githooks::State::Write => {
            let mut lines = vec![msg!(
                "sync.plan_hooks_path",
                "  git のフックの場所: この clone の core.hooksPath を {hooks_dir} にする",
                hooks_dir = githooks::HOOKS_DIR
            )];
            if checking {
                lines.push(msg!(
                    "sync.plan_hooks_path_note",
                    "    （clone ごとの設定なので --check の終了コードには数えない。向いているかは点検の C12 が見る）"
                ));
            }
            lines
        }
        githooks::State::Set => vec![msg!(
            "sync.plan_hooks_path_set",
            "  git のフックの場所: core.hooksPath はもう {hooks_dir} を指している",
            hooks_dir = githooks::HOOKS_DIR
        )],
        githooks::State::Skip => vec![msg!(
            "sync.plan_hooks_path_skip",
            "  git のフックの場所: 向けない（{reason}）。点検の C12 が手順を表示する",
            reason = plan.hooks_path_reason
        )],
    }
}

/// The line for the record written last. None if the record does not change.
fn record_line(plan: &Plan) -> Option<String> {
    plan.record_changed.then(|| {
        msg!(
            "sync.plan_record",
            "  最後に書く: {pin_file} の {delivered}（前に配布した一覧。{count} 件）",
            pin_file = pin::PATH,
            delivered = pin::DELIVERED,
            count = plan.record.len()
        )
    })
}

/// The line for the language written last. None if the language line does not change.
fn language_line(plan: &Plan) -> Option<String> {
    plan.language_changed.then(|| {
        msg!(
            "sync.plan_language",
            "  最後に書く: {pin_file} の {language}（配布する文書の言語。{code}）",
            pin_file = pin::PATH,
            language = pin::LANGUAGE,
            code = plan.language.code()
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::sync::merge::Merged;
    use crate::agents::sync::plan::Overwrite;
    use crate::i18n::Lang;

    fn empty_plan() -> Plan {
        Plan {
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
    fn overwrite_items_mark_only_the_mode_only_paths() {
        let mut plan = empty_plan();
        plan.overwrite = vec![Overwrite::mode_only("a.sh"), Overwrite::content("b.md")];
        assert_eq!(
            overwrite_items(&plan),
            vec!["a.sh（実行権限だけが違う）".to_string(), "b.md".to_string()]
        );
        plan.overwrite = vec![Overwrite::content("a.sh"), Overwrite::content("b.md")];
        assert_eq!(overwrite_items(&plan), vec!["a.sh".to_string(), "b.md".to_string()]);
    }

    #[test]
    fn merge_items_note_a_missing_file_only() {
        let mut plan = empty_plan();
        plan.merge = vec![
            Merged {
                rel: "a.json".to_string(),
                data: crate::pyjson::value::Json::Null,
                keys: vec!["k1".to_string(), "k2".to_string()],
                missing: false,
            },
            Merged {
                rel: "b.json".to_string(),
                data: crate::pyjson::value::Json::Null,
                keys: vec!["k".to_string()],
                missing: true,
            },
        ];
        let items = merge_items(&plan);
        assert!(items[0].starts_with("a.json の k1"));
        assert!(items[0].contains("k2"));
        assert!(!items[0].contains("ファイルごと無い"));
        assert!(items[1].starts_with("b.json の k"));
        assert!(items[1].ends_with("（ファイルごと無いので置く）"));
    }

    #[test]
    fn sections_keep_the_order_and_the_items() {
        // Passing example: the lists come in the order delete, overwrite, create, symlink, merge, blocked, unsafe, stray,
        // kept seeds, each with its own items. Failing example: a list with nothing set stays in its place with no item.
        let mut plan = empty_plan();
        plan.delete = vec!["d".to_string()];
        plan.overwrite = vec![Overwrite::content("o")];
        plan.create = vec!["c1".to_string(), "c2".to_string()];
        plan.symlink = vec!["l".to_string()];
        plan.blocked = vec!["b".to_string()];
        plan.unsafe_paths = vec!["/abs".to_string()];
        plan.stray = vec!["s".to_string()];
        plan.kept_seeds = vec!["k".to_string()];
        let shown: Vec<(Section, String)> = sections(&plan)
            .into_iter()
            .map(|(section, items)| (section, items.join(",")))
            .collect();
        let expected = [
            (Section::Delete, "d"),
            (Section::Overwrite, "o"),
            (Section::Create, "c1,c2"),
            (Section::Symlink, "l"),
            (Section::Merge, ""),
            (Section::Blocked, "b"),
            (Section::Unsafe, "/abs"),
            (Section::Stray, "s"),
            (Section::KeptSeeds, "k"),
        ];
        assert_eq!(shown, expected.map(|(section, items)| (section, items.to_string())));
        assert!(sections(&empty_plan()).iter().all(|(_, items)| items.is_empty()));
    }

    #[test]
    fn only_the_first_five_sections_are_shown_when_empty() {
        for (section, items) in sections(&empty_plan()) {
            let (label, shown_when_empty) = section_label(section);
            let written = matches!(
                section,
                Section::Delete | Section::Overwrite | Section::Create | Section::Symlink | Section::Merge
            );
            assert_eq!(shown_when_empty, written, "{section:?}");
            assert!(!label.is_empty() && items.is_empty(), "{section:?}");
        }
    }

    #[test]
    fn section_heading_shows_the_count() {
        assert_eq!(section_heading("新しく置く", 0), "  新しく置く: 0 件");
        assert_eq!(section_heading("新しく置く", 3), "  新しく置く: 3 件");
    }

    #[test]
    fn hooks_path_note_is_only_for_check_and_write() {
        let mut plan = empty_plan();
        plan.hooks_path = githooks::State::Write;
        assert_eq!(hooks_path_lines(&plan, true).len(), 2);
        assert_eq!(hooks_path_lines(&plan, false).len(), 1);
        plan.hooks_path = githooks::State::Set;
        assert_eq!(hooks_path_lines(&plan, true).len(), 1);
        plan.hooks_path = githooks::State::Skip;
        plan.hooks_path_reason = "理由".to_string();
        let lines = hooks_path_lines(&plan, true);
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains("向けない（理由）"));
    }

    #[test]
    fn record_and_language_lines_follow_their_flags() {
        let mut plan = empty_plan();
        assert_eq!(record_line(&plan), None);
        assert_eq!(language_line(&plan), None);
        plan.record = vec!["a".to_string(), "b".to_string()];
        plan.record_changed = true;
        plan.language_changed = true;
        assert!(record_line(&plan).is_some_and(|line| line.contains("2 件")));
        assert!(language_line(&plan).is_some_and(|line| line.contains(plan.language.code())));
    }
}
