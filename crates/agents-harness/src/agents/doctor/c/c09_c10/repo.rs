//! The temporary repository that C09 and C10 launch the hooks in, and the reading of the calls that the recording tool wrote.

use std::path::{Path, PathBuf};

use crate::agents::doctor::c::launch::{HookSpot, hook_call};
use crate::agents::doctor::common::spawn::{own_command, run_with};

/// A recording tool that, in place of formatting and checking, only appends its arguments joined by tabs to calls.log.
/// It is written with sh builtins only so that it works even when no tools are on PATH.
const RECORDER: &str = "#!/bin/sh\nline=\"\"\nfirst=1\nfor arg in \"$@\"; do\n  if [ \"$first\" = 1 ]; then line=$arg; first=0; else line=\"$line\t$arg\"; fi\ndone\nprintf '%s\\n' \"$line\" >> \"${0%/*}/calls.log\"\n";

/// The settings of the temporary repository (the recording tool is launched with sh).
fn fixture_config(recorder: &Path) -> String {
    let recorder = recorder.display();
    format!(
        "[advisory]\nledger_dir = \"log/agent\"\nnoise_prefixes = []\ndoc_hint = \"\"\n\n[advisory.format]\ncommand = [\"/bin/sh\", \"{recorder}\", \"format\"]\nextensions = [\".txt\"]\nignore_path = \"\"\n\n[advisory.lint]\ncommand = [\"/bin/sh\", \"{recorder}\", \"lint\"]\nextensions = [\".txt\"]\nmax_files = 20\n"
    )
}

/// The temporary repository: its path, the environment variables passed to the hook, and whether a git command timed out.
pub(super) struct Fixture {
    pub(super) repo: PathBuf,
    pub(super) env: Vec<(&'static str, String)>,
    pub(super) git_timed_out: bool,
}

/// Creates a temporary repository and places the settings for recording.
pub(super) fn build_fixture(base: &Path) -> Fixture {
    let repo = base.join("repo");
    let _ = std::fs::create_dir_all(repo.join(".agents/hooks"));
    let timed_out = std::cell::Cell::new(false);
    let git = |args: &[&str]| {
        let mut argv = vec!["git"];
        argv.extend_from_slice(args);
        if run_with(&argv, &repo, None, &[], true).timed_out {
            timed_out.set(true);
        }
    };
    git(&["init", "-q", "."]);
    git(&["config", "user.email", "doctor@example.invalid"]);
    git(&["config", "user.name", "doctor"]);
    let _ = std::fs::write(repo.join(".gitignore"), "log/\n");
    let recorder = repo.join(".agents/hooks/recorder.sh");
    let _ = std::fs::write(&recorder, RECORDER);
    let _ = std::fs::create_dir_all(repo.join(".config"));
    let _ = std::fs::write(repo.join(".config/agent-harness.toml"), fixture_config(&recorder));
    for name in ["a.txt", "b.txt"] {
        let _ = std::fs::write(repo.join(name), "x\n");
    }
    git(&["add", "--", "a.txt", "b.txt", ".gitignore"]);
    git(&["commit", "-q", "-m", "fixture", "--", "a.txt", "b.txt", ".gitignore"]);
    let env = vec![("CLAUDE_PROJECT_DIR", repo.display().to_string())];
    Fixture {
        repo,
        env,
        git_timed_out: timed_out.get(),
    }
}

/// Launches `hook <name>` in the temporary repository, passing `payload` on standard input (the result is not used,
/// except that it returns the hook as the reader would type it if it timed out).
pub(super) fn run_hook(repo: &Path, env: &[(&str, String)], name: &str, payload: serde_json::Value) -> Option<String> {
    let spot = HookSpot {
        cwd: repo,
        env,
        clean: true,
    };
    hook_call(name, &[], &payload, spot)
        .timed_out
        .then(|| own_command(&format!("hook {name}")))
}

/// The content of calls.log written by the recording tool (empty when there is none).
pub(super) fn read_calls(repo: &Path) -> String {
    std::fs::read_to_string(repo.join(".agents/hooks/calls.log")).unwrap_or_default()
}

/// Splits the content of calls.log into calls, and each call into its tab-separated arguments.
pub(super) fn split_calls(text: &str) -> Vec<Vec<String>> {
    text.trim()
        .lines()
        .map(|line| line.split('\t').map(str::to_string).collect())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::split_calls;
    use crate::test_support::strings;

    fn calls(text: &str) -> Vec<Vec<String>> {
        split_calls(text)
    }

    #[test]
    fn calls_are_split_by_line_and_by_tab() {
        assert_eq!(
            calls("format\ta.txt\nlint\ta.txt\tb.txt\n"),
            vec![strings(&["format", "a.txt"]), strings(&["lint", "a.txt", "b.txt"]),]
        );
    }

    #[test]
    fn an_empty_log_has_no_calls() {
        assert_eq!(calls(""), Vec::<Vec<String>>::new());
    }
}
