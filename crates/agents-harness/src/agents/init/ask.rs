//! The questions of `init` about the files with no base (`o` overwrite, `m` merge, `s` skip), and the form in which it
//! asks.

use std::collections::BTreeMap;
use std::io::{BufRead, Write};

use super::view::{Mark, View};
use crate::agents::template;
use crate::msg;

/// Whether init asks about the files with no base, and in which form. `--dry` never asks (it says that it will);
/// a run that writes asks only when standard input is a terminal, so that nothing waits for an answer where an agent or CI
/// runs init (→ docs/decisions/template.md#init-は段階ごとに印をつけて出し基点の無い-seed-は端末でだけ聞く).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Asking {
    /// `--dry`: it will ask when run on a terminal.
    Dry,
    /// Standard input is a terminal: it asks after the plan.
    Terminal,
    /// Standard input is not a terminal: it does not ask, and skips the files.
    NotTerminal,
}

/// What the user answers for a file with no base: `o` (overwrite), `m` (merge) or `s` (skip; also an empty answer).
/// Returns None for an answer that is none of them.
fn parse_answer(answer: &str) -> Option<template::plan::Choice> {
    match answer.trim().to_lowercase().as_str() {
        "o" | "overwrite" | "上書き" => Some(template::plan::Choice::Overwrite),
        "m" | "merge" | "マージ" => Some(template::plan::Choice::Merge),
        "" | "s" | "skip" | "スキップ" => Some(template::plan::Choice::Skip),
        _ => None,
    }
}

/// Asks, for each file with no base, whether to overwrite, merge or skip, reading the answers from `input` (standard
/// input, when it is a terminal). An answer that is not understood is asked again. At the end of the input, the file being
/// asked about and the rest are skipped.
pub(super) fn ask_choices(
    view: &View,
    preview: &template::plan::Plan,
    input: &mut dyn BufRead,
) -> BTreeMap<String, template::plan::Choice> {
    let files: Vec<&str> = preview
        .files()
        .filter(|(_, action)| action.lacks_base())
        .map(|(rel, _)| rel.as_str())
        .collect();
    let mut choices = BTreeMap::new();
    if files.is_empty() {
        return choices;
    }
    let folder = template::place::seed_merge_rel();
    println!();
    println!(
        "{}",
        msg!(
            "init.ask_head",
            "基点の無いファイルの扱いを選ぶ（{count} 件。ファイルごとに答える）",
            count = files.len()
        )
    );
    for (index, rel) in files.iter().enumerate() {
        println!();
        view.item(
            Mark::Ask,
            &msg!(
                "init.ask_file",
                "{rel}（{number}/{count}）: 基点が無い。扱いを選ぶ",
                rel = rel,
                number = index + 1,
                count = files.len()
            ),
        );
        view.note(&msg!(
            "init.ask_overwrite",
            "o  上書き: 元のファイルを {rel}.orig に残して（.orig があれば日付を付けた名前）、同梱のバージョンにする",
            rel = rel
        ));
        view.note(&msg!(
            "init.ask_merge",
            "m  マージ: 元のファイルを {rel}.orig に残し、手元と同梱の両方にある行を基にしてマージする（衝突すれば手元は変えず、結果を {folder}/ に出力する）",
            rel = rel,
            folder = folder
        ));
        view.note(&msg!(
            "init.ask_skip",
            "s  スキップ: 手元は変えない。同梱のバージョンを {folder}/ に出力する",
            folder = folder
        ));
        loop {
            print!("{}", msg!("init.ask_prompt", "選ぶ [o/m/s]（何も入力しなければ s）: "));
            let _ = std::io::stdout().flush();
            let mut line = String::new();
            if !matches!(input.read_line(&mut line), Ok(count) if count > 0) {
                println!();
                println!(
                    "{}",
                    msg!(
                        "init.ask_eof",
                        "入力が終わったので、{rel} と残りはスキップする",
                        rel = rel
                    )
                );
                return choices;
            }
            if let Some(choice) = parse_answer(&line) {
                choices.insert((*rel).to_string(), choice);
                break;
            }
            println!(
                "{}",
                msg!("init.ask_again", "o・m・s のどれかを入力する（何も入力しなければ s）")
            );
        }
    }
    choices
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_answer_reads_the_three_choices() {
        // Passing examples: each choice by its letter, its English word and its Japanese word; an empty answer skips.
        for answer in ["o", "O\n", " overwrite ", "上書き"] {
            assert_eq!(
                parse_answer(answer),
                Some(template::plan::Choice::Overwrite),
                "{answer:?}"
            );
        }
        for answer in ["m", "M", "merge\n", "マージ"] {
            assert_eq!(parse_answer(answer), Some(template::plan::Choice::Merge), "{answer:?}");
        }
        for answer in ["", "\n", "s", "skip", "スキップ"] {
            assert_eq!(parse_answer(answer), Some(template::plan::Choice::Skip), "{answer:?}");
        }
        // Failing examples: an answer that is none of them is not read (the caller asks again).
        for answer in ["x", "yes", "mo", "1"] {
            assert_eq!(parse_answer(answer), None, "{answer:?}");
        }
    }
}
