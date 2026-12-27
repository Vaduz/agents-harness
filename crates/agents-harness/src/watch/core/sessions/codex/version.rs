//! The version of the CLI a Codex process runs, as `codex --version` prints it. Pure: the printing is read elsewhere.

use crate::watch::core::tools::parse_tool_version;

/// The version in what `codex --version` prints (`codex-cli 0.166.0`): the first thing that looks like a version, read by the one rule of `parse_tool_version` (the tool version row reads it the same way). None when there is none.
///
/// This, not the head of the rollout, is what a Codex row's `version` is. The rollout's `session_meta` carries the version that **created** the thread and is not rewritten when the thread is resumed:
/// a thread resumed by a newer binary still reads as the old one there (measured with codex-cli 0.165.0 → 0.166.0, 2026-11-06: the rollout kept one `session_meta` with `cli_version` 0.165.0 after the
/// restart).
pub fn running_version(output: &str) -> Option<String> {
    parse_tool_version(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_session_reader_and_the_tool_row_read_a_version_output_the_same_way() {
        // Passing examples: today's form, a prerelease, and words after the version (the last one used to read `4)`). Failing examples: nothing printed, no version, a lone number.
        for (output, want) in [
            ("codex-cli 0.174.0\n", Some("0.174.0")),
            ("codex-cli 0.156.0-alpha.7", Some("0.156.0-alpha.7")),
            ("codex-cli 0.166.0 (build 4)", Some("0.166.0")),
            ("codex-cli v0.166.0", Some("0.166.0")),
            ("", None),
            ("error: cannot execute", None),
            ("7", None),
        ] {
            assert_eq!(running_version(output).as_deref(), want, "{output:?}");
            assert_eq!(running_version(output), parse_tool_version(output), "{output:?}");
        }
    }

    #[test]
    fn the_version_a_codex_process_runs_is_read_from_what_it_prints() {
        assert_eq!(running_version("codex-cli 0.166.0\n").as_deref(), Some("0.166.0"));
        assert_eq!(
            running_version("codex-cli 0.156.0-alpha.7").as_deref(),
            Some("0.156.0-alpha.7")
        );
        // Failing examples: nothing printed, and no version in what was printed.
        assert_eq!(running_version(""), None);
        assert_eq!(running_version("error: cannot execute"), None);
    }
}
