//! Flags of pipeline commands, and operations that go outside and cannot be undone.
//!
//! Which flag is enforced on which command and what is irreversible differ for each repository, so the values are in
//! `[guard]` of `.config/agent-harness.toml` (this file holds neither script names nor paths). When a value is empty,
//! that rule does not apply. The rules themselves (for a pipeline whose default errs toward the accident side, an
//! omitted flag is also checked; irreversible publication is returned to the person as ask, not deny) are the same in
//! every repository, so they are placed here.
//!
//! Regular expressions written by the user (`pipeline_name_pattern` and `pipeline_path_pattern`) are read with Rust's
//! regex, and forms that cannot be read (lookbehind, lookahead, and backreferences) are treated as "not matching" (the
//! command goes through; →
//! docs/decisions/guard.md#guard-の正規表現の設定は-regex-crate-で読み読めない形は当たらない扱いにする).

use regex::Regex;

use super::common::{Guard, LAUNCHERS, RUNNERS, Verdict, has_flag, is_help};
use super::pipeline_read::{self, Reading};
use crate::config::value::Value;
use crate::msg;

/// Takes the value from both `--limit 10` and `--limit=10`. None if absent.
fn flag_value(seg: &[String], name: &str) -> Option<String> {
    let with_value = format!("{name}=");
    for (i, token) in seg.iter().enumerate() {
        if token == name && i + 1 < seg.len() {
            return Some(seg[i + 1].clone());
        }
        if let Some(value) = token.strip_prefix(&with_value) {
            return Some(value.to_string());
        }
    }
    None
}

/// The values of every occurrence of a flag, in either form (`--name value` and `--name=value`). A flag at the very end of
/// the segment has no value and gives none.
fn flag_values(seg: &[String], name: &str) -> Vec<String> {
    let with_value = format!("{name}=");
    let mut values = Vec::new();
    for (i, token) in seg.iter().enumerate() {
        if token == name && i + 1 < seg.len() {
            values.push(seg[i + 1].clone());
        } else if let Some(value) = token.strip_prefix(&with_value) {
            values.push(value.to_string());
        }
    }
    values
}

/// If the token is the name of a pipeline command itself (Python's `re.match`; matching at the head is enough), that
/// name.
fn matched_name(guard: &Guard, token: &str) -> Option<String> {
    let pattern = guard.text("PIPELINE_NAME_PATTERN");
    if pattern.is_empty() {
        return None;
    }
    let anchored = Regex::new(&format!("^(?:{pattern})")).ok()?;
    anchored.is_match(token).then(|| token.to_string())
}

/// If the token is the implementation path of a pipeline command, the corresponding name (`<group>` for the parent,
/// `<group>:<name>` for a child).
fn matched_path(guard: &Guard, token: &str) -> Option<String> {
    let pattern = guard.text("PIPELINE_PATH_PATTERN");
    if pattern.is_empty() {
        return None;
    }
    let found = Regex::new(&pattern).ok()?.captures(token)?;
    // A form with too few capture groups is treated as not matching (the command goes through).
    if found.len() < 3 {
        return None;
    }
    let part = |index: usize| found.get(index).map_or("None".to_string(), |m| m.as_str().to_string());
    let (group, script) = (part(1), part(2));
    Some(if script == guard.text("PIPELINE_PARENT_SCRIPT") {
        group
    } else {
        format!("{group}:{script}")
    })
}

/// The pipeline command a token names, by name or by implementation path.
fn named_command(guard: &Guard, token: &str) -> Option<String> {
    let not_empty = |name: &String| !name.is_empty();
    matched_name(guard, token)
        .filter(not_empty)
        .or_else(|| matched_path(guard, token).filter(not_empty))
}

/// Extracts the pipeline command name (the name of the configured group) from a segment. Only a segment that runs the
/// command counts (the script of `npm run`, the file of `node`, the program of `npx`); a segment that passes its name or
/// file to another tool does not. A form that is not understood is matched at any position, the safe side.
/// docs/decisions/guard.md#工程コマンドの規則は走らせる位置に在るときだけ当てる
fn pipeline_command(guard: &Guard, seg: &[String]) -> String {
    if seg.is_empty() || !LAUNCHERS.contains(&seg[0].as_str()) || is_help(seg) {
        return String::new();
    }
    let named = |token: &str| named_command(guard, token);
    match pipeline_read::read(seg, &named) {
        Reading::Command(name) => name,
        Reading::Clear => String::new(),
        Reading::Unknown => seg[1..].iter().find_map(|token| named(token)).unwrap_or_default(),
    }
}

fn check_pipeline_force(guard: &Guard, seg: &[String], cmd: &str) -> Verdict {
    for flag in guard.texts("FORCE_FLAGS") {
        if has_flag(seg, &flag) {
            return guard.deny(msg!(
                "guard.pipeline.force",
                "パイプラインのコマンドに `{flag}` を付けることは禁止{doc}（処理済みの結果を捨てて同じ処理を繰り返し、時間と費用がかかる）。\
                 `{flag}` を外して実行し、未処理の分だけを追加する。検出したコマンド: {cmd}",
                flag = flag,
                doc = guard.doc("limits"),
                cmd = cmd
            ));
        }
    }
    Ok(())
}

/// Python's `int(value) > max_items` (the value is a string of ASCII digits only).
fn exceeds(value: &str, max_items: &Value) -> bool {
    let Value::Int(max) = max_items else { return false };
    value.parse::<i128>().map_or(true, |number| number > i128::from(*max))
}

fn check_pipeline_limits(guard: &Guard, seg: &[String], cmd: &str) -> Verdict {
    let max_items = guard.cfg("MAX_ITEMS");
    let max_text = max_items.python_str();
    for flag in guard
        .entry("REQUIRED_LIMITS", cmd)
        .map_or_default(|value| value.items())
    {
        let flag = flag.python_str();
        // A flag with no entry in `SKIP_FOR_LIMIT` has no flag that replaces it.
        let skipped = guard
            .entry("SKIP_FOR_LIMIT", &flag)
            .is_some_and(|value| has_flag(seg, &value.python_str()));
        if has_flag(seg, &flag) || skipped {
            continue;
        }
        // With no maximum (0), the message does not name a maximum.
        return guard.deny(if max_items.truthy() {
            msg!(
                "guard.pipeline.limit_missing",
                "`{cmd}` は件数の上限 {max} 以内で実行する{doc}。`{flag}` が無いと、件数の多い既定値で実行される。`{flag} {max}` を付けて実行する。",
                cmd = cmd,
                max = max_text,
                doc = guard.doc("limits"),
                flag = flag
            )
        } else {
            msg!(
                "guard.pipeline.limit_missing_unset",
                "`{cmd}` は `{flag}` を付けて実行する{doc}。`{flag}` が無いと、意図より多い件数の既定値で実行されうる。\
                 件数を決め、`{flag}` を付けて実行する。",
                cmd = cmd,
                doc = guard.doc("limits"),
                flag = flag
            )
        });
    }
    if guard.strs("LIMIT_VALUE_EXEMPT").iter().any(|exempt| exempt == cmd) || !max_items.truthy() {
        return Ok(());
    }
    // Every occurrence of every limit flag is checked. A value that is not made of ASCII digits only (`1e9`, `0x10`,
    // `+5`, `$N`, empty) is denied because how the command reads it is not known here.
    for flag in guard.texts("LIMIT_FLAGS") {
        for value in flag_values(seg, &flag) {
            if value.is_empty() || !value.chars().all(|ch| ch.is_ascii_digit()) {
                return guard.deny(msg!(
                    "guard.pipeline.limit_unreadable",
                    "件数の上限のフラグの値は、ASCII の 10 進数の数字だけで書く{doc}（指数・16 進・符号・変数は、コマンドが何件と読むかを判定できないので止める）。\
                     `{flag}` に {max} 以下の数字を指定して実行する。検出: {cmd} {flag} {value}",
                    max = max_text,
                    doc = guard.doc("limits"),
                    cmd = cmd,
                    flag = flag,
                    value = value
                ));
            }
            if exceeds(&value, &max_items) {
                return guard.deny(msg!(
                    "guard.pipeline.limit_exceeded",
                    "件数の上限は {max}{doc}。`{flag}` を {max} 以下にして実行する。上限を変えるかどうかは、ユーザが決める。検出: {cmd} {flag} {value}",
                    max = max_text,
                    doc = guard.doc("limits"),
                    cmd = cmd,
                    flag = flag,
                    value = value
                ));
            }
        }
    }
    Ok(())
}

fn check_pipeline_grades(guard: &Guard, seg: &[String], cmd: &str) -> Verdict {
    let flag = guard.cfg("GRADES_FLAG");
    if !flag.truthy() || !guard.strs("GRADES_COMMANDS").iter().any(|name| name == cmd) {
        return Ok(());
    }
    let flag = flag.python_str();
    let allowed = guard.texts("ALLOWED_GRADES").join("/");
    let Some(value) = flag_value(seg, &flag) else {
        return guard.deny(msg!(
            "guard.pipeline.grades_missing",
            "開発中は `{flag}` に {allowed} のどれかだけを指定する{doc}。省略すると全区分を処理し、余分な時間と費用がかかる。`{flag}` を付けて実行する。\
             全区分を処理するかどうかは、ユーザが決める。検出したコマンド: {cmd}",
            flag = flag,
            allowed = allowed,
            doc = guard.doc("limits"),
            cmd = cmd
        ));
    };
    if !guard.strs("ALLOWED_GRADES").iter().any(|grade| grade == value.trim()) {
        return guard.deny(msg!(
            "guard.pipeline.grades_value",
            "開発中は `{flag}` に {allowed} のどれかだけを指定する{doc}。指定できる値にして実行する。全区分を処理するかどうかは、ユーザが決める。\
             検出: {cmd} {flag} {value}",
            flag = flag,
            allowed = allowed,
            doc = guard.doc("limits"),
            cmd = cmd,
            value = value
        ));
    }
    Ok(())
}

pub fn check_pipeline_flags(guard: &Guard, seg: &[String]) -> Verdict {
    let cmd = pipeline_command(guard, seg);
    if cmd.is_empty() {
        return Ok(());
    }
    check_pipeline_force(guard, seg, &cmd)?;
    check_pipeline_limits(guard, seg, &cmd)?;
    check_pipeline_grades(guard, seg, &cmd)
}

/// An operation that goes outside and cannot be undone is ask for Claude and deny for Codex.
pub fn check_irreversible(guard: &Guard, seg: &[String]) -> Verdict {
    if seg.first().is_some_and(|head| RUNNERS.contains(&head.as_str())) && !is_help(seg) && !has_flag(seg, "--dry-run")
    {
        let scripts = guard.strs("IRREVERSIBLE_SCRIPTS");
        if let Some(script) = seg
            .iter()
            .find(|token| scripts.contains(token))
            .filter(|script| !script.is_empty())
        {
            let targets = guard.cfg("IRREVERSIBLE_TARGETS");
            let where_to = if targets.truthy() {
                msg!(
                    "guard.pipeline.targets",
                    "（{targets}）",
                    targets = targets.python_str()
                )
            } else {
                String::new()
            };
            return guard.ask(msg!(
                "guard.pipeline.irreversible",
                "`{script}` は外部{targets}への操作で、投稿や公開は取り消せない{doc}。実行してよいか確認する。",
                script = script,
                targets = where_to,
                doc = guard.doc("post")
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hooks::guard::common::Decision;

    fn seg(text: &str) -> Vec<String> {
        text.split(' ').map(str::to_string).collect()
    }

    fn denied(verdict: Verdict) -> bool {
        matches!(verdict, Err(Decision::Deny(_)))
    }

    fn asked(verdict: Verdict) -> bool {
        matches!(verdict, Err(Decision::Ask(_)))
    }

    /// Only the name pattern is set, so the command name is the token itself.
    fn named(extra: &[(&str, Value)]) -> Guard {
        let mut values = vec![("PIPELINE_NAME_PATTERN", Value::str("pipe-[a-z]+"))];
        values.extend(extra.iter().map(|(key, value)| (*key, value.clone())));
        Guard::for_test(&values)
    }

    fn table(entries: &[(&str, Value)]) -> Value {
        Value::Table(
            entries
                .iter()
                .map(|(key, value)| (key.to_string(), value.clone()))
                .collect(),
        )
    }

    // Force flags. Failing: a configured flag in either form (`--force`, `--force=1`) on a pipeline command. Passing: the
    // same command without it, a longer flag that only starts with it, a command that is not a pipeline command, help,
    // and an empty setting.
    #[test]
    fn a_force_flag_is_denied_on_a_pipeline_command_only() {
        let guard = named(&[("FORCE_FLAGS", Value::strs(&["--force", "--regen"]))]);
        for line in [
            "npm run pipe-x --force",
            "npm run pipe-x --force=1",
            "npm run pipe-x -- --regen",
        ] {
            assert!(denied(check_pipeline_flags(&guard, &seg(line))), "{line}");
        }
        for line in [
            "npm run pipe-x",
            "npm run pipe-x --forced",
            "npm run build --force",
            "npm run pipe-x --force --help",
            "echo pipe-x --force",
        ] {
            assert!(!denied(check_pipeline_flags(&guard, &seg(line))), "{line}");
        }
        assert!(!denied(check_pipeline_flags(
            &named(&[]),
            &seg("npm run pipe-x --force")
        )));
    }

    fn limits() -> Guard {
        named(&[
            ("MAX_ITEMS", Value::Int(7)),
            ("LIMIT_FLAGS", Value::strs(&["--limit", "--check-limit"])),
            ("LIMIT_VALUE_EXEMPT", Value::strs(&["pipe-bulk"])),
            (
                "REQUIRED_LIMITS",
                table(&[
                    ("pipe-scan", Value::strs(&["--limit"])),
                    ("pipe-ship", Value::strs(&["--cap"])),
                ]),
            ),
            ("SKIP_FOR_LIMIT", table(&[("--limit", Value::str("--skip-limit"))])),
        ])
    }

    // A flag a command must carry. Failing: it is missing. Passing: it is present in either form, or the flag that
    // replaces it (`SKIP_FOR_LIMIT`) is present, or the command has no requirement.
    #[test]
    fn a_required_limit_flag_must_be_written() {
        let guard = limits();
        for line in [
            "npm run pipe-scan",
            "npm run pipe-scan --check-limit 3",
            "npm run pipe-ship --limit 3",
        ] {
            assert!(denied(check_pipeline_flags(&guard, &seg(line))), "{line}");
        }
        for line in [
            "npm run pipe-scan --limit 3",
            "npm run pipe-scan --limit=3",
            "npm run pipe-scan --skip-limit",
            "npm run pipe-ship --cap 3",
            "npm run pipe-other",
            "npm run pipe-scan --help",
        ] {
            assert!(!denied(check_pipeline_flags(&guard, &seg(line))), "{line}");
        }
        // The replacement flag is looked up per required flag: `--skip-limit` does not replace `--cap`.
        assert!(denied(check_pipeline_flags(
            &guard,
            &seg("npm run pipe-ship --skip-limit")
        )));
        // A flag with no entry in `SKIP_FOR_LIMIT` has no replacement at all: no made-up name (`--skip-nothing`) replaces it.
        for line in ["npm run pipe-ship --skip-nothing", "npm run pipe-scan --skip-nothing"] {
            assert!(denied(check_pipeline_flags(&guard, &seg(line))), "{line}");
        }
    }

    // With a maximum of 0 the forgotten required flag is still denied, and the message does not ask for `--limit 0`.
    // Passing: the flag is written, or its replacement is.
    #[test]
    fn a_required_limit_flag_is_denied_without_a_maximum_too() {
        let guard = named(&[
            ("MAX_ITEMS", Value::Int(0)),
            ("REQUIRED_LIMITS", table(&[("pipe-scan", Value::strs(&["--limit"]))])),
            ("SKIP_FOR_LIMIT", table(&[("--limit", Value::str("--skip-limit"))])),
        ]);
        match check_pipeline_flags(&guard, &seg("npm run pipe-scan")) {
            Err(Decision::Deny(reason)) => {
                assert!(reason.contains("--limit"), "{reason}");
                assert!(!reason.contains("--limit 0"), "{reason}");
            }
            other => panic!("not denied: {other:?}"),
        }
        for line in ["npm run pipe-scan --limit 3", "npm run pipe-scan --skip-limit"] {
            assert!(!denied(check_pipeline_flags(&guard, &seg(line))), "{line}");
        }
    }

    // The value of a limit flag. Failing: above the maximum, in either form and for any configured flag, including a number
    // too long for any integer type and an occurrence after a value within the maximum; a value that is not made of ASCII
    // digits only (the command may read it as a larger number). Passing: the maximum itself, leading zeros, a flag with no
    // value at the end, a command exempt from the value check (including a value that is not digits), and a maximum of 0
    // (the rule is off).
    #[test]
    fn a_limit_value_above_the_maximum_is_denied() {
        let guard = limits();
        let too_long = format!("npm run pipe-other --limit {}", "9".repeat(60));
        for line in [
            "npm run pipe-other --limit 8",
            "npm run pipe-other --limit=8",
            "npm run pipe-other --check-limit 100",
            "npm run pipe-scan --limit 100",
            "npm run pipe-other --limit 3 --limit 100",
            "npm run pipe-other --limit=3 --check-limit 100",
            too_long.as_str(),
        ] {
            assert!(denied(check_pipeline_flags(&guard, &seg(line))), "{line}");
        }
        for line in [
            "npm run pipe-other --limit 7",
            "npm run pipe-other --limit=7",
            "npm run pipe-other --limit",
            "npm run pipe-other --limit 3 --limit 4",
            "npm run pipe-other --limit 007",
            "npm run pipe-bulk --limit 100",
            "npm run pipe-bulk --limit abc",
        ] {
            assert!(!denied(check_pipeline_flags(&guard, &seg(line))), "{line}");
        }
        for value in ["1e9", "0x7fffffff", "abc", "+5", "-1", "$N", "1.5", "\"\"", "--dry-run"] {
            let line = format!("npm run pipe-other --limit {value}");
            assert!(denied(check_pipeline_flags(&guard, &seg(&line))), "{line}");
        }
        for line in ["npm run pipe-other --limit=1e9", "npm run pipe-other --limit="] {
            assert!(denied(check_pipeline_flags(&guard, &seg(line))), "{line}");
        }
        let off = named(&[("MAX_ITEMS", Value::Int(0)), ("LIMIT_FLAGS", Value::strs(&["--limit"]))]);
        for line in ["npm run pipe-other --limit 100", "npm run pipe-other --limit abc"] {
            assert!(!denied(check_pipeline_flags(&off, &seg(line))), "{line}");
        }
    }

    fn grades() -> Guard {
        named(&[
            ("GRADES_FLAG", Value::str("--grade")),
            ("GRADES_COMMANDS", Value::strs(&["pipe-write"])),
            ("ALLOWED_GRADES", Value::strs(&["g1", "g2"])),
        ])
    }

    // The flag that narrows the target. Failing: it is missing, or its value is outside the allowed ones. Passing: an
    // allowed value in either form, a command that is not listed, and an unset flag name (the rule is off).
    #[test]
    fn the_flag_that_narrows_the_target_is_required_with_an_allowed_value() {
        let guard = grades();
        for line in [
            "npm run pipe-write",
            "npm run pipe-write --grade g3",
            "npm run pipe-write --grade=g3",
            "npm run pipe-write --grade g1x",
        ] {
            assert!(denied(check_pipeline_flags(&guard, &seg(line))), "{line}");
        }
        for line in [
            "npm run pipe-write --grade g1",
            "npm run pipe-write --grade=g2",
            "npm run pipe-other",
            "npm run pipe-write --help",
        ] {
            assert!(!denied(check_pipeline_flags(&guard, &seg(line))), "{line}");
        }
        let off = named(&[
            ("GRADES_COMMANDS", Value::strs(&["pipe-write"])),
            ("ALLOWED_GRADES", Value::strs(&["g1"])),
        ]);
        assert!(!denied(check_pipeline_flags(&off, &seg("npm run pipe-write"))));
    }

    // Which token names the command. Failing: a token at the head of which the name pattern matches, or a path the path
    // pattern matches; the parent script of a group is the group alone and the others are `<group>:<script>`. Passing: a
    // token the name pattern matches only in the middle, a path with too few capture groups, a pattern the regex crate
    // cannot read (the command goes through), and a program that is not a launcher.
    #[test]
    fn the_command_name_comes_from_the_name_pattern_or_the_path_pattern() {
        let by_path = |pattern: &str| {
            Guard::for_test(&[
                ("PIPELINE_PATH_PATTERN", Value::str(pattern)),
                ("PIPELINE_PARENT_SCRIPT", Value::str("index")),
                ("FORCE_FLAGS", Value::strs(&["--force"])),
                (
                    "REQUIRED_LIMITS",
                    table(&[
                        ("pipe", Value::strs(&["--parent"])),
                        ("pipe:scan", Value::strs(&["--child"])),
                    ]),
                ),
            ])
        };
        let guard = by_path(r"scripts/([a-z]+)/([a-z]+)\.ts");
        assert_eq!(pipeline_command(&guard, &seg("npx tsx scripts/pipe/index.ts")), "pipe");
        assert_eq!(
            pipeline_command(&guard, &seg("npx tsx scripts/pipe/scan.ts")),
            "pipe:scan"
        );
        assert!(denied(check_pipeline_flags(
            &guard,
            &seg("npx tsx scripts/pipe/index.ts")
        )));
        assert!(denied(check_pipeline_flags(
            &guard,
            &seg("npx tsx scripts/pipe/scan.ts")
        )));
        assert!(!denied(check_pipeline_flags(
            &guard,
            &seg("npx tsx scripts/pipe/index.ts --parent 1")
        )));
        assert!(!denied(check_pipeline_flags(
            &guard,
            &seg("npx tsx scripts/pipe/scan.ts --child 1")
        )));
        assert!(denied(check_pipeline_flags(
            &guard,
            &seg("npx tsx scripts/pipe/other.ts --force")
        )));
        assert!(!denied(check_pipeline_flags(
            &guard,
            &seg("cat scripts/pipe/other.ts --force")
        )));

        let one_group = by_path(r"scripts/([a-z]+)/");
        assert_eq!(pipeline_command(&one_group, &seg("npx tsx scripts/pipe/scan.ts")), "");
        assert!(!denied(check_pipeline_flags(
            &one_group,
            &seg("npx tsx scripts/pipe/scan.ts --force")
        )));
        let unreadable = by_path(r"scripts/(?=x)([a-z]+)/([a-z]+)");
        assert!(!denied(check_pipeline_flags(
            &unreadable,
            &seg("npx tsx scripts/xpipe/scan.ts --force")
        )));

        let named = named(&[("FORCE_FLAGS", Value::strs(&["--force"]))]);
        assert!(denied(check_pipeline_flags(&named, &seg("npm run pipe-x --force"))));
        assert!(!denied(check_pipeline_flags(&named, &seg("npm run my-pipe-x --force"))));
        let lookahead = Guard::for_test(&[
            ("PIPELINE_NAME_PATTERN", Value::str("(?=pipe)pipe-[a-z]+")),
            ("FORCE_FLAGS", Value::strs(&["--force"])),
        ]);
        assert!(!denied(check_pipeline_flags(
            &lookahead,
            &seg("npm run pipe-x --force")
        )));
    }

    fn publishing() -> Guard {
        Guard::for_test(&[
            ("IRREVERSIBLE_SCRIPTS", Value::strs(&["publish", ""])),
            ("IRREVERSIBLE_TARGETS", Value::str("SNS")),
        ])
    }

    // Publication that cannot be undone. Failing: a runner is given the configured script. Passing: help, `--dry-run`,
    // a program that is not a runner, a script that is not listed, and an empty setting. Codex does not handle ask, so the
    // same command is deny there.
    #[test]
    fn publishing_is_asked_about_and_denied_for_codex() {
        let guard = publishing();
        for line in ["npm run publish", "mise exec -- npm run publish", "bun publish --yes"] {
            assert!(asked(check_irreversible(&guard, &seg(line))), "{line}");
        }
        for line in [
            "npm run publish --dry-run",
            "npm run publish --help",
            "npm run publish -h",
            "echo publish",
            "git log publish",
            "npm run build",
        ] {
            assert!(check_irreversible(&guard, &seg(line)).is_ok(), "{line}");
        }
        // An empty entry in the list does not make an empty argument a script.
        assert!(check_irreversible(&guard, &["npm".to_string(), String::new()]).is_ok());
        let mut codex = publishing();
        codex.agent = "codex".to_string();
        assert!(denied(check_irreversible(&codex, &seg("npm run publish"))));
        assert!(check_irreversible(&Guard::for_test(&[]), &seg("npm run publish")).is_ok());
    }
}
