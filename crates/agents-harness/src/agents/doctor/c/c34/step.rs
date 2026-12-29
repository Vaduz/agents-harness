//! Whether the steps of `[git.pre_commit] steps` run `coverage` as the test run without `--always`, which skips the tests
//! of a commit that adds no line and of a clean tree (→ docs/decisions/languages.md#steps-の例の-coverage-は---always-を付けテストの実行を兼ねる).
//!
//! The rule is kept small on purpose. A step runs the coverage when it has `bootstrap` or `harness` (by the last component
//! of the path) followed by `coverage`, without `--lcov` (that one only judges a given report). Another step plainly runs
//! the tests when it has `cargo test` or `cargo nextest` as adjacent words, without `--no-run`. Anything else (`make test`,
//! a script) is not recognized, so the sentence of the note says that nothing is to be done in that case.

use crate::config::value::Value;

use super::super::pre_commit::step_commands;

/// Whether `words` holds `name` followed by one of `next`.
fn follows(words: &[String], name: &[&str], next: &[&str]) -> bool {
    words.windows(2).any(|pair| {
        let program = pair[0].rsplit('/').next().unwrap_or(&pair[0]);
        name.contains(&program) && next.contains(&pair[1].as_str())
    })
}

fn has_word(words: &[String], word: &str) -> bool {
    words.iter().any(|one| one == word)
}

/// Whether some step runs `coverage`, none of them with `--always`, and no step plainly runs the tests.
pub(super) fn lacks_always(steps: &[Value]) -> bool {
    let commands: Vec<Vec<String>> = step_commands(steps)
        .iter()
        .filter_map(|command| crate::pyshlex::split_plain(command).ok())
        .collect();
    let coverage: Vec<&Vec<String>> = commands
        .iter()
        .filter(|words| follows(words, &["bootstrap", "harness"], &["coverage"]) && !has_word(words, "--lcov"))
        .collect();
    !coverage.is_empty()
        && !coverage.iter().any(|words| has_word(words, "--always"))
        && !commands
            .iter()
            .any(|words| follows(words, &["cargo"], &["test", "nextest"]) && !has_word(words, "--no-run"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps(commands: &[&str]) -> Vec<Value> {
        commands
            .iter()
            .map(|cmd| {
                Value::Table(vec![
                    ("id".to_string(), Value::Str("x".to_string())),
                    ("cmd".to_string(), Value::Str((*cmd).to_string())),
                ])
            })
            .collect()
    }

    #[test]
    fn a_coverage_step_without_always_is_told_unless_another_step_runs_the_tests() {
        const BARE: &str = ".agents/harness/bin/bootstrap coverage";
        for told in [
            &[BARE][..],
            &["harness coverage --strict", "bun test"],
            &[BARE, "cargo test --no-run"],
            &[BARE, "cargo clippy"],
        ] {
            assert!(lacks_always(&steps(told)), "{told:?}");
        }
        for quiet in [
            &[".agents/harness/bin/bootstrap coverage --always"][..],
            &[BARE, "harness coverage --always"],
            &[BARE, "cargo test"],
            &[BARE, "[ ! -f Cargo.toml ] || mise exec -- cargo nextest run"],
            &["bootstrap coverage && cargo test"],
            &["harness coverage --lcov out.info"],
            &[".agents/harness/bin/bootstrap size", "du coverage"],
            &[],
        ] {
            assert!(!lacks_always(&steps(quiet)), "{quiet:?}");
        }
    }
}
