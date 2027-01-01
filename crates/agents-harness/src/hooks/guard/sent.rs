//! What an allowed `gh` command sends, left for the watch as digests so that it does not tell the Organizer what an agent here wrote (→ docs/decisions/github-news.md#watch-は-github-の新しいコメントと-review-を-organizer-へ知らせこのマシンのエージェントが書いた分は-guard-の記録で除く).
//!
//! It is not a decision: it runs after the rules let the command through, reads the files the command names, says nothing and denies nothing. The rules stay free of writing.

use std::fs;

use super::publish;
use crate::github_news::io::written;
use crate::message::io::dirs;

/// The largest body file read for its digest (GitHub takes 65,536 characters in a comment).
const LARGEST: u64 = 1024 * 1024;

/// Records what the command line `command`, run in `cwd`, is about to send to GitHub.
pub fn record_command(command: &str, cwd: &str, home: Option<String>) {
    if !command.contains("gh") {
        return;
    }
    let bodies = bodies(command, cwd, home);
    if let Ok(dirs) = dirs::current() {
        written::record(&written::dir(&dirs), &bodies, crate::clock::now_ms());
    }
}

/// The texts a command line sends: what it spells out, and what the files it names hold now.
pub fn bodies(command: &str, cwd: &str, home: Option<String>) -> Vec<String> {
    let Some(plan) = publish::plan(command, cwd, home) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for value in plan.sent() {
        if value.hidden.is_none() && !value.text.is_empty() {
            found.push(value.text.clone());
        }
        for file in &value.files {
            let small = fs::metadata(&file.path).is_ok_and(|meta| meta.is_file() && meta.len() <= LARGEST);
            let Some(content) = small.then(|| fs::read_to_string(&file.path).ok()).flatten() else {
                continue;
            };
            if file.json {
                found.extend(publish::json_strings(&content));
            } else {
                found.push(content);
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::github_news::core::written::digest;
    use crate::tempdir::TempDir;

    #[test]
    fn a_command_line_that_writes_gives_its_bodies_and_one_that_reads_gives_none() {
        let scratch = TempDir::new("github-sent-").unwrap();
        let cwd = scratch.path.display().to_string();
        fs::write(scratch.path.join("body.md"), "from a file\n").unwrap();
        fs::write(scratch.path.join("input.json"), r#"{"body":"from input"}"#).unwrap();
        for (command, body) in [
            ("gh issue comment 1 --body 'inline text'", "inline text"),
            (
                "gh issue comment 1 --body \"$(cat <<'E'\nin a substitution\nE\n)\"",
                "in a substitution",
            ),
            ("gh pr review 2 --comment --body-file body.md", "from a file\n"),
            ("gh api repos/o/n/issues/1/comments -F body=@body.md", "from a file\n"),
            ("gh api repos/o/n/pulls/1/reviews --input input.json", "from input"),
            ("gh issue reopen 1 --comment 'waiting'", "waiting"),
            (
                "cat > new.md <<'E'\nfrom a heredoc\nE\ngh pr comment 2 -F new.md",
                "from a heredoc",
            ),
        ] {
            let found = bodies(command, &cwd, None);
            assert!(
                found.iter().any(|text| digest(text) == digest(body)),
                "{command}: {found:?}"
            );
        }
        // A command that only reads leaves nothing.
        assert!(bodies("gh api repos/o/n/issues/1/comments", &cwd, None).is_empty());
    }
}
