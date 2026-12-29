//! The lines that let ignored harness files through, and the text that says so.

use std::path::Path;

use super::{Ignored, Line};
use crate::msg;

/// How many paths one entry of the text lists before it counts the rest.
const LISTED: usize = 5;

/// One edit of an ignore file that lets the paths through. `line` is the line that ignores them (None when it is not a `.gitignore` of the repository, so the lines are added at the end of the root
/// `.gitignore`); `rewrite` is what that line becomes (when it excludes a directory); `add` are the lines added at the end of `file`, where no later line of the same file can ignore the paths again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fix {
    pub file: String,
    pub line: Option<Line>,
    pub rewrite: Option<String>,
    pub add: Vec<String>,
    pub paths: Vec<String>,
}

/// Whether the ignoring line is in a `.gitignore` of the repository (a relative path), not in `.git/info/exclude` or a global file.
fn in_repository(source: &str) -> bool {
    !source.starts_with('/') && source.rsplit('/').next() == Some(".gitignore")
}

/// The directory of an ignore file with a trailing slash (empty for the root), which its patterns are relative to.
fn base_of(source: &str) -> String {
    source.rfind('/').map_or(String::new(), |at| source[..=at].to_string())
}

/// The first directory below `dir` on the way to `path` (`.claude`, `.claude/skills/x` → `.claude/skills`).
fn child_of(dir: &str, path: &str) -> String {
    let rest = path.strip_prefix(&format!("{dir}/")).unwrap_or(path);
    format!("{dir}/{}", rest.split('/').next().unwrap_or(rest))
}

/// The edits that let `found` through, one per ignoring line. A line that excludes a directory is rewritten to `<dir>/*` and completed by the exceptions of the children at the end of the file, because git cannot take a file back
/// out of an excluded directory (measured: `.claude/` followed by an exception line for the settings file still ignores it). For any other line the exception of the path is added at the end of the file.
pub fn fixes(found: &[Ignored]) -> Vec<Fix> {
    let mut out: Vec<(Line, Option<String>, Fix)> = Vec::new();
    for item in found {
        let (line, dir) = match &item.directory {
            Some((dir, line)) => (line.clone(), Some(dir.clone())),
            None => (item.line.clone(), None),
        };
        let slot = if let Some(at) = out.iter().position(|(l, d, _)| *l == line && *d == dir) {
            at
        } else {
            out.push((line.clone(), dir.clone(), edit(&line, dir.as_deref())));
            out.len() - 1
        };
        let fix = &mut out[slot].2;
        let base = if fix.line.is_some() {
            base_of(&line.source)
        } else {
            String::new()
        };
        let from_base = |path: &str| path.strip_prefix(&base).unwrap_or(path).to_string();
        let exception = format!(
            "!{}",
            from_base(&dir.as_ref().map_or(item.path.clone(), |d| child_of(d, &item.path)))
        );
        if !fix.add.contains(&exception) {
            fix.add.push(exception);
        }
        fix.paths.push(item.path.clone());
    }
    out.into_iter().map(|(_, _, fix)| fix).collect()
}

/// The empty edit for an ignoring line: where it goes, and what the line becomes when it excludes the directory `dir`. A line outside the repository's `.gitignore` is not rewritten; the root `.gitignore`
/// re-includes the directory, excludes its contents again, and then lets the children through.
fn edit(line: &Line, dir: Option<&str>) -> Fix {
    let inside = in_repository(&line.source);
    let base = if inside { base_of(&line.source) } else { String::new() };
    let relative = |path: &str| path.strip_prefix(&base).unwrap_or(path).to_string();
    let (rewrite, add) = match dir {
        Some(dir) if inside => (Some(format!("{}/*", relative(dir))), Vec::new()),
        Some(dir) => (None, vec![format!("!{dir}/"), format!("{dir}/*")]),
        None => (None, Vec::new()),
    };
    Fix {
        file: if inside {
            line.source.clone()
        } else {
            ".gitignore".to_string()
        },
        line: inside.then(|| line.clone()),
        rewrite,
        add,
        paths: Vec::new(),
    }
}

/// The separator of a list in the display language.
fn separator() -> String {
    msg!("ignored.list_separator", "、")
}

/// The paths of one entry, the first few and a count of the rest.
fn listed(paths: &[String]) -> String {
    let shown: Vec<String> = paths.iter().take(LISTED).map(|path| format!("`{path}`")).collect();
    let mut text = shown.join(&separator());
    if paths.len() > LISTED {
        text.push_str(&msg!("ignored.rest", " ほか {count} 件", count = paths.len() - LISTED));
    }
    text
}

/// The lines that say which line ignores which harness file, why that stops, and what lets them through: the head and one entry per edit (no closing line).
pub fn body(found: &[Ignored]) -> String {
    let mut lines = vec![msg!(
        "ignored.head",
        "ハーネスが置くフックの設定や指示文などを .gitignore が無視している。無視されたファイルは commit されず、ほかの clone に渡らないので、Worker の clone は guard のフックも権限の規則も無い状態で動く（`git add -f` で追加しても解決しない）"
    )];
    for fix in fixes(found) {
        let paths = listed(&fix.paths);
        let add = fix
            .add
            .iter()
            .map(|line| format!("`{line}`"))
            .collect::<Vec<_>>()
            .join(&separator());
        match (&fix.line, &fix.rewrite) {
            (Some(line), Some(new)) => {
                lines.push(msg!(
                    "ignored.rewrite",
                    "  {file} の {number} 行目 `{pattern}` が {paths} を無視している。git は、除外したディレクトリの中のファイルを後から対象に戻せないので、この行を `{new}` に書き換え、{file} の末尾に {add} を追加する",
                    file = fix.file,
                    number = line.number,
                    pattern = line.pattern,
                    paths = paths,
                    new = new,
                    add = add
                ));
            }
            (Some(line), None) => {
                lines.push(msg!(
                    "ignored.add",
                    "  {file} の {number} 行目 `{pattern}` が {paths} を無視している。{file} の末尾に {add} を追加する",
                    file = fix.file,
                    number = line.number,
                    pattern = line.pattern,
                    paths = paths,
                    add = add
                ));
            }
            (None, _) => {
                lines.push(msg!(
                    "ignored.outside",
                    "  {paths} は、このリポジトリの .gitignore の外（.git/info/exclude か全体の設定）の行で無視されている。{file} の末尾に {add} を追加する",
                    paths = paths,
                    file = fix.file,
                    add = add
                ));
            }
        }
    }
    lines.join("\n")
}

/// The closing line of the text that stops: the lines are put in by the person, and `again` is typed afterwards.
pub fn tail(again: &str) -> String {
    msg!(
        "ignored.tail",
        "これらの行を追加してよいかを決めて、追加してから `{again}` をもう一度実行する",
        again = again
    )
}

/// The whole text that stops: `body` and `tail`.
pub fn report(found: &[Ignored], again: &str) -> String {
    format!("{}\n{}", body(found), tail(again))
}

/// Puts the edits into the ignore files: each rewritten line is replaced (only if it still holds the pattern that git reported, so a file changed in between is not damaged) and the lines to add are appended at the end of the file. Nothing is committed or staged.
pub fn apply(root: &Path, edits: &[Fix]) -> Result<(), String> {
    for edit in edits {
        let file = root.join(&edit.file);
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
        if let (Some(line), Some(new)) = (&edit.line, &edit.rewrite) {
            match lines.get_mut(line.number as usize - 1) {
                Some(slot) if slot.trim_end() == line.pattern => slot.clone_from(new),
                _ => {
                    return Err(msg!(
                        "ignored.changed",
                        "{file} の {number} 行目が `{pattern}` でなくなっているので、書き換えない",
                        file = edit.file,
                        number = line.number,
                        pattern = line.pattern
                    ));
                }
            }
        }
        let new_lines: Vec<String> = edit.add.iter().filter(|add| !lines.contains(add)).cloned().collect();
        lines.extend(new_lines);
        std::fs::write(&file, lines.join("\n") + "\n").map_err(|err| crate::reasons::os_error(&err, &file))?;
    }
    Ok(())
}
