//! What `harness coverage` says about a language: the notices, the verdict, the lines the tests do not run, and a report that
//! cannot be read.

use std::collections::BTreeMap;

use super::judge;
use crate::languages::{self, coverage::Coverage};
use crate::msg;

/// How many uncovered lines are listed.
const LISTED: usize = 20;

pub(super) fn report_unreadable(spec: &Coverage, path: &str) -> i32 {
    println!(
        "✗ {}",
        msg!(
            "coverage.report_unreadable",
            "{language}: レポートを読めない: {path}",
            language = spec.name,
            path = path
        )
    );
    1
}

pub(super) fn print_notes(spec: &Coverage, skipped: &[String], unclosed: &[(String, u32)]) {
    if !skipped.is_empty() {
        println!(
            "— {}",
            msg!(
                "coverage.unstaged",
                "{language}: index と作業ツリーが違う {count} 件のファイルは、行番号が合わないので判定から外した: {files}",
                language = spec.name,
                count = skipped.len(),
                files = skipped.join(&msg!("coverage.list_separator", "・"))
            )
        );
    }
    if !unclosed.is_empty() {
        let places: Vec<String> = unclosed.iter().map(|(file, line)| format!("{file}:{line}")).collect();
        println!(
            "— {}",
            msg!(
                "coverage.unclosed",
                "{language}: #[cfg(test)] の項目の終わりが見つからず、除かなかった: {places}",
                language = spec.name,
                places = places.join(&msg!("coverage.list_separator", "・"))
            )
        );
    }
}

pub(super) fn print_verdict(spec: &Coverage, verdict: &judge::Verdict, decision: &judge::Decision) {
    let total = judge::percent(verdict.total_covered, verdict.total);
    let share = judge::percent(verdict.covered, verdict.changed);
    match decision {
        judge::Decision::Pass => println!(
            "✓ {}",
            msg!(
                "coverage.pass",
                "{language}: 変えた行 {covered}/{changed}（{share}%）。下限 {min}%・全体 {total}%（参考）",
                language = spec.name,
                covered = verdict.covered,
                changed = verdict.changed,
                share = share,
                min = languages::coverage::min_changed(),
                total = total
            )
        ),
        judge::Decision::NotJudged => println!(
            "· {}",
            msg!(
                "coverage.not_judged",
                "{language}: 数えられる変えた行が {changed} 行（下限 {min_lines} 行）なので判定しない。通った {covered}・全体 {total}%（参考）",
                language = spec.name,
                changed = verdict.changed,
                min_lines = languages::coverage::min_lines(),
                covered = verdict.covered,
                total = total
            )
        ),
        judge::Decision::Stop => {
            println!(
                "✗ {}",
                msg!(
                    "coverage.stop",
                    "{language}: 変えた行 {covered}/{changed}（{share}%）が下限 {min}% に満たない。全体 {total}%（参考）",
                    language = spec.name,
                    covered = verdict.covered,
                    changed = verdict.changed,
                    share = share,
                    min = languages::coverage::min_changed(),
                    total = total
                )
            );
            print_uncovered(&verdict.uncovered);
        }
    }
}

fn print_uncovered(uncovered: &[(String, u32)]) {
    println!("{}", msg!("coverage.uncovered_head", "テストが通っていない行:"));
    let mut by_file: BTreeMap<&str, Vec<u32>> = BTreeMap::new();
    for (file, line) in uncovered.iter().take(LISTED) {
        by_file.entry(file).or_default().push(*line);
    }
    for (file, lines) in by_file {
        let numbers: Vec<String> = lines.iter().map(u32::to_string).collect();
        println!("  {file}: {}", numbers.join(", "));
    }
    if uncovered.len() > LISTED {
        println!(
            "  {}",
            msg!("coverage.more", "ほか {count} 行", count = uncovered.len() - LISTED)
        );
    }
    println!(
        "{}",
        msg!(
            "coverage.fix",
            "直し方: これらの行を通すテストを足す。足しても通らないときの見方は {ref:src/agents_harness/docs/languages.md#テストのカバレッジ} にある。"
        )
    );
}
