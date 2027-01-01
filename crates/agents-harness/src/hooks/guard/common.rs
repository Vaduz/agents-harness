//! The foundation shared by the group of decisions: how responses are returned, how command lines are read, and how
//! repository-specific values are read.
//!
//! A response (deny or ask) is returned as a `Decision`, and the entry point (`super::evaluate`) writes the first one
//! hit and ends. Command lines are read by `command_text::command_text`, `segments`, and `peel`. The `cwd` of `Guard` is
//! the cwd of that Bash call, which the entry point puts in from the payload (it is distinct from the cwd of the hook
//! process itself). The working tree facts the decisions read (`Facts`) are carried on `Guard::facts`; they are read
//! once, before the decisions, by `worktree::read` (→
//! docs/decisions/guard.md#guard-の判定は-io-を持たず作業ツリーの事実を判定の前に-1-か所で読む).
//!
//! Repository-specific values are in `[guard]` of `.config/agent-harness.toml` and are read only through `Guard::cfg`
//! (the on / off of `[git]` is `Guard::git_on`). When there are no settings or the key is not written, the empty value
//! of the default (`guard()` in `crates/agents-harness/src/config/defaults.rs`) is used, and the only effect is that
//! the rules that use that value do not apply; guard keeps running.

use std::sync::OnceLock;

use regex::Regex;

use super::publish::Published;
use super::wrappers;
use crate::config::{self, defaults, value::Value};
use crate::msg;
use crate::pyshlex as shlex;

const OPERATORS: &[&str] = &[";", ";;", "&&", "||", "|", "&", "(", ")", "()"];

/// Words and symbols that begin a command position without being the command: the command written right after them is
/// the one that runs (`then git add -A`, `do …`, `{ …`, `! …`). One is dropped from the head of a segment, repeatedly.
pub(super) const CONTROL_WORDS: &[&str] = &["if", "then", "elif", "else", "while", "until", "do", "{", "!"];
/// Words that, even at the head, are not "the command that actually runs".
pub const PREFIXES: &[&str] = &["sudo", "time", "nohup", "command", "exec"];
/// Commands that can start an npm script.
pub const RUNNERS: &[&str] = &["npm", "npx", "mise", "bun", "bunx", "pnpm", "yarn", "node"];
/// A pipeline command may also be run directly from tsx.
pub const LAUNCHERS: &[&str] = &["npm", "npx", "mise", "bun", "bunx", "pnpm", "yarn", "node", "tsx"];

/// The result of a decision (only when something is hit).
#[derive(Debug, PartialEq)]
pub enum Decision {
    Deny(String),
    Ask(String),
}

/// The return of a decision function. Err means "hit" (deny or ask).
pub type Verdict = Result<(), Decision>;

/// Takes the caller from a launch argument of the form `agent=<name>`. Unspecified means Claude-compatible (empty).
pub fn agent_from_args(args: &[String]) -> String {
    args.iter()
        .find_map(|arg| {
            arg.split_once('=')
                .filter(|(key, _)| *key == "agent")
                .map(|(_, value)| value.to_string())
        })
        .unwrap_or_default()
}

// The working tree facts that a decision reads.
//
// A decision in this directory is a function of the command line, the settings, and these facts, and it does no I/O
// (docs/architecture.md#crate-の-module-の配置). The facts are read in one place, `worktree::read`,
// before the decisions run, and are carried on `Guard::facts`. They are plain data, so that a decision (and its unit
// test) can be given any fact by hand. Every value that stands for "could not be determined" has its own variant, so
// that which side a decision falls on in that case is written in the decision, not in the reader.

/// Whether a merge / rebase / cherry-pick / revert is in progress in the clone a `git commit` targets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sequence {
    /// The git directory could not be found, or the fact was not read.
    Unknown,
    /// A git directory was found and none of the in-progress markers exists in it.
    Idle,
    /// A git directory was found and one of the in-progress markers exists in it.
    Mid,
}

/// What the owner marker of the protected data says about this clone (`[guard] db_owner_marker`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwnerMarker {
    /// git could not be started (or timed out), so `<git-common-dir>` is unknown.
    GitUnavailable,
    /// git ran and failed (this is not inside a git repository).
    GitFailed,
    /// `<git-common-dir>/<marker>` is not a file.
    Missing,
    /// The marker exists but its content could not be read as `{"repoRoot": <string>}`.
    Unreadable,
    /// The marker was read. `same_tree` is whether its `repoRoot` points to this working tree.
    Recorded { same_tree: bool },
}

/// What the clone a `git push` runs in says about where a push may go (the PR flow, `[tasks] flow`): whether pushes to the default branch are stopped there, and the two names the decision compares.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PushFact {
    /// The clone's committed `[tasks] flow` is `pr`, and the clone is a Worker's, or the session is a cloud session and the settings file is committed in the clone.
    pub guarded: bool,
    /// The session is a cloud session (`CLAUDE_CODE_REMOTE=true`): the denial names the commands that work there.
    pub cloud: bool,
    /// The branch HEAD is on, None for a detached HEAD.
    pub branch: Option<String>,
    /// The default branch, None when it could not be told (then nothing is stopped).
    pub default_branch: Option<String>,
}

/// The facts of one decision run. A fact that was not read stays at its "unknown" shape.
#[derive(Debug, Default)]
pub struct Facts {
    /// Keyed by the `-C` directory of the command (`None` when `-C` is not given), because the clone differs by it.
    sequence: Vec<(Option<String>, Sequence)>,
    owner: Option<OwnerMarker>,
    /// Keyed by the `-C` directory like `sequence`.
    push: Vec<(Option<String>, PushFact)>,
    published: Option<Published>,
}

impl Facts {
    pub fn set_published(&mut self, published: Published) {
        self.published = Some(published);
    }

    pub fn published(&self) -> Option<&Published> {
        self.published.as_ref()
    }

    pub fn set_sequence(&mut self, dir: Option<String>, state: Sequence) {
        match self.sequence.iter_mut().find(|(key, _)| *key == dir) {
            Some(entry) => entry.1 = state,
            None => self.sequence.push((dir, state)),
        }
    }

    pub fn set_owner(&mut self, marker: OwnerMarker) {
        self.owner = Some(marker);
    }

    pub fn sequence(&self, dir: Option<&str>) -> Sequence {
        self.sequence
            .iter()
            .find(|(key, _)| key.as_deref() == dir)
            .map_or(Sequence::Unknown, |(_, state)| *state)
    }

    pub fn owner(&self) -> Option<OwnerMarker> {
        self.owner
    }

    pub fn set_push(&mut self, dir: Option<String>, fact: PushFact) {
        match self.push.iter_mut().find(|(key, _)| *key == dir) {
            Some(entry) => entry.1 = fact,
            None => self.push.push((dir, fact)),
        }
    }

    pub fn push(&self, dir: Option<&str>) -> Option<&PushFact> {
        self.push
            .iter()
            .find(|(key, _)| key.as_deref() == dir)
            .map(|(_, fact)| fact)
    }
}

/// The values needed for the decision of that call (settings, caller, and the cwd of Bash).
pub struct Guard {
    values: Vec<(String, Value)>,
    git: Vec<(String, Value)>,
    pub agent: String,
    /// The cwd of that Bash call (from the payload). It is distinct from the cwd of the hook process.
    pub cwd: String,
    /// The working tree facts the decisions read (set by `worktree::read()` before they run).
    pub facts: Facts,
}

impl Guard {
    /// Reads the settings (`[git]` after `[guard]`).
    pub fn load(agent: String) -> Guard {
        let values = config::section::values("guard", &defaults::defaults("guard"));
        let git = config::section::values("git", &defaults::defaults("git"));
        Guard {
            values,
            git,
            agent,
            cwd: String::new(),
            facts: Facts::default(),
        }
    }

    /// A guard with the given `[guard]` values and the defaults of `[git]` (the unit tests of the decisions, which read no file; a git rule that is not written is on, as in a run).
    #[cfg(test)]
    pub fn for_test(values: &[(&str, Value)]) -> Guard {
        Guard {
            values: values
                .iter()
                .map(|(key, value)| (key.to_string(), value.clone()))
                .collect(),
            git: crate::test_support::values_of("git", &[]),
            agent: String::new(),
            cwd: String::new(),
            facts: Facts::default(),
        }
    }

    /// One value of `[guard]` (the default if absent; an empty string if there is no default either).
    pub fn cfg(&self, key: &str) -> Value {
        config::typed::value_or_empty(&self.values, key)
    }

    /// A string value (the form embedded in text; `Value::python_str`).
    pub fn text(&self, key: &str) -> String {
        self.cfg(key).python_str()
    }

    /// The string items of a list value (used for matching a token against the list; a non-string item is
    /// never equal).
    pub fn strs(&self, key: &str) -> Vec<String> {
        self.cfg(key)
            .items()
            .into_iter()
            .filter_map(|item| item.as_str_value())
            .collect()
    }

    /// All the items of a list value through `str()` (used for text and prefixes).
    pub fn texts(&self, key: &str) -> Vec<String> {
        self.cfg(key).items().iter().map(Value::python_str).collect()
    }

    /// The item `name` of a table value (None if the value is not a table or has no such item).
    pub fn entry(&self, key: &str, name: &str) -> Option<Value> {
        match self.cfg(key) {
            Value::Table(entries) => entries
                .into_iter()
                .find(|(entry, _)| entry == name)
                .map(|(_, value)| value),
            _ => None,
        }
    }

    /// Whether the git rule is enabled (the on / off of `[git]`). Only whether the rule applies is switched; the text
    /// does not change.
    pub fn git_on(&self, key: &str) -> bool {
        config::typed::truthy(&self.git, key)
    }

    /// The destination added to the deny reason. Empty if unset (it disappears from the text together with the
    /// parentheses).
    pub fn doc(&self, key: &str) -> String {
        match self.entry("DOCS", key) {
            Some(found) if found.truthy() => msg!("guard.doc", "（→ {doc}）", doc = found.python_str()),
            _ => String::new(),
        }
    }

    pub fn deny(&self, reason: String) -> Verdict {
        Err(Decision::Deny(reason))
    }

    /// Returns the decision to the person. Codex's PreToolUse does not handle ask, so with `agent=codex` it is changed
    /// to deny.
    pub fn ask(&self, reason: String) -> Verdict {
        if self.agent == "codex" {
            return Err(Decision::Deny(msg!(
                "guard.codex_ask",
                "{reason} Codex の PreToolUse は ask を扱わないので、この呼び出しは止めた。必要なら、ユーザが自分で実行する。",
                reason = reason
            )));
        }
        Err(Decision::Ask(reason))
    }
}

trait StrValue {
    fn as_str_value(&self) -> Option<String>;
}

impl StrValue for Value {
    fn as_str_value(&self) -> Option<String> {
        match self {
            Value::Str(text) => Some(text.clone()),
            _ => None,
        }
    }
}

/// Splits the command at shell operators and returns the list of words of each segment (prefixes are not dropped).
/// Empty for syntax that cannot be read. Unquoted punctuation written without spaces (`);`, `)&&`, `&&(`, `|&`) is one word for
/// the lexer; every word of only `();&|` outside quotes is a separator, so the command after it is read.
pub fn segments(command: &str) -> Vec<Vec<String>> {
    let Ok(tokens) = shlex::split_marked(command) else {
        return Vec::new();
    };
    let mut result: Vec<Vec<String>> = vec![Vec::new()];
    for (token, punct) in tokens {
        if OPERATORS.contains(&token.as_str()) || (punct && token.chars().all(|ch| "();&|".contains(ch))) {
            result.push(Vec::new());
        } else {
            result.last_mut().unwrap().push(token);
        }
    }
    result
        .into_iter()
        .map(|seg| {
            let skip = seg
                .iter()
                .take_while(|token| CONTROL_WORDS.contains(&token.as_str()))
                .count();
            seg[skip..].to_vec()
        })
        .filter(|seg| !seg.is_empty())
        .flat_map(|seg| {
            // `script -qfc '<command>'` runs the string through a shell: its commands are segments of their own.
            let inner = wrappers::script_command(&program(&seg)).map(segments);
            std::iter::once(seg).chain(inner.into_iter().flatten())
        })
        .collect()
}

fn assignment() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[A-Za-z_]\w*=.*$").unwrap())
}

/// The command line of one segment read two ways, from one pass.
pub struct Peeled {
    /// What a rule that asks how the command was launched reads: the prefixes, assignments and wrappers are dropped, but
    /// a launcher stays (`mise exec -- npm test` stays as it is), and the head keeps the way it is written.
    pub launched: Vec<String>,
    /// What a rule that matches a program by name reads: also `mise exec --` is dropped, and the head is the name of the
    /// program when that name is `git` or a launcher (`/usr/bin/git` is `git`).
    pub program: Vec<String>,
}

/// Drops the leading environment variable assignments, prefixes (`sudo`, `env -i`, …), wrappers (`timeout 60`,
/// `nice -n 10`, `xargs`: `wrappers::skip`) and `mise exec --`, so that it starts from the command that is executed. The
/// one place that reads "which command does this segment run". The `launched` form is the `program` form cut at the first
/// `mise exec --`; a new prefix, wrapper or launcher is added in this pass and reaches both.
pub fn peel(seg: &[String]) -> Peeled {
    let mut at = 0;
    let mut xargs = false;
    // Where the `launched` form ends, and whether `xargs` came before it.
    let mut cut: Option<(usize, bool)> = None;
    loop {
        at += seg[at..]
            .iter()
            .take_while(|token| PREFIXES.contains(&wrappers::name(token)) || assignment().is_match(token))
            .count();
        let mut taken = wrappers::skip(&seg[at..]);
        if taken == 0 {
            taken = wrappers::mise_exec(&seg[at..]);
            if taken > 0 && cut.is_none() {
                cut = Some((at, xargs));
            }
        }
        if taken == 0 {
            break;
        }
        xargs |= wrappers::name(&seg[at]) == "xargs";
        at += taken;
    }
    let (launched_at, launched_xargs) = cut.unwrap_or((at, xargs));
    let mut program = build(seg, at, xargs);
    if let Some(head) = program.first_mut() {
        let base = wrappers::name(head);
        if base == "git" || LAUNCHERS.contains(&base) {
            *head = base.to_string();
        }
    }
    Peeled {
        launched: build(seg, launched_at, launched_xargs),
        program,
    }
}

/// `seg` from `at`. `xargs` adds arguments from the standard input (`git diff --cached --name-only | xargs git commit -F m
/// --`), which the guard does not see. One placeholder word stands for them, so a rule that wants an argument is not
/// stopped by a missing one.
fn build(seg: &[String], at: usize, xargs: bool) -> Vec<String> {
    let mut rest = seg[at..].to_vec();
    if xargs && !rest.is_empty() {
        rest.push(wrappers::XARGS_ARGUMENT.to_string());
    }
    rest
}

/// The `launched` form of `peel`.
pub fn launched(seg: &[String]) -> Vec<String> {
    peel(seg).launched
}

/// The `program` form of `peel`.
pub fn program(seg: &[String]) -> Vec<String> {
    peel(seg).program
}

pub fn has_flag(seg: &[String], name: &str) -> bool {
    let with_value = format!("{name}=");
    seg.iter().any(|token| token == name || token.starts_with(&with_value))
}

/// Help is passed through.
pub fn is_help(seg: &[String]) -> bool {
    seg.iter()
        .any(|token| token == "-h" || token == "--help" || token == "help")
}

/// The first `count` characters (Python's `text[:count]`).
pub fn head(text: &str, count: usize) -> String {
    text.chars().take(count).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::strings;

    #[test]
    fn segments_and_prefixes() {
        assert_eq!(
            segments("A=1 sudo git add . && echo 'x | y'"),
            vec![
                strings(&["A=1", "sudo", "git", "add", "."]),
                strings(&["echo", "x | y"])
            ]
        );
        assert_eq!(
            program(&strings(&["A=1", "sudo", "git", "add"])),
            strings(&["git", "add"])
        );
        // A wrapper is dropped with its options and arguments; `xargs` leaves a placeholder for the arguments it adds.
        assert_eq!(
            program(&strings(&[
                "nohup", "timeout", "-k", "5", "60", "nice", "-n", "10", "git", "add", "a.md"
            ])),
            strings(&["git", "add", "a.md"])
        );
        assert_eq!(
            program(&strings(&["xargs", "-0", "-n", "1", "git", "commit", "--"])),
            strings(&["git", "commit", "--", "<xargs>"])
        );
        assert_eq!(program(&strings(&["timeout", "60"])), Vec::<String>::new());
        assert_eq!(
            segments("script -qfc 'git add -A && ls' /dev/null"),
            vec![
                strings(&["script", "-qfc", "git add -A && ls", "/dev/null"]),
                strings(&["git", "add", "-A"]),
                strings(&["ls"])
            ]
        );
        assert!(segments("echo \"unterminated").is_empty());
        // A command right after a control word is its own segment head; a control word as an argument stays.
        assert_eq!(
            segments("if true; then ! git add -A; fi; echo do 'then fix' '! x'"),
            vec![
                strings(&["true"]),
                strings(&["git", "add", "-A"]),
                strings(&["fi"]),
                strings(&["echo", "do", "then fix", "! x"])
            ]
        );
        // Unquoted punctuation without spaces separates; the same text inside quotes is an argument.
        assert_eq!(
            segments("echo a);git add -A&&(true)|& ls"),
            vec![
                strings(&["echo", "a"]),
                strings(&["git", "add", "-A"]),
                strings(&["true"]),
                strings(&["ls"])
            ]
        );
        assert_eq!(
            segments("echo ');' git add -A"),
            vec![strings(&["echo", ");", "git", "add", "-A"])]
        );
        assert_eq!(agent_from_args(&strings(&["x", "agent=codex"])), "codex");
    }

    // One pass gives both forms. Failing: git behind `mise exec --`, a path, and a prefix with options is `git` in `program`.
    // Passing: `launched` keeps `mise exec --`, and a head that is not a known name keeps its path.
    #[test]
    fn peel_reads_the_program_and_how_it_was_launched() {
        let read = |line: &[&str]| peel(&strings(line));
        for line in [
            &["/usr/bin/git", "add", "-A"][..],
            &["mise", "exec", "--", "git", "add", "-A"],
            &["mise", "x", "node@20", "--", "git", "add", "-A"],
            &["sudo", "mise", "exec", "--", "/usr/bin/git", "add", "-A"],
            &["/usr/bin/env", "-i", "-u", "X", "A=1", "git", "add", "-A"],
            &["mise", "exec", "--", "timeout", "5", "git", "add", "-A"],
        ] {
            assert_eq!(read(line).program, strings(&["git", "add", "-A"]), "{line:?}");
        }
        assert_eq!(
            read(&["timeout", "5", "mise", "exec", "--", "npm", "test"]).launched,
            strings(&["mise", "exec", "--", "npm", "test"])
        );
        assert_eq!(
            read(&["mise", "exec", "--", "npm", "test"]).program,
            strings(&["npm", "test"])
        );
        assert_eq!(
            read(&["./cli/x/run.ts", "a"]).program,
            strings(&["./cli/x/run.ts", "a"])
        );
        // A form that is not read stays as it is: no `--`, and `env -S`.
        assert_eq!(
            read(&["mise", "exec", "git"]).program,
            strings(&["mise", "exec", "git"])
        );
        assert_eq!(
            read(&["env", "-S", "git add -A"]).program,
            strings(&["env", "-S", "git add -A"])
        );
        assert_eq!(read(&["env", "ls"]).program, strings(&["ls"]));
    }
}
