//! What the H items that start Claude Code share: the arguments of a launch and the launch itself.

use std::path::Path;

use crate::agents::doctor::h::host::{self, launch::Run};

/// The model of the launches: the smallest one, at the lowest effort.
const MODEL: &str = "haiku";

/// The most one launch may spend (dollars). Whether the flag stops anything under a subscription was not measured: it did not
/// refuse a launch (claude 2.1.303, the `claude.ai` login, 0.001 to 0.008 spent per launch).
const BUDGET: &str = "0.10";

/// The file in the temporary repository that the debug log of the host goes to.
const DEBUG_LOG: &str = ".claude-debug.log";

/// The arguments of a launch: non-interactive, stream-json, the smallest model, the tools given and only those, no session
/// kept, only the settings of the project, and the prompt after `--` (a variadic flag before it would otherwise take it). With
/// `suggestions`, the host is asked for prompt suggestions and writes its debug log to `debug`.
///
/// `--restricted` is not used: it ignores the settings files of the project, which is what is under test (measured with claude
/// 2.1.303: with it, the deny of `.env` did not apply and the value came back). Without it, a file outside the working
/// directory is not read either, because the mode of a headless run denies what would need approval.
pub fn args(tools: &str, prompt: &str, suggestions: Option<&Path>, allow: Option<&str>) -> Vec<String> {
    let mut args: Vec<String> = [
        "-p",
        "--output-format",
        "stream-json",
        "--verbose",
        "--model",
        MODEL,
        "--effort",
        "low",
        "--max-budget-usd",
        BUDGET,
        "--setting-sources",
        "project",
        "--no-session-persistence",
        "--tools",
        tools,
    ]
    .iter()
    .map(|arg| (*arg).to_string())
    .collect();
    if let Some(rule) = allow {
        args.extend(["--allowedTools".to_string(), rule.to_string()]);
    }
    if let Some(debug) = suggestions {
        args.extend(["--prompt-suggestions", "true", "--debug-file"].map(str::to_string));
        args.push(debug.display().to_string());
    }
    args.push("--".to_string());
    args.push(prompt.to_string());
    args
}

/// Launches Claude Code in the temporary repository `dir`. With `suggestions`, the debug log it wrote is read into the `Run` (the
/// log is in `dir`, so it goes with it).
pub fn launch(program: &str, tools: &str, prompt: &str, dir: &Path, suggestions: bool, allow: Option<&str>) -> Run {
    let debug = dir.join(DEBUG_LOG);
    let mut run = host::launch::launch(
        program,
        &args(tools, prompt, suggestions.then_some(debug.as_path()), allow),
        dir,
        &[],
    );
    if suggestions {
        run.log = std::fs::read_to_string(&debug).unwrap_or_default();
    }
    run
}

#[cfg(test)]
mod tests {
    use super::*;

    // The prompt is the last argument, after `--`; the tools are the ones given; `--restricted` is never there; the suggestion
    // flags come only when asked for.
    #[test]
    fn the_arguments_hold_the_tools_the_prompt_last_and_no_restricted() {
        let plain = args("Read", "do it", None, None);
        assert_eq!(plain[plain.len() - 2..], ["--", "do it"]);
        let tools = plain.iter().position(|arg| arg == "--tools").unwrap();
        assert_eq!(plain[tools + 1], "Read");
        assert!(
            !plain
                .iter()
                .any(|arg| arg == "--restricted" || arg == "--prompt-suggestions")
        );
        let asked = args("Bash", "run it", Some(Path::new("/tmp/d/log")), Some("Bash(ls)"));
        assert!(asked.windows(2).any(|pair| pair == ["--prompt-suggestions", "true"]));
        assert!(asked.windows(2).any(|pair| pair == ["--debug-file", "/tmp/d/log"]));
        assert!(asked.windows(2).any(|pair| pair == ["--allowedTools", "Bash(ls)"]));
        assert!(!plain.iter().any(|arg| arg == "--allowedTools"));
        assert_eq!(asked[asked.len() - 2..], ["--", "run it"]);
    }
}
