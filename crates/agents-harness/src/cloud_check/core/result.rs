//! The result of one run in a cloud session, as the comment on the pull request holds it (→ docs/decisions/tasks.md#pr-のチェックはクラウドのセッションで実行し印と-digest-の付いた結果を読む).
//!
//! The runner writes it and `wait` reads it. Between the two stands a cloud session that posts the file, and a footer and blank lines have been seen to be added, whether or not its model edited the file: so the result sits between two markers with the digest of what
//! is between them, what is outside is not read, and what is inside is compared after line ends, trailing spaces and blank lines are taken out. No disk, no process.

use serde_json::{Value, json};

/// The version of the form. A block of another version is not read.
pub const FORMAT: u64 = 1;

/// The longest comment the runner writes (GitHub takes 65536 characters, and a footer may be appended).
const COMMENT_MAX: usize = 60_000;
/// The lines and characters of the output of a failed step that are kept.
const TAIL_LINES: usize = 60;
const TAIL_CHARS: usize = 8_000;
const LINE_CHARS: usize = 300;
/// The lines that say what did not run that are kept.
const NOT_RUN_LINES: usize = 40;

/// Where the checkout stands: the commit of HEAD and whether `git status --porcelain` printed nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tree {
    pub head: String,
    pub clean: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub command: String,
    pub exit: i64,
    pub seconds: u64,
    /// The lines the step printed about what did not run (they start with `— `).
    pub not_run: Vec<String>,
    /// The end of the output, only for a step that failed.
    pub tail: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunResult {
    pub nonce: String,
    /// The commit the run was asked for.
    pub commit: String,
    pub before: Tree,
    pub after: Tree,
    /// `not-root`, `dropped` (the two capabilities that let root pass file permissions were dropped) or `root-without-setpriv`.
    pub root: String,
    /// Empty when the commit could not be checked out cleanly: nothing ran.
    pub steps: Vec<Step>,
}

/// The tag of the markers of a result (→ `crate::marked`).
const TAG: &str = "harness-cloud-check";

/// How the line that starts a result begins, whatever its nonce: the watch tells nobody about a comment with such a line. A test keeps it the same as the marker of `TAG`.
pub const BEGIN: &str = "<!-- harness-cloud-check begin ";

fn tree_json(tree: &Tree) -> Value {
    json!({"head": tree.head, "clean": tree.clean})
}

fn to_json(result: &RunResult) -> Value {
    json!({
        "format": FORMAT,
        "nonce": result.nonce,
        "commit": result.commit,
        "before": tree_json(&result.before),
        "after": tree_json(&result.after),
        "root": result.root,
        "steps": result.steps.iter().map(|step| json!({
            "command": step.command,
            "exit": step.exit,
            "seconds": step.seconds,
            "not_run": step.not_run,
            "tail": step.tail,
        })).collect::<Vec<_>>(),
    })
}

fn block(result: &RunResult) -> String {
    crate::marked::block(TAG, &result.nonce, &to_json(result))
}

/// The comment of a run. When it would be too long, the ends of the outputs are left out, and the step says so.
pub fn render(result: &RunResult) -> String {
    let head = "harness cloud-check\n\n";
    let text = format!("{head}{}", block(result));
    if text.chars().count() <= COMMENT_MAX {
        return text;
    }
    let mut short = result.clone();
    for step in &mut short.steps {
        if !step.tail.is_empty() {
            step.tail = vec!["(output left out: the comment would be too long)".to_string()];
        }
        step.not_run = at_most(std::mem::take(&mut step.not_run), NOT_RUN_LINES / 4);
    }
    format!("{head}{}", block(&short))
}

fn text_of(value: &Value) -> Option<String> {
    value.as_str().map(str::to_string)
}

fn lines_of(value: &Value) -> Option<Vec<String>> {
    value.as_array()?.iter().map(text_of).collect()
}

fn tree_of(value: &Value) -> Option<Tree> {
    Some(Tree {
        head: text_of(value.get("head")?)?,
        clean: value.get("clean")?.as_bool()?,
    })
}

fn from_json(value: &Value) -> Option<RunResult> {
    if value.get("format")?.as_u64()? != FORMAT {
        return None;
    }
    let steps = value
        .get("steps")?
        .as_array()?
        .iter()
        .map(|step| {
            Some(Step {
                command: text_of(step.get("command")?)?,
                exit: step.get("exit")?.as_i64()?,
                seconds: step.get("seconds")?.as_u64()?,
                not_run: lines_of(step.get("not_run")?)?,
                tail: lines_of(step.get("tail")?)?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(RunResult {
        nonce: text_of(value.get("nonce")?)?,
        commit: text_of(value.get("commit")?)?,
        before: tree_of(value.get("before")?)?,
        after: tree_of(value.get("after")?)?,
        root: text_of(value.get("root")?)?,
        steps,
    })
}

/// A block that starts with the marker of the nonce and cannot be trusted: no end marker, another digest, or a form this version does not read.
pub use crate::marked::Broken;

/// Every block of `nonce` in one comment body.
pub fn blocks(body: &str, nonce: &str) -> Vec<Result<RunResult, Broken>> {
    crate::marked::blocks(body, TAG, nonce)
        .into_iter()
        .map(|found| found.and_then(|value| from_json(&value).ok_or(Broken)))
        .collect()
}

/// The output of a step with what must not be public taken out: the paths of the clone and of the home, the ids and links of cloud sessions, tokens, and terminal colors.
pub fn redact(output: &str, clone: &str, home: &str) -> String {
    let colors = regex::Regex::new("\u{1b}\\[[0-9;?]*[A-Za-z]").expect("regex");
    let link = regex::Regex::new(r"https?://claude\.ai/code[^\s)\x22'>]*").expect("regex");
    let id = regex::Regex::new(r"(session|cse)_[A-Za-z0-9]{12,}").expect("regex");
    let token = regex::Regex::new(r"gh[opsur]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|sk-ant-[A-Za-z0-9_-]{10,}")
        .expect("regex");
    let mut text = colors.replace_all(output, "").into_owned();
    for (path, with) in [(clone, "."), (home, "~")] {
        if path.len() > 1 {
            text = text.replace(path, with);
        }
    }
    let text = link.replace_all(&text, "<claude.ai link>");
    let text = id.replace_all(&text, "<session id>");
    token.replace_all(&text, "<token>").into_owned()
}

fn cut(line: &str) -> String {
    line.chars().take(LINE_CHARS).collect()
}

/// The first `max` of `lines`, with the number of the others in a last line: the reader has to know that there are more.
fn at_most(mut lines: Vec<String>, max: usize) -> Vec<String> {
    if lines.len() > max {
        let more = lines.len() - max;
        lines.truncate(max);
        lines.push(format!("({more} more lines left out)"));
    }
    lines
}

/// The lines of an output that say what did not run: the form `check` shows for a stage that passed.
pub fn not_run(output: &str) -> Vec<String> {
    let lines = output
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with("— "))
        .map(cut)
        .collect();
    at_most(lines, NOT_RUN_LINES)
}

/// The end of an output, within the limits of lines and characters.
pub fn tail(output: &str) -> Vec<String> {
    let lines: Vec<&str> = output.lines().collect();
    let mut kept = Vec::new();
    let mut chars = 0;
    for line in lines.iter().rev().take(TAIL_LINES) {
        let line = cut(line);
        chars += line.chars().count();
        if chars > TAIL_CHARS {
            break;
        }
        kept.push(line);
    }
    if kept.len() < lines.len() {
        kept.push(format!("({} earlier lines left out)", lines.len() - kept.len()));
    }
    kept.reverse();
    kept
}

#[cfg(test)]
mod tests;
