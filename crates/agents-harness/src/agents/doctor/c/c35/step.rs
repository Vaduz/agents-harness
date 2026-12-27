//! Finding the step of `[git.pre_commit] steps` that runs `size` and stops.

use crate::config::value::Value;

/// The step to add, as the template's `docs/harness/overview.md` writes it for a derived repository.
pub(super) const STEP_TO_ADD: &str =
    "{ id = \"size\", cmd = \".agents/harness/bin/bootstrap size\", lane = \"heavy\" }";

/// The commands of the steps that are table rows (`cmd`); a row without a text `cmd` has none.
fn commands(steps: &[Value]) -> Vec<String> {
    steps
        .iter()
        .filter_map(|step| match step {
            Value::Table(pairs) => pairs
                .iter()
                .find(|(key, _)| key == "cmd")
                .and_then(|(_, cmd)| match cmd {
                    Value::Str(text) => Some(text.clone()),
                    _ => None,
                }),
            _ => None,
        })
        .collect()
}

/// Whether `command` runs the `size` subcommand of the harness and stops: a word `size` right after a word whose last path
/// component is `bootstrap` or `harness`, and no `--no-gate` (which lists and exits 0, so it stops nothing). The command is split
/// like a shell splits words, so `[ ! -f Cargo.toml ] || .agents/harness/bin/bootstrap size` counts.
fn runs_size(command: &str) -> bool {
    let Ok(words) = crate::pyshlex::split_plain(command) else {
        return false;
    };
    if words.iter().any(|word| word == "--no-gate") {
        return false;
    }
    words.windows(2).any(|pair| {
        let name = pair[0].rsplit('/').next().unwrap_or(&pair[0]);
        pair[1] == "size" && (name == "bootstrap" || name == "harness")
    })
}

/// Whether one of `steps` runs `size` and stops.
pub(super) fn has_size_step(steps: &[Value]) -> bool {
    commands(steps).iter().any(|command| runs_size(command))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(cmd: &str) -> Value {
        Value::Table(vec![
            ("id".to_string(), Value::Str("x".to_string())),
            ("cmd".to_string(), Value::Str(cmd.to_string())),
        ])
    }

    /// Passing example: the bootstrap path or the bare name followed by `size`, also behind a guard of the shell. Failing example:
    /// `size` as an argument of something else, a name that only ends like the executable, and `--no-gate`.
    #[test]
    fn a_step_runs_size_when_the_harness_is_followed_by_size() {
        for cmd in [
            ".agents/harness/bin/bootstrap size",
            "harness size",
            "[ ! -f Cargo.toml ] || '/x y/harness' size --findings f.json",
            "target/debug/harness size",
        ] {
            assert!(runs_size(cmd), "{cmd}");
        }
        for cmd in [
            "du size",
            "bootstrap sizes",
            "my-harness size",
            "harness size --no-gate",
            "harness coverage size",
            "echo 'unclosed",
            "",
        ] {
            assert!(!runs_size(cmd), "{cmd}");
        }
    }

    /// Passing example: one row that runs it among others. Failing example: no step, a step with no `cmd`, and a row that is
    /// not a table.
    #[test]
    fn size_is_found_among_the_steps() {
        assert!(has_size_step(&[row("bun run lint"), row("harness size")]));
        assert!(!has_size_step(&[]));
        assert!(!has_size_step(&[row("bun run lint")]));
        let no_cmd = Value::Table(vec![("id".to_string(), Value::Str("size".to_string()))]);
        assert!(!has_size_step(&[no_cmd, Value::Str("harness size".to_string())]));
    }
}
