//! `help-comments`: checks that the comment above each subcommand's line in the dispatcher (`ported()` in
//! `crates/agents-harness/src/cli.rs`) is a copy of that subcommand's `-h` output, and with `--write` rewrites the
//! comments from `-h`. The source of truth of a subcommand's description is `-h`; the comment is a copy that the
//! documents point to (→ docs/decisions/docs-checks.md#下位コマンドの説明の正本は--h-でありコードのディスパッチャーのコメントに写す).
//!
//! The shape of a block: the marker line `// harness <name> -h`, then the English output, directly above the
//! `"<name>" => Some((` line. The output is taken by starting this executable with `<name> -h` and
//! `AGENTS_HARNESS_LANG=en`. Trailing spaces and trailing blank lines are not compared. The Japanese output is not
//! copied, since code comments are written in English only. A developer subcommand has no copy: its `-h` is not
//! translated, so the copy would be Japanese (→ docs/decisions/i18n.md#--help-の訳は-helptoml-に分け開発用の下位コマンドは訳さない).

use std::collections::BTreeMap;
use std::path::Path;

use crate::cli::{COMMANDS, Group, Kind};
use crate::i18n::Lang;
use crate::msg;

use super::first_difference::first_difference;
use super::help_output::{help_exe, help_outputs, output_lines};

/// The description for `help-comments -h`.
pub fn description() -> String {
    msg!(
        "help_comments.help",
        "下位コマンドの説明の写し（cli.rs のディスパッチャーのコメント）が `<下位コマンド> -h` の出力と一致するかを見る。

    help-comments           一致を見る（食い違いが在れば exit 1）
    help-comments --write   コメントを `-h` の出力から書き直す

下位コマンドの説明の正本は `-h` の出力（各下位コマンドの description()）で、crates/agents-harness/src/cli.rs の `ported()` の、
下位コマンドごとの行の真上のコメントは、その英語の出力の写し（コードのコメントは英語だけで書く。開発用の下位コマンドは
-h を訳さないので写さない。説明は docs/commands.md で読む）。文書は説明を書き写さず、この写しを指す（配る文書は派生リポジトリに届くのでリンクにせず `harness <名前> -h` と名指す）。コメントは印の行
`// harness <名前> -h` に英語の出力を続ける。出力は、この実行ファイルを `<名前> -h` で、AGENTS_HARNESS_LANG=en で起動して
取る。行末の空白と末尾の空行は比べない。
見るのは、cli.rs の下位コマンドの行（`COMMANDS` の module と dev の種類）のうち開発用でないものにコメントが在って `-h` の出力と
同じこと、開発用の下位コマンドの行に写しが無いこと、`ported()` に表に無い名前が無いこと。食い違いは、下位コマンドごとに最初の違う行の期待と実際を出す。
ハーネスのリポジトリでだけ回る（入口の開発用の下位コマンド）。"
    )
}

const USAGE: &str = "使い方: help-comments [--write]";
/// The source file that holds the dispatcher, from the repository root.
const CLI_SOURCE: &str = "crates/agents-harness/src/cli.rs";

/// The lines a comment block must hold (without the `//` and its one following space): the marker, then the English
/// output of `-h`. Trailing spaces and trailing blank lines are dropped.
fn expected_lines(name: &str, help: &str) -> Vec<String> {
    let mut lines = vec![format!("harness {name} -h")];
    lines.extend(output_lines(help));
    lines
}

/// The line of a comment block as written in the source: `//` followed by a space, or `//` alone for an empty line.
fn comment_line(indent: &str, body: &str) -> String {
    if body.is_empty() {
        format!("{indent}//")
    } else {
        format!("{indent}// {body}")
    }
}

/// The text of a comment line without `//` and its one following space, with trailing spaces dropped. None for a line that is
/// not a `//` comment.
fn comment_body(line: &str) -> Option<String> {
    let rest = line.trim_start().strip_prefix("//")?;
    Some(rest.strip_prefix(' ').unwrap_or(rest).trim_end().to_string())
}

/// One line of the dispatcher: the subcommand's name, the line number (from 0) of the `"<name>" => Some((` line, and
/// the comment lines directly above it.
struct Arm {
    name: String,
    at: usize,
    comment: Vec<String>,
}

/// The name in a `"<name>" => Some((` line, if the line is one.
fn arm_name(line: &str) -> Option<&str> {
    let rest = line.trim_start().strip_prefix('"')?;
    let (name, after) = rest.split_once('"')?;
    after.trim_start().strip_prefix("=> Some((")?;
    Some(name)
}

/// The lines of the `ported()` function body, found from its signature to the closing of the `match`.
fn ported_range(lines: &[&str]) -> Option<std::ops::Range<usize>> {
    let start = lines.iter().position(|line| line.starts_with("fn ported("))?;
    let end = lines[start..].iter().position(|line| *line == "}")? + start;
    Some(start..end)
}

/// The arms of `ported()`.
fn arms(source: &str) -> Vec<Arm> {
    let lines: Vec<&str> = source.lines().collect();
    let Some(range) = ported_range(&lines) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for at in range {
        let Some(name) = arm_name(lines[at]) else {
            continue;
        };
        let mut comment: Vec<String> = Vec::new();
        let mut above = at;
        while above > 0 {
            let Some(body) = comment_body(lines[above - 1]) else {
                break;
            };
            comment.push(body);
            above -= 1;
        }
        comment.reverse();
        found.push(Arm {
            name: name.to_string(),
            at,
            comment,
        });
    }
    found
}

/// The names the dispatcher must have a line for: the subcommands of the module and dev kinds in the table, each with
/// whether its `-h` is copied above the line (not for the developer group, whose `-h` is not translated).
fn tabled_names() -> Vec<(&'static str, bool)> {
    COMMANDS
        .iter()
        .filter(|command| matches!(command.kind, Kind::Module | Kind::Dev))
        .map(|command| (command.name, command.group != Group::Develop))
        .collect()
}

/// Whether a comment block starts a copy of the `-h` output of `name`.
fn starts_copy(comment: &[String], name: &str) -> bool {
    comment
        .first()
        .is_some_and(|line| *line == format!("harness {name} -h"))
}

/// Where the first difference between the expected and the actual lines is, as text. None when they are equal.
fn difference_in_copy(expected: &[String], actual: &[String]) -> Option<String> {
    let found = first_difference(expected, actual)?;
    Some(format!(
        "コメントのブロックの {n} 行目で違う（期待 {expected_total} 行・実際 {actual_total} 行）\n{shown}",
        n = found.at + 1,
        expected_total = expected.len(),
        actual_total = actual.len(),
        shown = found.shown,
    ))
}

/// The problems of the dispatcher's comments against the `-h` outputs (`helps`, by name), one text per problem. Empty
/// when everything agrees.
fn judge(source: &str, names: &[(&str, bool)], helps: &BTreeMap<String, String>) -> Vec<String> {
    let found = arms(source);
    let mut problems = Vec::new();
    for arm in &found {
        if !names.iter().any(|(name, _)| *name == arm.name) {
            problems.push(format!(
                "{CLI_SOURCE}:{line}: {name} は表（COMMANDS）の module と dev の下位コマンドに無い",
                line = arm.at + 1,
                name = arm.name
            ));
        }
    }
    for (name, copied) in names {
        let Some(arm) = found.iter().find(|arm| arm.name == *name) else {
            problems.push(format!("{CLI_SOURCE}: {name} の行が ported() に無い"));
            continue;
        };
        if !copied {
            if starts_copy(&arm.comment, name) {
                problems.push(format!(
                    "{CLI_SOURCE}:{line}: {name} は開発用の下位コマンドで -h を訳さないので、写しを置かない",
                    line = arm.at + 1
                ));
            }
            continue;
        }
        let Some(help) = helps.get(*name) else {
            continue;
        };
        if arm.comment.is_empty() {
            problems.push(format!(
                "{CLI_SOURCE}:{line}: {name} の行の真上に -h の写しのコメントが無い",
                line = arm.at + 1
            ));
        } else if let Some(difference) = difference_in_copy(&expected_lines(name, help), &arm.comment) {
            problems.push(format!(
                "{CLI_SOURCE}:{line}: {name} のコメントが -h の出力と違う: {difference}",
                line = arm.at + 1
            ));
        }
    }
    problems
}

/// The source with the comment above every line of `ported()` that has a `-h` output replaced by the copy of it (a line
/// with no comment gets one).
fn rewrite(source: &str, helps: &BTreeMap<String, String>) -> String {
    let lines: Vec<&str> = source.lines().collect();
    let mut out: Vec<String> = lines.iter().map(|line| (*line).to_string()).collect();
    // From the bottom up, so that the line numbers of the arms above do not move.
    for arm in arms(source).iter().rev() {
        let expected = match helps.get(&arm.name) {
            Some(help) => expected_lines(&arm.name, help),
            // A developer subcommand's copy is removed.
            None if starts_copy(&arm.comment, &arm.name) => Vec::new(),
            None => continue,
        };
        let indent: String = lines[arm.at].chars().take_while(|ch| ch.is_whitespace()).collect();
        let block: Vec<String> = expected.iter().map(|body| comment_line(&indent, body)).collect();
        out.splice(arm.at - arm.comment.len()..arm.at, block);
    }
    let mut text = out.join("\n");
    if source.ends_with('\n') {
        text.push('\n');
    }
    text
}

fn collect_helps(root: &Path, names: &[&str]) -> Result<BTreeMap<String, String>, String> {
    let exe = help_exe()?;
    let jobs: Vec<Vec<&str>> = names.iter().map(|name| vec![*name, "-h"]).collect();
    let jobs: Vec<(&[&str], Lang)> = jobs.iter().map(|args| (args.as_slice(), Lang::En)).collect();
    let outputs = help_outputs(&exe, root, &jobs)?;
    Ok(names.iter().map(|name| (*name).to_string()).zip(outputs).collect())
}

pub fn main(args: &[String]) -> i32 {
    let (write, root) = match super::harness_entry(args, super::parse_write, USAGE) {
        Ok(entry) => entry,
        Err(code) => return code,
    };
    let path = root.join(CLI_SOURCE);
    let source = match std::fs::read_to_string(&path) {
        Ok(source) => source,
        Err(why) => {
            eprintln!("help-comments: {CLI_SOURCE} を読めない: {why}");
            return 1;
        }
    };
    let names = tabled_names();
    let copied: Vec<&str> = names
        .iter()
        .filter(|(_, copied)| *copied)
        .map(|(name, _)| *name)
        .collect();
    let helps = match collect_helps(root, &copied) {
        Ok(helps) => helps,
        Err(why) => {
            eprintln!("help-comments: {why}");
            return 1;
        }
    };
    if write {
        let text = rewrite(&source, &helps);
        if text == source {
            println!(
                "{CLI_SOURCE}: 書き直す所は無い（{} 本とも -h の出力と一致）",
                copied.len()
            );
        } else if let Err(why) = std::fs::write(&path, text) {
            eprintln!("help-comments: {CLI_SOURCE} に書けない: {why}");
            return 1;
        } else {
            println!(
                "{CLI_SOURCE}: コメントを -h の出力から書き直した（{} 本）",
                copied.len()
            );
        }
        return 0;
    }
    let problems = judge(&source, &names, &helps);
    if problems.is_empty() {
        println!(
            "{CLI_SOURCE}: 下位コマンド {} 本のコメントが -h の出力と一致",
            copied.len()
        );
        return 0;
    }
    eprintln!("{CLI_SOURCE}: -h の写しの食い違い {} 件", problems.len());
    for problem in &problems {
        eprintln!("  {problem}");
    }
    eprintln!("直すには: help-comments --write（コメントを -h の出力から書き直す）");
    1
}

/// The decision table of the comparison and the rewrite (the cases that start the subcommand are in
/// tests/help_comments.rs).
#[cfg(test)]
mod tests {
    use super::*;

    fn helps(entries: &[(&str, &str)]) -> BTreeMap<String, String> {
        entries
            .iter()
            .map(|(name, help)| ((*name).to_string(), (*help).to_string()))
            .collect()
    }

    const OK_SOURCE: &str = "fn ported(name: &str) {
    match name {
        // harness a -h
        // a — English
        //
        //     harness a [x]
        \"a\" => Some((x::description, x::main)),
        _ => None,
    }
}
";

    fn a_help() -> BTreeMap<String, String> {
        helps(&[("a", "a — English\n\n    harness a [x]\n")])
    }

    /// Passing example: a block that is a copy of the output, with an empty line written as `//` alone and an indented line
    /// kept.
    #[test]
    fn a_copy_of_the_output_passes() {
        assert_eq!(judge(OK_SOURCE, &[("a", true)], &a_help()), Vec::<String>::new());
    }

    /// Passing example: trailing spaces on a comment line and a trailing blank line of the output are not compared.
    #[test]
    fn trailing_spaces_and_blank_lines_are_ignored() {
        let source = OK_SOURCE.replace("// a — English", "// a — English   ");
        let output = helps(&[("a", "a — English\n\n    harness a [x]\n\n\n")]);
        assert_eq!(judge(&source, &[("a", true)], &output), Vec::<String>::new());
    }

    /// Failing examples: one character changed, a line missing, and a marker changed. Each reports the first line that
    /// differs.
    #[test]
    fn a_changed_comment_fails_with_the_first_difference() {
        let cases = [
            ("change 1 character", "// a — English", "// a — Englisp", "2 行目"),
            ("a line is missing", "        //     harness a [x]\n", "", "4 行目"),
            ("replace the marker", "// harness a -h", "// harness b -h", "1 行目"),
        ];
        for (label, from, to, line) in cases {
            let source = OK_SOURCE.replacen(from, to, 1);
            let problems = judge(&source, &[("a", true)], &a_help());
            assert_eq!(problems.len(), 1, "{label}: {problems:?}");
            assert!(problems[0].contains(line), "{label}: {}", problems[0]);
        }
    }

    /// Failing examples: a line with no comment, a name that is in the table but not in `ported()`, and a name in `ported()` that
    /// is not in the table.
    #[test]
    fn missing_and_unknown_lines_fail() {
        let bare =
            "fn ported(name: &str) {\n    match name {\n        \"a\" => Some((x::description, x::main)),\n    }\n}\n";
        let problems = judge(bare, &[("a", true)], &a_help());
        assert_eq!(problems.len(), 1);
        assert!(problems[0].contains("コメントが無い"), "{problems:?}");
        let problems = judge(OK_SOURCE, &[("a", true), ("b", true)], &a_help());
        assert_eq!(problems, vec![format!("{CLI_SOURCE}: b の行が ported() に無い")]);
        let problems = judge(OK_SOURCE, &[], &a_help());
        assert_eq!(problems.len(), 1);
        assert!(
            problems[0].contains("表（COMMANDS）の module と dev の下位コマンドに無い"),
            "{problems:?}"
        );
    }

    /// A developer subcommand has no copy: one that is there fails and `--write` removes it; a line without one passes.
    #[test]
    fn a_developer_subcommand_has_no_copy() {
        let names = [("a", false)];
        let problems = judge(OK_SOURCE, &names, &BTreeMap::new());
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("写しを置かない"), "{problems:?}");
        let fixed = rewrite(OK_SOURCE, &BTreeMap::new());
        assert!(!fixed.contains("harness a -h"), "{fixed}");
        assert_eq!(judge(&fixed, &names, &BTreeMap::new()), Vec::<String>::new());
    }

    /// Passing example: text outside `ported()` that looks like a line of it is not read.
    #[test]
    fn lines_outside_ported_are_not_read() {
        let source = format!("fn other() {{\n    \"z\" => Some((1, 2)),\n}}\n{OK_SOURCE}");
        assert_eq!(judge(&source, &[("a", true)], &a_help()), Vec::<String>::new());
    }

    /// The rewrite replaces a wrong block and adds a missing one, and after it the check passes; running it on the result
    /// changes nothing.
    #[test]
    fn rewrite_repairs_and_is_stable() {
        let two = helps(&[("a", "a — English\n\n    harness a [x]\n"), ("b", "b — en\n")]);
        let broken = OK_SOURCE.replace("// a — English", "// a — Englisp").replace(
            "        _ => None,",
            "        \"b\" => Some((y::description, y::main)),\n        _ => None,",
        );
        assert!(!judge(&broken, &[("a", true), ("b", true)], &two).is_empty());
        let fixed = rewrite(&broken, &two);
        assert_eq!(judge(&fixed, &[("a", true), ("b", true)], &two), Vec::<String>::new());
        assert_eq!(rewrite(&fixed, &two), fixed);
        assert!(
            fixed.contains("        // harness b -h\n        // b — en\n        \"b\" =>"),
            "{fixed}"
        );
    }
}
