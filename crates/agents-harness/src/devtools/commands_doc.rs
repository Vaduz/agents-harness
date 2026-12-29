//! `commands-doc`: checks that `docs/commands.md#コマンドリファレンス`, the command reference that people read as a list, and its
//! English version `docs/en/commands.md#command-reference` are the `-h` output of `harness` and of the subcommands in the table, and with
//! `--write` writes them from `-h`. The source of truth of a subcommand's description is `-h`; a document is a generated copy (→
//! docs/decisions/docs-checks.md#人が一覧で読むコマンドリファレンスは--h-から生成し食い違いは-commands-doc-が止める).
//!
//! A whole file is generated, the head included: the head is a constant of this file (`HEAD`, `HEAD_EN`), so the file is
//! compared as a whole and no hand-written part can drift. `## harness` holds the output of `harness -h`; then each group of
//! the `--help` table (in the order of `Group::ALL`, named in the document's language as in `-h`) is a second-level heading
//! `## <group>`, and each of its subcommands (in the order of the table) a third-level heading `### <name>` with the `-h` output
//! in a fenced code block. The English document has no developer group. The subcommand headings are third-level so that the
//! table of contents of `AGENTS.md` (which covers headings down to the second level) lists the groups but not every
//! subcommand (→ docs/decisions/docs-checks.md#下位コマンドは意味ごとのグループに分けて--h-と-commandsmd-に見せる). The output is
//! taken by starting this executable with `-h` and `AGENTS_HARNESS_LANG` set to the document's language. Trailing spaces and
//! trailing blank lines of the output are dropped.

use std::path::Path;

use crate::cli::Group;
use crate::data::PACKAGE_PREFIX;
use crate::i18n::{Lang, refs, sections};
use crate::msg;

use super::first_difference::first_difference;
use super::help_output::{help_exe, help_outputs, output_lines};

/// The description for `commands-doc -h`.
pub fn description() -> String {
    msg!(
        "commands_doc.help",
        "人が一覧で読むコマンドリファレンス docs/commands.md と、その英語版 docs/en/commands.md が `-h` の出力と一致するかを見る。

    commands-doc           一致を見る（食い違いが在れば exit 1）
    commands-doc --write   文書を `-h` の出力から書き直す

下位コマンドの説明の正本は `-h` の出力（各下位コマンドの description()）で、2 つの文書はその写しを `harness -h` と
表の下位コマンドの順に並べた生成物。冒頭も含めて手では直さず、説明を直すときは `-h` の説明を直してから --write で生成し直す。
出力は、この実行ファイルを `-h` で、AGENTS_HARNESS_LANG に文書の言語を入れて起動して取る。英語版は開発用の下位コマンドの節を
持たず（開発用の下位コマンドの説明は日本語だけ）、届ける文書を指す参照は英語の訳を指す形にする。行末の空白と末尾の空行は比べない。
見るのは、文書が生成し直した文と一字も違わないこと。食い違いは、最初に違う行と、その行が属する節の名前を出す。
ハーネスのリポジトリでだけ回る（入口の開発用の下位コマンド）。"
    )
}

const USAGE: &str = "使い方: commands-doc [--write]";
/// The documents, in the language of their `-h` outputs.
const DOCUMENTS: [(Lang, &str); 2] = [(Lang::Ja, "docs/commands.md"), (Lang::En, "docs/en/commands.md")];
/// The head of the document: the only prose of it. It says what the document is and how it is made, without a number or a
/// version, so that it does not change when the table does.
const HEAD: &str = "# コマンドリファレンス

[English](en/commands.md#command-reference)

harness の下位コマンドの一覧と、それぞれの `-h` の出力。下位コマンドは意味ごとのグループに分け、グループの名前と並びは `harness -h` と同じ。下位コマンドの説明の正本は `harness <下位コマンド> -h` の出力で、この文書はその写し。

この文書は `harness commands-doc --write` が `-h` の出力から生成する（ハーネスのリポジトリでだけ回る）。手では直さない。説明を直すときは `-h` の説明を直して生成し直す。`-h` との食い違いは、`check --harness` の docs の lane の `commands-doc` が止める。
";

/// The head of the English document.
const HEAD_EN: &str = "# Command reference

[日本語](../commands.md#コマンドリファレンス)

The list of the harness subcommands with the `-h` output of each. The subcommands are grouped by meaning; the names and the order of the groups are those of `harness -h`. The source of truth of a subcommand's description is the output of `harness <subcommand> -h`, and this document is a copy of it, except that references to the delivered documents point at their English translations. The subcommands for developing the harness are left out; they are in the Japanese document.

This document is generated from the `-h` output by `harness commands-doc --write` (it runs only in the harness repository). Do not edit it by hand: to change a description, change the `-h` text and generate the document again. `commands-doc` in the docs lane of `check --harness` stops a mismatch with `-h`.
";

/// One heading of the document: its depth, its title, and the arguments that print the `-h` output under it (None for a group heading,
/// which has no output of its own).
#[derive(Clone, Debug, PartialEq, Eq)]
struct Section {
    level: usize,
    title: String,
    args: Option<Vec<&'static str>>,
}

/// The headings in order: `harness -h` first, then each group (in the order of `Group::ALL`) and its subcommands in the order of the table.
fn sections(lang: Lang) -> Vec<Section> {
    let mut found = vec![Section {
        level: 2,
        title: "harness".to_string(),
        args: Some(vec!["-h"]),
    }];
    // The English document leaves out the developer subcommands: their `-h` is in Japanese only.
    for group in Group::ALL
        .into_iter()
        .filter(|group| lang == Lang::Ja || *group != Group::Develop)
    {
        found.push(Section {
            level: 2,
            title: group.name_in(lang),
            args: None,
        });
        found.extend(group.members().map(|command| Section {
            level: 3,
            title: command.name.to_string(),
            args: Some(vec![command.name, "-h"]),
        }));
    }
    found
}

/// The fence that holds `body` in a code block: three backticks, or one more than the longest run of backticks in it.
fn fence_for(body: &[String]) -> String {
    let longest = body
        .iter()
        .map(|line| {
            let mut run = 0;
            let mut best = 0;
            for ch in line.chars() {
                run = if ch == '`' { run + 1 } else { 0 };
                best = best.max(run);
            }
            best
        })
        .max()
        .unwrap_or(0);
    "`".repeat(longest.max(2) + 1)
}

/// The `-h` output of the English document with its references to delivered documents pointing at the translations. `-h`
/// writes a reference in the configured language of the clone, which is Japanese in the harness repository, whatever the
/// display language is (→ docs/decisions/i18n.md#人向けの文書は日本語を原文にし英語の訳を対にする).
fn english_references(output: &str) -> String {
    let mut rows: Vec<&sections::Section> = sections::bundled(Lang::En).iter().collect();
    // The longer slug first, so that a slug which starts another one does not replace a part of it.
    rows.sort_by_key(|row| std::cmp::Reverse(row.ja.len()));
    rows.iter().fold(output.to_string(), |text, row| {
        let japanese = format!("{PACKAGE_PREFIX}{}#{}", row.file, row.ja);
        if !text.contains(&japanese) {
            return text;
        }
        text.replace(&japanese, &refs::render(&japanese, Lang::En, true))
    })
}

/// The text of the whole document from the headings and the `-h` outputs (in order; the output is empty for a group heading).
fn render(lang: Lang, outputs: &[(Section, String)]) -> String {
    let mut text = match lang {
        Lang::Ja => HEAD,
        Lang::En => HEAD_EN,
    }
    .to_string();
    for (section, output) in outputs {
        text.push('\n');
        text.push_str(&"#".repeat(section.level));
        text.push(' ');
        text.push_str(&section.title);
        text.push('\n');
        if section.args.is_none() {
            continue;
        }
        let body = output_lines(output);
        let fence = fence_for(&body);
        text.push('\n');
        text.push_str(&fence);
        text.push_str("text\n");
        for line in &body {
            text.push_str(line);
            text.push('\n');
        }
        text.push_str(&fence);
        text.push('\n');
    }
    text
}

/// Where the first difference between the expected and the actual text is, as text: the line, the section it belongs to, and
/// both lines. None when they are equal.
fn difference_in_document(expected: &str, actual: &str) -> Option<String> {
    let want: Vec<&str> = expected.lines().collect();
    let got: Vec<&str> = actual.lines().collect();
    let found = first_difference(&want, &got)?;
    let at = found.at;
    let section = want[..(at + 1).min(want.len())]
        .iter()
        .rev()
        .find_map(|line| line.strip_prefix("### ").or_else(|| line.strip_prefix("## ")))
        .map_or("冒頭".to_string(), |name| format!("{name} の節"));
    Some(format!(
        "{n} 行目（{section}）で違う（期待 {expected_total} 行・実際 {actual_total} 行）\n{shown}",
        n = at + 1,
        expected_total = want.len(),
        actual_total = got.len(),
        shown = found.shown,
    ))
}

/// The problem of the document against the `-h` outputs, as text. None when the document is exactly what is generated.
fn judge(lang: Lang, output: &str, actual: Option<&str>, outputs: &[(Section, String)]) -> Option<String> {
    let Some(actual) = actual else {
        return Some(format!("{output}: 文書が無い"));
    };
    difference_in_document(&render(lang, outputs), actual)
        .map(|difference| format!("{output}: -h の出力と違う: {difference}"))
}

/// The `-h` output of every section of the document in `lang`, by starting this executable.
fn collect_outputs(root: &Path, lang: Lang) -> Result<Vec<(Section, String)>, String> {
    let exe = help_exe()?;
    let sections = sections(lang);
    let jobs: Vec<(&[&str], Lang)> = sections
        .iter()
        .filter_map(|section| section.args.as_deref().map(|args| (args, lang)))
        .collect();
    let mut fetched = help_outputs(&exe, root, &jobs)?.into_iter();
    Ok(sections
        .into_iter()
        .map(|section| {
            let output = if section.args.is_some() {
                let output = fetched.next().unwrap_or_default();
                if lang == Lang::En {
                    english_references(&output)
                } else {
                    output
                }
            } else {
                String::new()
            };
            (section, output)
        })
        .collect())
}

/// The number of sections that hold a `-h` output (the group headings do not).
fn counted(outputs: &[(Section, String)]) -> usize {
    outputs.iter().filter(|(section, _)| section.args.is_some()).count()
}

pub fn main(args: &[String]) -> i32 {
    let (write, root) = match super::harness_entry(args, super::parse_write, USAGE) {
        Ok(entry) => entry,
        Err(code) => return code,
    };
    let mut failed = false;
    for (lang, output) in DOCUMENTS {
        let outputs = match collect_outputs(root, lang) {
            Ok(outputs) => outputs,
            Err(why) => {
                eprintln!("commands-doc: {why}");
                return 1;
            }
        };
        failed |= !if write {
            rewrite(root, lang, output, &outputs)
        } else {
            verify(root, lang, output, &outputs)
        };
    }
    if failed && !write {
        eprintln!("直すには: commands-doc --write（文書を -h の出力から書き直す）");
    }
    i32::from(failed)
}

/// Writes one document. False when it could not.
fn rewrite(root: &Path, lang: Lang, output: &str, outputs: &[(Section, String)]) -> bool {
    let path = root.join(output);
    let text = render(lang, outputs);
    if std::fs::read_to_string(&path).is_ok_and(|current| current == text) {
        println!(
            "{output}: 書き直す所は無い（{} 節とも -h の出力と一致）",
            counted(outputs)
        );
    } else if let Err(why) = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&path, text))
    {
        eprintln!("commands-doc: {output} に書けない: {why}");
        return false;
    } else {
        println!("{output}: -h の出力から書き直した（{} 節）", counted(outputs));
    }
    true
}

/// Compares one document with the `-h` outputs. False when they differ.
fn verify(root: &Path, lang: Lang, output: &str, outputs: &[(Section, String)]) -> bool {
    let actual = std::fs::read_to_string(root.join(output)).ok();
    match judge(lang, output, actual.as_deref(), outputs) {
        None => {
            println!("{output}: {} 節が -h の出力と一致", counted(outputs));
            true
        }
        Some(problem) => {
            eprintln!("{problem}");
            false
        }
    }
}

/// The decision table of the generation and the comparison (the cases that start the subcommand are in
/// tests/commands_doc.rs).
#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::COMMANDS;

    fn section(level: usize, title: &str, args: Option<Vec<&'static str>>) -> Section {
        Section {
            level,
            title: title.to_string(),
            args,
        }
    }

    // Passing example: a reference to a delivered document moves to the translation and its heading. Failing example of the
    // rule: a document that is not delivered has no translation, so its reference stays.
    #[test]
    fn references_to_delivered_documents_point_at_the_translations_in_english() {
        let got = english_references(
            "(→ src/agents_harness/docs/multi-agent.md#起動の形). (→ docs/watch-design.md#範囲と構成).",
        );
        assert!(
            got.starts_with("(→ src/agents_harness/locales/en/docs/multi-agent.md#"),
            "{got}"
        );
        assert!(!got.contains("起動の形"), "{got}");
        assert!(got.ends_with("(→ docs/watch-design.md#範囲と構成)."), "{got}");
    }

    fn outputs() -> Vec<(Section, String)> {
        vec![
            (
                section(2, "harness", Some(vec!["-h"])),
                "使い方: harness <下位コマンド>\n\n下位コマンド:\n  g:\n    a   説明 a\n".to_string(),
            ),
            (section(2, "g", None), String::new()),
            (
                section(3, "a", Some(vec!["a", "-h"])),
                "a — 説明 a\n\n    harness a [x]   \n\n\n".to_string(),
            ),
        ]
    }

    /// Passing example: the generated text. The head comes first, `harness` and the group are second-level headings, the group has no
    /// block of its own, each subcommand is a third-level heading and a fenced block, an empty line stays empty, and trailing
    /// spaces and trailing blank lines of the output are dropped.
    #[test]
    fn the_rendered_text_has_the_head_and_one_block_per_section() {
        let text = render(Lang::Ja, &outputs());
        assert!(text.starts_with(HEAD), "{text}");
        assert!(
            text.ends_with("\n## g\n\n### a\n\n```text\na — 説明 a\n\n    harness a [x]\n```\n"),
            "{text}"
        );
        assert!(text.contains("\n## harness\n\n```text\n使い方: harness"), "{text}");
        assert_eq!(text.matches("\n## ").count(), 2, "{text}");
        assert_eq!(text.matches("\n### ").count(), 1, "{text}");
        assert_eq!(text.matches("```").count(), 4, "{text}");
        assert_eq!(counted(&outputs()), 2);
        assert_eq!(judge(Lang::Ja, "d", Some(&text), &outputs()), None);
    }

    /// Failing examples: one character of a body changed, a line missing, the head changed by hand, a section missing, and a
    /// document that is not there. Each names the section the first different line belongs to. Passing example: the
    /// regenerated text passes, and so does a rewrite of it (stable).
    #[test]
    fn a_changed_document_fails_with_the_first_difference() {
        let text = render(Lang::Ja, &outputs());
        let cases = [
            (
                "change 1 character of the body",
                text.replacen("説明 a\n\n", "説明 b\n\n", 1),
                "a の節",
                "説明 b",
            ),
            (
                "a line is missing",
                text.replacen("    harness a [x]\n", "", 1),
                "a の節",
                "harness a [x]",
            ),
            (
                "rewrite the opening",
                text.replacen("# コマンドリファレンス", "# リファレンス", 1),
                "冒頭",
                "# リファレンス",
            ),
            (
                "a section is missing",
                text.replacen("\n### a\n", "\n", 1),
                "a の節",
                "### a",
            ),
            (
                "a group heading differs from the group name in -h",
                text.replacen("\n## g\n", "\n## x\n", 1),
                "g の節",
                "## x",
            ),
            (
                "a subcommand is under another group",
                text.replacen("\n## g\n\n### a\n", "\n### a\n\n## g\n", 1),
                "g の節",
                "### a",
            ),
            (
                "the depth of a group heading differs",
                text.replacen("\n## g\n", "\n### g\n", 1),
                "g の節",
                "### g",
            ),
        ];
        for (label, edited, section, shown) in cases {
            let problem =
                judge(Lang::Ja, "d", Some(&edited), &outputs()).unwrap_or_else(|| panic!("{label}: does not fail"));
            assert!(problem.contains(section), "{label}: {problem}");
            assert!(problem.contains(shown), "{label}: {problem}");
        }
        let problem = judge(Lang::Ja, "d", None, &outputs()).unwrap();
        assert!(problem.contains("文書が無い"), "{problem}");
        assert_eq!(
            judge(Lang::Ja, "d", Some(&render(Lang::Ja, &outputs())), &outputs()),
            None
        );
    }

    /// Passing example: an output that holds a run of backticks gets a longer fence, and one that does not gets three.
    #[test]
    fn the_fence_is_longer_than_any_run_of_backticks_in_the_body() {
        let plain = vec!["a `b` c".to_string()];
        assert_eq!(fence_for(&plain), "```");
        let fenced = vec!["```sh".to_string(), "x".to_string(), "```".to_string()];
        assert_eq!(fence_for(&fenced), "````");
        assert_eq!(fence_for(&[]), "```");
    }

    /// The sections are `harness`, then each group in the order of `Group::ALL` followed by its subcommands, and every subcommand of the table
    /// appears once, under its own group. Failing example: a subcommand under another group's heading is not what `sections()` gives.
    #[test]
    fn the_sections_follow_the_groups_and_the_table() {
        let found = sections(Lang::Ja);
        assert_eq!(found[0], section(2, "harness", Some(vec!["-h"])));
        let mut seen: Vec<&str> = Vec::new();
        let mut group: Option<Group> = None;
        let mut titles: Vec<String> = Vec::new();
        for entry in &found[1..] {
            if entry.level == 2 {
                assert!(entry.args.is_none(), "{entry:?}");
                let next = Group::ALL
                    .into_iter()
                    .find(|candidate| candidate.name_in(Lang::Ja) == entry.title)
                    .unwrap_or_else(|| panic!("heading that is not in the groups: {entry:?}"));
                titles.push(entry.title.clone());
                group = Some(next);
            } else {
                let command = COMMANDS
                    .iter()
                    .find(|command| command.name == entry.title)
                    .unwrap_or_else(|| panic!("section that is not in the table: {entry:?}"));
                assert_eq!(entry.level, 3, "{entry:?}");
                assert_eq!(Some(command.group), group, "{}: under another group", command.name);
                assert_eq!(entry.args, Some(vec![command.name, "-h"]));
                seen.push(command.name);
            }
        }
        let expected: Vec<String> = Group::ALL.iter().map(|group| group.name_in(Lang::Ja)).collect();
        assert_eq!(titles, expected);
        let mut unique = seen.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), seen.len(), "duplicate section names");
        let mut table: Vec<&str> = COMMANDS.iter().map(|command| command.name).collect();
        table.sort_unstable();
        assert_eq!(unique, table, "the sections differ from the subcommands in the table");
    }

    /// The group names of the document are the ones `harness -h` prints (Japanese), in the same order, and every subcommand row is under the
    /// group of its section. Failing example: a heading that is not a group line of the output.
    #[test]
    fn the_group_headings_are_the_group_lines_of_the_output() {
        let usage = crate::cli::usage();
        let lines: Vec<&str> = usage.lines().collect();
        let mut current: Option<String> = None;
        let mut rows: Vec<(String, String)> = Vec::new();
        let mut headings: Vec<String> = Vec::new();
        for line in &lines {
            if let Some(name) = line.strip_prefix("  ").and_then(|rest| rest.strip_suffix(':')) {
                if !name.starts_with(' ') && name != "下位コマンド" {
                    headings.push(name.to_string());
                    current = Some(name.to_string());
                }
            } else if let (Some(group), Some(rest)) = (&current, line.strip_prefix("    ")) {
                rows.push((group.clone(), rest.split_whitespace().next().unwrap().to_string()));
            }
        }
        let doc_headings: Vec<String> = sections(Lang::Ja)
            .into_iter()
            .filter(|entry| entry.args.is_none())
            .map(|entry| entry.title)
            .collect();
        assert_eq!(headings, doc_headings);
        for entry in COMMANDS {
            let under: Vec<&String> = rows
                .iter()
                .filter(|(_, name)| name == entry.name)
                .map(|(group, _)| group)
                .collect();
            assert_eq!(under, vec![&entry.group.name_in(Lang::Ja)], "{}", entry.name);
        }
        assert_eq!(rows.len(), COMMANDS.len());
    }
}
