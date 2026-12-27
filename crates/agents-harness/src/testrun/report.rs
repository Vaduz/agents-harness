//! What libtest printed for one executable, and the lines the runner prints about it and about the whole run.

use super::pool::{End, Outcome};
use crate::msg;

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

/// The end of the run: the totals, then every failed executable with the names of its failed tests. It comes last, because `check --harness` shows the start
/// and the end of a long output.
pub fn summary(outcomes: &[Outcome]) -> String {
    let total = |pick: fn(&Counts) -> u64| outcomes.iter().map(|outcome| pick(&outcome.counts)).sum::<u64>();
    let mut lines = vec![msg!(
        "testrun.totals",
        "テストの実行ファイル {executables} 個: {passed} 件通過・{failed} 件失敗・{ignored} 件除外",
        executables = outcomes.len(),
        passed = total(|counts| counts.passed),
        failed = total(|counts| counts.failed),
        ignored = total(|counts| counts.ignored)
    )];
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

    const FAILED: &str = "running 3 tests\ntest result: ok. 9 passed; 0 failed; 0 ignored\ntest a ... FAILED\n\nfailures:\n\n---- a stdout ----\nboom\n\nfailures:\n    cases::a\n    cases::b\n\ntest result: FAILED. 1 passed; 2 failed; 3 ignored; 0 measured; 0 filtered out; finished in 0.1s\n";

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
