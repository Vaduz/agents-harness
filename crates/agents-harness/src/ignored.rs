//! The harness's files that a `.gitignore` ignores: finding them, and the lines that would let them through (→ docs/decisions/restart.md#init-と-start-は-gitignore-に無視されたハーネスの配線を見つけて止める).
//!
//! A file that a `.gitignore` ignores is neither staged by `harness init` nor committed, so no other clone gets it: a Worker clone would run without the hook of the guard and without the permission
//! rules. `git status` does not list an ignored file either, so the files that `start` hands to a new Worker clone do not include it. The check asks git itself (`git check-ignore -v`), so it reads every
//! source of ignore lines (`.gitignore` of any directory, `.git/info/exclude`, the global file) as git does. A path that is already tracked is not reported (a tracked file reaches the other clones).
//! The check runs in the Organizer's clone only: the clones that `start` makes carry the copied paths in their own `.git/info/exclude` (→ `start::uncommitted`).

use std::collections::BTreeSet;
use std::io::Write;
use std::path::Path;
use std::process::Stdio;

use crate::delivery::{self, list::Ledger, required};
use crate::pin;
use crate::process;

mod fix;
#[cfg(test)]
mod tests;

pub use fix::{apply, body, fixes, report, tail};

/// The line of an ignore source that matched: the file, its line number, and the pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub source: String,
    pub number: u32,
    pub pattern: String,
}

/// A harness file that is ignored: the path, the line that ignores it, and, when a parent directory is excluded, the line that excludes that directory (git cannot take a file back out of an excluded
/// directory, so such a line has to be rewritten, not only followed by an exception).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ignored {
    pub path: String,
    pub line: Line,
    pub directory: Option<(String, Line)>,
}

/// The harness files whose reaching the other clones the guard depends on: the wiring (the settings and the links of the hosts), the role prompts, the layout, the version pin and its records, and
/// everything else that is delivered except the documents. Paths from the root of the clone. They are the paths init is about to place, so they do not have to exist yet.
pub fn wiring_paths(ledger: &Ledger) -> Vec<String> {
    let documents = required::TREES.iter().find(|tree| tree.0 == "docs").map(|tree| tree.1);
    let mut all: BTreeSet<String> = delivery::list::delivered_files(ledger)
        .into_iter()
        .map(|(dest, _)| dest)
        .filter(|dest| documents.is_none_or(|docs| !dest.starts_with(&format!("{docs}/"))))
        .collect();
    all.extend(required::LINKS.iter().map(|(path, _)| (*path).to_string()));
    all.extend(required::MERGED.iter().map(|(path, _)| (*path).to_string()));
    all.extend([
        pin::PATH.to_string(),
        pin::CONF_D.to_string(),
        delivery::template_ledger::record::RECORD.to_string(),
    ]);
    all.into_iter().collect()
}

/// The directories above `path`, the shallowest first (`a/b/c` → `a`, `a/b`).
fn parents(path: &str) -> Vec<String> {
    let parts: Vec<&str> = path.split('/').collect();
    (1..parts.len()).map(|count| parts[..count].join("/")).collect()
}

/// Asks git which of `inputs` an ignore line matches. Err is the text git printed, or why it could not be started. `-z` makes the input and the output NUL-separated, so a name with a newline is safe; the
/// lines of a negated pattern (`!…`) are dropped, since they say the path is let through.
fn ask(root: &Path, inputs: &[String]) -> Result<Vec<(String, Line)>, String> {
    // An exception of the wrapper (→ docs/decisions/architecture.md#git-の起動と-git_-を外す規則は-processgit-の-1-か所に置く): the standard input is a pipe that a thread writes while the output is read, which the wrapper's runner (standard input closed) cannot do.
    let mut child = process::git::command()
        .arg("-C")
        .arg(root)
        .args(["check-ignore", "-v", "-z", "--stdin"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| err.to_string())?;
    let mut stdin = child.stdin.take().ok_or_else(|| "no stdin".to_string())?;
    let body: Vec<u8> = inputs
        .iter()
        .flat_map(|path| [path.as_bytes(), b"\0"].concat())
        .collect();
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(&body);
    });
    let done = child.wait_with_output().map_err(|err| err.to_string())?;
    let _ = writer.join();
    match done.status.code() {
        Some(0 | 1) => {}
        _ => return Err(String::from_utf8_lossy(&done.stderr).trim().to_string()),
    }
    let text = String::from_utf8_lossy(&done.stdout).into_owned();
    let fields: Vec<&str> = text.split('\0').collect();
    Ok(fields
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|row| !row[2].starts_with('!'))
        .map(|row| {
            let line = Line {
                source: row[0].to_string(),
                number: row[1].parse().unwrap_or(0),
                pattern: row[2].to_string(),
            };
            (row[3].to_string(), line)
        })
        .collect())
}

/// Whether the line that matched `dir/` excludes the directory itself. A pattern that ends with `/*` or `/**` matches the empty name after the slash, so git reports it for `dir/`, but it excludes only the contents:
/// an exception line after it works.
fn excludes_directory(line: &Line) -> bool {
    !line.pattern.ends_with("/*") && !line.pattern.ends_with("/**")
}

/// Which of `paths` (from the root of `root`) an ignore line ignores, in the order of `paths`. A directory above a path is asked about too (with a trailing slash, the form git reads as a directory, so that
/// a pattern like `.claude/` matches a directory that does not exist yet). Err when git cannot answer (outside a work tree, git missing).
pub fn find(root: &Path, paths: &[String]) -> Result<Vec<Ignored>, String> {
    let mut inputs: BTreeSet<String> = BTreeSet::new();
    for path in paths {
        inputs.extend(parents(path).into_iter().map(|dir| format!("{dir}/")));
        inputs.insert(path.clone());
    }
    let answers = ask(root, &inputs.into_iter().collect::<Vec<_>>())?;
    let line_of = |name: &str| {
        answers
            .iter()
            .find(|(path, _)| path == name)
            .map(|(_, line)| line.clone())
    };
    let mut found = Vec::new();
    for path in paths {
        let directory = parents(path).into_iter().find_map(|dir| {
            line_of(&format!("{dir}/"))
                .filter(excludes_directory)
                .map(|line| (dir, line))
        });
        let own = line_of(path).or_else(|| directory.as_ref().map(|(_, line)| line.clone()));
        if let Some(line) = own {
            found.push(Ignored {
                path: path.clone(),
                line,
                directory,
            });
        }
    }
    Ok(found)
}

/// Whether a line the user typed is a yes. Anything else, including an empty line and the end of the input, is a no.
fn is_yes(line: &str) -> bool {
    matches!(line.trim().to_lowercase().as_str(), "y" | "yes" | "はい")
}

/// The ignored harness files of `root`, if git can tell and there are any: the files init is about to place (`existing_only` false) or those that exist (true). Empty when git cannot answer, so a
/// repository that git cannot read is not stopped here.
pub fn blocked(root: &Path, ledger: &Ledger, existing_only: bool) -> Vec<Ignored> {
    let paths: Vec<String> = wiring_paths(ledger)
        .into_iter()
        .filter(|path| !existing_only || root.join(path).symlink_metadata().is_ok())
        .collect();
    find(root, &paths).unwrap_or_default()
}

/// What a stage that writes does about ignored harness files: nothing when there are none; otherwise, when `ask` is set (a terminal, not `--dry`), it shows the lines and asks whether to put them into the
/// ignore files, and on a yes puts them in and asks git again; and otherwise, or on a no, or when the files are still ignored, Err(the text that stops, to be printed by the caller). `answer` reads one line.
pub fn settle(
    root: &Path,
    ledger: &Ledger,
    ask: bool,
    again: &str,
    answer: &mut dyn FnMut() -> String,
) -> Result<(), String> {
    let found = blocked(root, ledger, false);
    if found.is_empty() {
        return Ok(());
    }
    if !ask {
        return Err(report(&found, again));
    }
    eprintln!("{}", body(&found));
    eprint!(
        "{}",
        crate::msg!("ignored.ask", "これらの行を書き換え・追加して続けるか [y/N] ")
    );
    let _ = std::io::stderr().flush();
    if !is_yes(&answer()) {
        return Err(tail(again));
    }
    apply(root, &fixes(&found))?;
    let still = blocked(root, ledger, false);
    if !still.is_empty() {
        return Err(format!(
            "{}\n{}",
            crate::msg!(
                "ignored.still",
                "書き換えた後も、フックの設定などが無視されたままなので終了する"
            ),
            report(&still, again)
        ));
    }
    eprintln!(
        "{}",
        crate::msg!(
            "ignored.fixed",
            ".gitignore を書き換えた（stage も commit もしていない）。ハーネスのファイルは無視されなくなったので、続ける"
        )
    );
    Ok(())
}
