//! `command-forms`: checks that the command forms written in backticks in the role prompts and the skills (and their English
//! translations) exist in the CLI: the subcommand, the verb and the flags. What it compares with is the `-h` output of each
//! subcommand, the source of truth of the description that the other checks (`help-comments`, `commands-doc`) already read;
//! no second list of names is kept (→ docs/decisions/docs-checks.md#役割文と-skill-に書いたコマンドの形は--h-の出力と照らし食い違いは-command-forms-が止める).
//!
//! The rule of a form: a span between a pair of backticks (outside fenced code) that starts with `harness`,
//! `src/agents_harness/bin/bootstrap` or `.agents/harness/bin/bootstrap` followed by a space. Before reading, the placeholders are
//! dropped: `<…>`, a quoted `"…"` and `…`, and the brackets `[` `]` themselves (what is inside them is read). The first word is the subcommand (a form that has a placeholder there, or a flag, is
//! not read further); the next word is the verb if it is a bare lowercase word; every word that starts with `-` is a flag (a
//! `=value` is cut off). The words after a flag are values and are not read. `-h` and `--help` always pass.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use regex::Regex;

use crate::cli::COMMANDS;
use crate::i18n::Lang;
use crate::markdown::fence_step;
use crate::msg;
use crate::role;

use super::help_output::{help_exe, help_outputs};

/// The description for `command-forms -h`.
pub fn description() -> String {
    msg!(
        "command_forms.help",
        "役割プロンプトと skill に書いたコマンドの形（サブコマンド・動詞・フラグ）が、-h の出力にあるかをチェックする。

    harness command-forms

読む文書:
- src/agents_harness/prompts/*.md と src/agents_harness/skills/*/SKILL.md。
- それぞれの英語の訳（src/agents_harness/locales/en/ の下）。
- src/agents_harness/docs/ の文書と、派生リポジトリにコピーする seed は読まない。

コマンドの形として読むもの:
- コードブロックの外で、バッククォートで囲んだもの。
- harness・src/agents_harness/bin/bootstrap・.agents/harness/bin/bootstrap のどれかに、空白と語が続くもの。
- <…>・\"…\"・… は読み飛ばす。[ ] は括弧の文字だけを読み飛ばし、中身は読む。

チェックする内容:
- 最初の語がサブコマンドの名前であること。
- 次の語が小文字の語なら動詞として扱い、そのサブコマンドの -h の出力にあること。
- - で始まる語はフラグとして扱い、そのサブコマンドの -h の出力にあること。= より後の値と、後ろに続く語は読まない。-h と --help は常に通す。
- -h の出力は、この実行ファイルを英語と日本語で実行して読む。フラグがその動詞のものかはチェックしない。

出力は、成功ならコマンドの形の数。問題があれば、ファイル・行・形・理由。

終了コード:
    0  すべてのコマンドの形が -h の出力にある
    1  -h の出力に無い名前がある、または文書か -h の出力を読めない
    2  引数の誤り、ハーネスのリポジトリでない

詳細は {ref:docs/development.md#commit-前のチェック}。"
    )
}

const USAGE: &str = "使い方: command-forms";

/// The command prefixes that start a form.
const PREFIXES: [&str; 3] = [
    "harness",
    "src/agents_harness/bin/bootstrap",
    ".agents/harness/bin/bootstrap",
];

/// One command form read from a document.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Form {
    pub sub: String,
    pub verb: Option<String>,
    pub flags: Vec<String>,
}

/// The spans between a pair of backticks, with the line number from 1. Fenced code and a line with an odd number of backticks are
/// left out.
pub(super) fn spans(text: &str) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    let mut fence = None;
    for (index, line) in text.lines().enumerate() {
        if fence_step(line, &mut fence) || fence.is_some() {
            continue;
        }
        if line.matches('`').count() % 2 != 0 {
            continue;
        }
        for (at, part) in line.split('`').enumerate() {
            if at % 2 == 1 && !part.is_empty() {
                found.push((index + 1, part.to_string()));
            }
        }
    }
    found
}

/// The span without the prefix of the command, None when it is not a command form.
fn after_prefix(span: &str) -> Option<&str> {
    PREFIXES
        .iter()
        .find_map(|prefix| span.strip_prefix(prefix)?.strip_prefix(' '))
}

/// The form a span holds. None when it is not a form, or when the subcommand is a placeholder or a flag.
pub(super) fn parse_form(span: &str) -> Option<Form> {
    let rest = after_prefix(span)?;
    let dropped = Regex::new(r#"<[^>]*>|"[^"]*"|…"#).expect("regex");
    let rest = dropped.replace_all(rest, " ");
    let rest = rest.replace(['[', ']'], " ");
    let mut words = rest.split_whitespace();
    let word = Regex::new(r"^[a-z][a-z0-9-]*$").expect("regex");
    let sub = words.next().filter(|w| word.is_match(w))?;
    let mut rest: Vec<&str> = words.collect();
    let verb = match rest.first() {
        Some(first) if word.is_match(first) => Some(rest.remove(0).to_string()),
        _ => None,
    };
    let flags = rest
        .into_iter()
        .filter(|w| w.starts_with('-') && !matches!(*w, "-h" | "--help"))
        .map(|w| w.split('=').next().unwrap_or(w).to_string())
        .collect();
    Some(Form {
        sub: sub.to_string(),
        verb,
        flags,
    })
}

/// The words of a `-h` output: runs of letters, digits, `_` and `-`.
pub(super) fn words(output: &str) -> BTreeSet<String> {
    output
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// The reasons the form does not exist in the CLI. `known` is the names of the table; `helps` the words of each subcommand's `-h`.
pub(super) fn reasons(form: &Form, known: &BTreeSet<&str>, helps: &BTreeMap<String, BTreeSet<String>>) -> Vec<String> {
    if !known.contains(form.sub.as_str()) {
        return vec![msg!(
            "command_forms.no_subcommand",
            "サブコマンド {sub} が無い",
            sub = form.sub
        )];
    }
    let Some(help) = helps.get(&form.sub) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(verb) = form.verb.as_ref().filter(|verb| !help.contains(*verb)) {
        out.push(msg!(
            "command_forms.no_verb",
            "{sub} の -h に動詞 {verb} が無い",
            sub = form.sub,
            verb = verb
        ));
    }
    for flag in form.flags.iter().filter(|flag| !help.contains(*flag)) {
        out.push(msg!(
            "command_forms.no_flag",
            "{sub} の -h にフラグ {flag} が無い",
            sub = form.sub,
            flag = flag
        ));
    }
    out
}

/// The documents read, from the repository root: the role prompts and the skills, and their English translations.
fn documents(root: &Path) -> Vec<String> {
    let base = "src/agents_harness";
    let mut found = Vec::new();
    for lang_dir in [base.to_string(), format!("{base}/locales/en")] {
        for prompt in role::ALL {
            found.push(format!("{lang_dir}/prompts/{prompt}.md"));
        }
        if let Ok(entries) = std::fs::read_dir(root.join(&lang_dir).join("skills")) {
            let mut names: Vec<String> = entries
                .flatten()
                .filter(|e| e.path().join("SKILL.md").is_file())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();
            found.extend(
                names
                    .into_iter()
                    .map(|name| format!("{lang_dir}/skills/{name}/SKILL.md")),
            );
        }
    }
    found.retain(|rel| root.join(rel).is_file());
    found
}

/// The words of the `-h` output (English and Japanese together) of each subcommand in `subs`.
fn collect_helps(root: &Path, subs: &BTreeSet<String>) -> Result<BTreeMap<String, BTreeSet<String>>, String> {
    let exe = help_exe()?;
    let names: Vec<&String> = subs.iter().collect();
    let jobs: Vec<(Vec<&str>, Lang)> = names
        .iter()
        .flat_map(|name| [Lang::En, Lang::Ja].map(|lang| (vec![name.as_str(), "-h"], lang)))
        .collect();
    let jobs: Vec<(&[&str], Lang)> = jobs.iter().map(|(args, lang)| (args.as_slice(), *lang)).collect();
    let outputs = help_outputs(&exe, root, &jobs)?;
    let mut helps: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (pair, name) in outputs.chunks(2).zip(&names) {
        helps.insert((*name).clone(), pair.iter().flat_map(|out| words(out)).collect());
    }
    Ok(helps)
}

/// The problems of the documents under `root`, as lines, and the number of forms read.
fn scan(root: &Path) -> Result<(Vec<String>, usize), String> {
    let known: BTreeSet<&str> = COMMANDS.iter().map(|command| command.name).collect();
    let mut forms: Vec<(String, usize, String, Form)> = Vec::new();
    for rel in documents(root) {
        let text = std::fs::read_to_string(root.join(&rel)).map_err(|e| format!("{rel} を読めない: {e}"))?;
        for (line, span) in spans(&text) {
            if let Some(form) = parse_form(&span) {
                forms.push((rel.clone(), line, span, form));
            }
        }
    }
    let subs: BTreeSet<String> = forms
        .iter()
        .map(|(_, _, _, form)| form.sub.clone())
        .filter(|sub| known.contains(sub.as_str()))
        .collect();
    let helps = collect_helps(root, &subs)?;
    let mut problems = Vec::new();
    for (rel, line, span, form) in &forms {
        for reason in reasons(form, &known, &helps) {
            problems.push(format!("  {rel}:{line}  `{span}`: {reason}"));
        }
    }
    Ok((problems, forms.len()))
}

/// Entry point of `command-forms`.
pub fn main(args: &[String]) -> i32 {
    let ((), root) = match super::harness_entry(args, |args| args.is_empty().then_some(()), USAGE) {
        Ok(entry) => entry,
        Err(code) => return code,
    };
    match scan(root) {
        Err(why) => {
            eprintln!("command-forms: {why}");
            1
        }
        Ok((problems, count)) if problems.is_empty() => {
            println!(
                "{}",
                msg!(
                    "command_forms.ok",
                    "コマンドの形 {count} 個が、CLI の -h にある名前だけで書かれている",
                    count = count
                )
            );
            0
        }
        Ok((problems, count)) => {
            eprintln!(
                "{}",
                msg!(
                    "command_forms.headline",
                    "コマンドの形 {count} 個のうち {n} 件が、CLI の -h に無い名前を書いている",
                    count = count,
                    n = problems.len()
                )
            );
            for line in problems {
                eprintln!("{line}");
            }
            1
        }
    }
}

/// The decision table (a set of functions).
#[cfg(test)]
mod tests {
    use super::*;

    /// Fences are read as the shared reading does. Failing example: a span inside a `~~~` fence is not read. Passing example: a span after a
    /// 4-backtick fence closed by 4 backticks is read, and one inside a 4-backtick fence holding a 3-backtick line is not.
    #[test]
    fn spans_skip_every_fence_the_shared_reading_skips() {
        assert!(spans("~~~\n`harness foo`\n~~~\n").is_empty());
        assert!(spans("````\n```\n`harness foo`\n````\n").is_empty());
        assert_eq!(
            spans("````\nx\n````\n`harness foo`\n"),
            [(4, "harness foo".to_string())]
        );
    }

    fn form(span: &str) -> Form {
        parse_form(span).unwrap_or_else(|| panic!("cannot be read as a form: {span}"))
    }

    fn judged(span: &str) -> Vec<String> {
        let known: BTreeSet<&str> = ["tasks", "workers", "restart"].into_iter().collect();
        let mut helps = BTreeMap::new();
        helps.insert(
            "tasks".to_string(),
            words("harness tasks report <Issue> [--summary <1 行>] [--check]\nharness tasks list [--json]"),
        );
        helps.insert(
            "workers".to_string(),
            words("harness workers set --worker <番号> [--model <名前>]"),
        );
        helps.insert("restart".to_string(), words("harness restart --status"));
        reasons(&form(span), &known, &helps)
    }

    /// Failing examples: a subcommand that is not in the table, a verb that `-h` does not show, a flag that `-h` does not show, and a
    /// renamed flag.
    #[test]
    fn a_missing_subcommand_verb_or_flag_is_a_problem() {
        assert_eq!(judged("harness nosuch list").len(), 1);
        assert_eq!(judged("harness tasks reprt <Issue 番号>").len(), 1);
        assert_eq!(judged("harness tasks report <Issue 番号> --nosuch").len(), 1);
        assert_eq!(judged("harness tasks report <Issue 番号> --sumary \"…\"").len(), 1);
        assert_eq!(
            judged("src/agents_harness/bin/bootstrap workers set --worker <番号> --effort <段階>").len(),
            1
        );
    }

    /// Passing examples: forms that exist, the placeholders, a value after a flag, `--help`, and a form that stops at a placeholder.
    #[test]
    fn existing_forms_placeholders_values_and_help_pass() {
        assert!(judged("harness tasks report <Issue 番号> --summary \"…\"").is_empty());
        assert!(judged("harness tasks list").is_empty());
        assert!(judged("harness tasks report [<Issue>] [--summary <1 行>] [--check]").is_empty());
        assert!(judged("src/agents_harness/bin/bootstrap workers set --worker 3 --model sonnet").is_empty());
        assert!(judged("harness restart --status").is_empty());
        assert!(judged("harness tasks --help").is_empty());
        assert!(judged("harness tasks report --summary=\"…\"").is_empty());
    }

    /// What is not a form: another command, a placeholder as the subcommand, a prose word, a flag alone, fenced code and an odd
    /// number of backticks.
    #[test]
    fn what_is_not_a_form_is_not_read() {
        assert_eq!(parse_form("git status"), None);
        assert_eq!(parse_form("harness"), None);
        assert_eq!(parse_form("harness <下位コマンド> --help"), None);
        assert_eq!(parse_form("harness -h"), None);
        assert_eq!(parse_form("harness の設定"), None);
        let text = "`harness a b` と `src/agents_harness/bin/bootstrap x`\n```\n`harness c`\n```\n`harness d\n";
        let spans: Vec<String> = spans(text).into_iter().map(|(_, span)| span).collect();
        assert_eq!(spans, ["harness a b", "src/agents_harness/bin/bootstrap x"]);
        assert_eq!(form("harness message read <id>").verb.as_deref(), Some("read"));
        assert_eq!(
            form("harness workers set --worker <番号> [--model <名前>]").flags,
            ["--worker", "--model"]
        );
    }
}
