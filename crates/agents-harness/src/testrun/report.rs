//! What libtest printed for one executable, and the lines the runner prints about it and about the whole run.

use std::collections::{BTreeMap, BTreeSet};

use super::pool::{End, Outcome};
use crate::msg;
use crate::not_run::Kind;

#[derive(Debug, Default, PartialEq, Eq, Clone, Copy)]
pub struct Counts {
    pub passed: u64,
    pub failed: u64,
    pub ignored: u64,
}

/// The numbers of the last `test result:` line, which is libtest's own (a test may print another from a process it started).
pub fn counts(output: &str) -> Counts {
    let Some(line) = output.lines().rev().find(|line| line.starts_with("test result: ")) else {
        return Counts::default();
    };
    let number = |word: &str| {
        line.split([';', '.'])
            .find_map(|part| part.trim().strip_suffix(word)?.split_whitespace().last()?.parse().ok())
            .unwrap_or(0)
    };
    Counts {
        passed: number("passed"),
        failed: number("failed"),
        ignored: number("ignored"),
    }
}

/// The names under the last `failures:` line, the list libtest ends a failed run with.
pub fn failed_names(output: &str) -> Vec<String> {
    let lines: Vec<&str> = output.lines().collect();
    let Some(at) = lines.iter().rposition(|line| *line == "failures:") else {
        return Vec::new();
    };
    lines[at + 1..]
        .iter()
        .map_while(|line| line.strip_prefix("    "))
        .map(str::to_string)
        .collect()
}

fn how(end: &End) -> String {
    match end {
        End::Code(code) => msg!("testrun.exit_code", "終了コード {code}", code = code),
        End::Signal(signal) => msg!("testrun.signal", "シグナル {signal} で終わった", signal = signal),
        End::NotStarted(why) => msg!("testrun.not_started", "起動できない: {why}", why = why),
    }
}

/// The line for one executable.
pub fn line(outcome: &Outcome) -> String {
    if outcome.passed() {
        msg!(
            "testrun.passed_line",
            "ok {name}: {passed} 件通過・{ignored} 件除外（{seconds} 秒）",
            name = outcome.name,
            passed = outcome.counts.passed,
            ignored = outcome.counts.ignored,
            seconds = format!("{:.1}", outcome.seconds)
        )
    } else {
        msg!(
            "testrun.failed_line",
            "✗ {name}（{how}・{seconds} 秒）",
            name = outcome.name,
            how = how(&outcome.end),
            seconds = format!("{:.1}", outcome.seconds)
        )
    }
}

/// One line for each missing tool and each case the machine cannot set up, with the number of tests in each executable.
/// None when every test ran. A line begins with `— `, the form that `check` shows for a stage that passed.
fn not_run(outcomes: &[Outcome]) -> Vec<String> {
    // (kind, thing) → executable → tests. A test that says the same thing twice counts once.
    let mut things: BTreeMap<(Kind, &str), BTreeMap<&str, BTreeSet<&str>>> = BTreeMap::new();
    for outcome in outcomes {
        for record in &outcome.not_run {
            things
                .entry((record.kind, record.thing.as_str()))
                .or_default()
                .entry(outcome.name.as_str())
                .or_default()
                .insert(record.test.as_str());
        }
    }
    things
        .into_iter()
        .map(|((kind, thing), executables)| {
            let count: usize = executables.values().map(BTreeSet::len).sum();
            let executables = executables
                .iter()
                .map(|(name, tests)| format!("{name} {}", tests.len()))
                .collect::<Vec<_>>()
                .join(&msg!("testrun.list_separator", "・"));
            let line = match kind {
                Kind::Tool => msg!(
                    "testrun.not_run_tool",
                    "{tool} が無いので実行していないテスト: {count} 件（{executables}）",
                    tool = thing,
                    count = count,
                    executables = executables
                ),
                Kind::Case => msg!(
                    "testrun.not_run_case",
                    "この環境では作れないので実行していないテスト（{why}）: {count} 件（{executables}）",
                    why = thing,
                    count = count,
                    executables = executables
                ),
            };
            format!("— {line}")
        })
        .collect()
}

/// The end of the run: what did not run, the totals, then every failed executable with the names of its failed tests. It comes last, because `check --harness` shows the start
/// and the end of a long output.
pub fn summary(outcomes: &[Outcome]) -> String {
    let total = |pick: fn(&Counts) -> u64| outcomes.iter().map(|outcome| pick(&outcome.counts)).sum::<u64>();
    let mut lines = not_run(outcomes);
    lines.push(msg!(
        "testrun.totals",
        "テストの実行ファイル {executables} 個: {passed} 件通過・{failed} 件失敗・{ignored} 件除外",
        executables = outcomes.len(),
        passed = total(|counts| counts.passed),
        failed = total(|counts| counts.failed),
        ignored = total(|counts| counts.ignored)
    ));
    for outcome in outcomes.iter().filter(|outcome| !outcome.passed()) {
        lines.push(msg!(
            "testrun.failed_name",
            "✗ {name}（{how}）",
            name = outcome.name,
            how = how(&outcome.end)
        ));
        lines.extend(outcome.failed_names.iter().map(|name| format!("    {name}")));
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::not_run::Record;

    const FAILED: &str = "running 3 tests\ntest result: ok. 9 passed; 0 failed; 0 ignored\ntest a ... FAILED\n\nfailures:\n\n---- a stdout ----\nboom\n\nfailures:\n    cases::a\n    cases::b\n\ntest result: FAILED. 1 passed; 2 failed; 3 ignored; 0 measured; 0 filtered out; finished in 0.1s\n";

    fn outcome(name: &str, records: &str) -> Outcome {
        Outcome {
            name: name.to_string(),
            end: End::Code(0),
            seconds: 0.0,
            counts: Counts::default(),
            failed_names: Vec::new(),
            not_run: records.lines().filter_map(Record::parse).collect(),
        }
    }

    #[test]
    fn what_did_not_run_is_one_line_per_thing_and_each_test_counts_once() {
        // Failing examples: nothing recorded, and a line that is no record.
        assert!(not_run(&[outcome("test a", ""), outcome("test b", "other\ttmux\tt\ntool\ttmux\n")]).is_empty());
        // Passing example: the same test twice counts once, the tools come before the cases, and the exit code is not
        // part of it (the executables passed).
        let lines = not_run(&[
            outcome(
                "test w",
                "case\tfixed\tc\ntool\ttmuxp\ta\ntool\ttmuxp\ta\ntool\ttmuxp\tb\n",
            ),
            outcome("test s", "tool\ttmuxp\ta\n"),
        ]);
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(lines[0].starts_with("— tmuxp "), "{lines:?}");
        assert!(lines[0].contains("3 件（test s 1・test w 2）"), "{lines:?}");
        assert!(
            lines[1].starts_with("— ") && lines[1].contains("fixed") && lines[1].contains("1 件（test w 1）"),
            "{lines:?}"
        );
    }

    #[test]
    fn the_last_result_line_and_the_last_failure_list_are_read() {
        assert_eq!(
            counts(FAILED),
            Counts {
                passed: 1,
                failed: 2,
                ignored: 3
            }
        );
        assert_eq!(failed_names(FAILED), ["cases::a", "cases::b"]);
        // Failing example: an executable that printed neither.
        assert_eq!(counts("Aborted\n"), Counts::default());
        assert!(failed_names("Aborted\n    indented\n").is_empty());
    }
}
