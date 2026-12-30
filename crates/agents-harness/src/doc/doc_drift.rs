//! Co-change drift between a section of a document and the code that the section references (`harness drift`). Outputs
//! candidates in the order to reread. It is not part of the checks before a commit (→
//! src/agents_harness/docs/documentation.md#定期精査で-commit-を止めるのは識別子だけ).

use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use super::adr_rules;
use super::common;
use super::slug;
use crate::config;
use crate::config::value::Value;
use crate::delivery;
use crate::doc::exemptions;
use crate::languages;
use crate::msg;
use crate::process;

/// The description shown by `<subcommand> --help`.
pub fn description() -> String {
    msg!(
        "drift.help",
        "文書の節を、その節が参照するコードだけが変わった回数の多い順に出力する。読み直す順を決めるために使う。

    harness drift [--min 20] [--top 25]

数えるもの:
- 節がバッククォートで参照するコードを変えた commit のうち、その節の文書を変えなかったものの数。内容が古くなった証拠ではなく、古くなる機会の数。
- 文書は追跡している .md で、`[docs.exempt]` の系統、ハーネスが配ったファイル、ADR は対象にしない。節は `#` から `###` の見出しで区切る。
- コードは、拡張子が `[docs] drift_extensions` にある追跡ファイル。`[docs] drift_exclude` の接頭辞で始まるものは数えない。
- 率ではなく回数で読む。文書を別の commit で直す運用では、率が 100% になる。参照するパスが多い節ほど上位になる。
- [docs] enabled = false なら何もチェックしない。

オプション:
    --min 20  回数がこれ以上の節だけを出力する
    --top 25  出力する節の数

終了コード:
    0  出力した（該当する節が無いときも）、または [docs] enabled = false
    2  知らないフラグ、余分な引数

詳しくは {ref:src/agents_harness/docs/documentation.md#定期精査で-commit-を止めるのは識別子だけ} を参照。"
    )
}

/// The separators of sections (`#` is the main one. Looking at `##` only would make a whole file one section).
static HEADING: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^#{1,3} ").unwrap());
static HASHES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^#+ ").unwrap());
/// A token inside backticks that contains no whitespace.
static INLINE_CODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"`([^`\s\x1c-\x1f]+)`").unwrap());
/// The form `{a,b}.ts`.
static BRACE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(.*)\{([^}]+)\}(.*)$").unwrap());

/// A section (the heading text, the line number, and the lines of the body).
pub struct Section {
    pub title: String,
    pub line: usize,
    pub body: Vec<String>,
}

/// Splits into sections by `#` / `##` / `###`. The heading line goes into the body of the next section. `(top)` is only
/// the part before the first heading. A line inside a code fence is not a heading (the same reading of fences as the
/// other document checks, `slug::fence_step`), but it stays in the body of the section.
fn sections_of(markdown: &str) -> Vec<Section> {
    let mut out = Vec::new();
    let mut current = Section {
        title: msg!("drift.head_section", "(先頭)"),
        line: 1,
        body: Vec::new(),
    };
    let mut fence = None;
    for (index, line) in markdown.split('\n').enumerate() {
        let fence_line = slug::fence_step(line, &mut fence);
        if !fence_line && fence.is_none() && HEADING.is_match(line) {
            let title = crate::pytext::strip(&HASHES.replace(line, "")).to_string();
            out.push(std::mem::replace(
                &mut current,
                Section {
                    title,
                    line: index + 1,
                    body: Vec::new(),
                },
            ));
        }
        current.body.push(line.to_string());
    }
    out.push(current);
    out
}

/// From the body of a section, picks up the paths of code that is tracked and exists. `{a,b}.ts` is expanded.
fn code_paths_in(text: &str, tracked: &BTreeSet<String>, extensions: &[String], excluded: &[String]) -> Vec<String> {
    let mut found = Vec::new();
    let mut seen = BTreeSet::new();
    for matched in INLINE_CODE.captures_iter(text) {
        let raw = matched[1].strip_prefix("./").unwrap_or(&matched[1]);
        let candidates: Vec<String> = match BRACE.captures(raw) {
            Some(brace) => brace[2]
                .split(',')
                .map(|part| format!("{}{part}{}", &brace[1], &brace[3]))
                .collect(),
            None => vec![raw.to_string()],
        };
        for candidate in candidates {
            if seen.contains(&candidate) || !tracked.contains(&candidate) {
                continue;
            }
            let suffix = Path::new(&candidate)
                .extension()
                .map_or_default(|ext| ext.to_string_lossy().into_owned());
            if !extensions.contains(&suffix) || excluded.iter().any(|prefix| candidate.starts_with(prefix.as_str())) {
                continue;
            }
            seen.insert(candidate.clone());
            found.push(candidate);
        }
    }
    found
}

fn git_lines(args: &[&str]) -> Vec<String> {
    match process::git::git(args, common::root(), 120) {
        Some(done) if done.success() => done
            .stdout
            .split('\n')
            .filter(|line| !line.is_empty())
            .map(str::to_string)
            .collect(),
        _ => Vec::new(),
    }
}

/// The commits that touched that path (the history before a rename is also counted). `git log` runs only once per path.
fn commits_of<'a>(cache: &'a mut HashMap<String, BTreeSet<String>>, rel: &str) -> &'a BTreeSet<String> {
    cache.entry(rel.to_string()).or_insert_with(|| {
        git_lines(&["log", "--follow", "--no-show-signature", "--format=%H", "--", rel])
            .into_iter()
            .collect()
    })
}

/// The documents to scan. The targets of `[docs]` minus ADRs.
pub fn target_docs(values: &[(String, Value)]) -> Vec<String> {
    let adr = format!("{}/", adr_rules::adr_dir(values));
    common::target_docs(values)
        .into_iter()
        .filter(|rel| !rel.starts_with(&adr))
        .collect()
}

/// One row (the document, the line, the heading, the referenced path, the number of times the document was not fixed,
/// the number of times the code was touched).
pub struct Row {
    pub doc: String,
    pub line: usize,
    pub title: String,
    pub paths: Vec<String>,
    pub missed: usize,
    pub total: usize,
}

fn drift_rows(docs: &[String], values: &[(String, Value)], minimum: i64) -> Vec<Row> {
    let tracked: BTreeSet<String> = languages::split_tracked(common::root(), &[], 120)
        .map_or_default(|(readable, _)| readable.into_iter().collect());
    let extensions = config::typed::texts(values, "DRIFT_EXTENSIONS");
    let excluded = config::typed::texts(values, "DRIFT_EXCLUDE");
    let mut cache = HashMap::new();
    let mut rows = Vec::new();
    for doc in docs {
        let Some(body) = common::read_text(&common::root().join(doc)) else {
            continue;
        };
        let doc_commits = commits_of(&mut cache, doc).clone();
        for section in sections_of(&body) {
            let paths = code_paths_in(&section.body.join("\n"), &tracked, &extensions, &excluded);
            if paths.is_empty() {
                continue;
            }
            let mut code_commits = BTreeSet::new();
            for path in &paths {
                code_commits.extend(commits_of(&mut cache, path).iter().cloned());
            }
            let missed = code_commits.difference(&doc_commits).count();
            if missed as i64 >= minimum {
                rows.push(Row {
                    doc: doc.clone(),
                    line: section.line,
                    title: section.title,
                    paths,
                    missed,
                    total: code_commits.len(),
                });
            }
        }
    }
    rows.sort_by_key(|row| std::cmp::Reverse(row.missed));
    rows
}

/// The number of `--<name> N` (`fallback` if absent or unreadable).
fn number_arg(args: &[String], name: &str, fallback: i64) -> i64 {
    let flag = format!("--{name}");
    let Some(at) = args.iter().position(|arg| *arg == flag) else {
        return fallback;
    };
    args.get(at + 1)
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or(fallback)
}

pub fn main(args: &[String]) -> i32 {
    if let Some(code) = crate::args::refuse_args("drift", args) {
        return code;
    }
    common::reset();
    let minimum = number_arg(args, "min", 20);
    let top = number_arg(args, "top", 25);
    let values = common::settings();
    if !config::typed::truthy(&values, "ENABLED") {
        println!("{}", common::nothing_checked_text());
        return 0;
    }
    let docs = target_docs(&values);
    let rows = drift_rows(&docs, &values, minimum);
    println!(
        "{}",
        msg!(
            "drift.head",
            "コードだけが変わった回数の多い節（読み直す順の候補）
節が参照するコードを変えた commit のうち、その節の文書を変えなかったものの数。
内容が古くなった証拠ではなく、古くなる機会の数。--min {minimum} 以上を {count} 件まで。",
            minimum = minimum,
            count = top
        )
    );
    println!();
    // Python's `rows[:top]` (a negative number counts from the end).
    let shown = if top >= 0 {
        (top as usize).min(rows.len())
    } else {
        rows.len().saturating_sub(top.unsigned_abs() as usize)
    };
    for row in &rows[..shown] {
        println!(
            "{:>5} / {:<5} {}",
            row.missed,
            row.total,
            msg!(
                "drift.row",
                "{doc}:{line}  {title}  (参照パス {count} 件)",
                doc = row.doc,
                line = row.line,
                title = row.title,
                count = row.paths.len()
            )
        );
    }
    println!();
    println!(
        "{}",
        msg!(
            "drift.summary",
            "該当 {sections} 節 / 対象 {docs} 文書{delivered}{unreadable}",
            sections = rows.len(),
            docs = docs.len(),
            delivered = delivery::tree::delivered_note(),
            unreadable = common::unreadable_note()
        )
    );
    for note in exemptions::notes(&values, &exemptions::LEFT_OUT) {
        println!("  {note}");
    }
    0
}

/// The decision table (a set of functions). The set with the cut-off by threshold and the document whose name was
/// changed is held by tests/doc_drift.rs.
#[cfg(test)]
mod tests {
    use super::*;

    /// The expected sequence of (title, line).
    type Expected<'a> = &'a [(&'a str, usize)];

    #[test]
    fn sections() {
        let cases: &[(Expected, &str, &str)] = &[
            (
                &[("(先頭)", 1), ("A", 1)],
                "# A\n\n本文。\n",
                "starts with a heading (the leading section remains empty)",
            ),
            (
                &[("(先頭)", 1), ("A", 3)],
                "前書き。\n\n# A\n\n本文。\n",
                "there is text before the heading",
            ),
            (
                &[("(先頭)", 1), ("A", 1), ("B", 3)],
                "# A\n\n# B\n",
                "a document with only `#`",
            ),
            (
                &[("(先頭)", 1), ("A", 1), ("B", 3), ("C", 5)],
                "# A\n\n## B\n\n### C\n",
                "`#`, `##` and `###` mixed",
            ),
            (
                &[("(先頭)", 1), ("A", 1)],
                "# A\n\n#### D は節にしない\n",
                "`####` and deeper do not split sections",
            ),
            (&[("(先頭)", 1)], "本文だけ。\n", "no heading"),
            (
                &[("(先頭)", 1), ("A", 1)],
                "# A\n\n```bash\n# コメント\n## これも\n```\n\n本文。\n",
                "a `#` line inside a ``` block is not a section",
            ),
            (
                &[("(先頭)", 1), ("A", 1)],
                "# A\n\n~~~\n# コメント\n~~~\n",
                "a `#` line inside a `~~~` block is not a section either",
            ),
            (
                &[("(先頭)", 1), ("A", 1), ("B", 7)],
                "# A\n\n```\n# コメント\n```\n\n# B\n",
                "a heading after the block is closed is a section as before",
            ),
            (
                &[("(先頭)", 1), ("A", 1)],
                "# A\n\n```\n# 閉じていない\n\n## これも\n",
                "a block that is not closed continues to the end of the document",
            ),
            (
                &[("(先頭)", 1), ("A", 1)],
                "# A\n\n```\n~~~\n# 別の記号では閉じない\n```\n",
                "a line with a marker different from the opening one does not close it",
            ),
            (
                &[("(先頭)", 1), ("A", 1)],
                "# A\n\n#見出しでない\n",
                "not a heading without a space after `#`",
            ),
        ];
        for (want, text, label) in cases {
            let got: Vec<(String, usize)> = sections_of(text)
                .into_iter()
                .map(|section| (section.title, section.line))
                .collect();
            let want: Vec<(String, usize)> = want.iter().map(|(title, line)| (title.to_string(), *line)).collect();
            assert_eq!(got, want, "{label}");
        }
        // The heading line also goes into the body of that section (a path written in a heading is also counted).
        let sections = sections_of("# `src/a.ts` の節\n\n本文。\n");
        assert!(
            sections[1..]
                .iter()
                .any(|section| section.body.join("\n").contains("src/a.ts")),
            "the heading line is not in the section body"
        );
    }

    #[test]
    fn code_paths() {
        let tracked: BTreeSet<String> = [
            "src/a.ts",
            "src/b.ts",
            "scripts/x.sh",
            "docs/readme.md",
            "db/seed.sql",
            "src/c.py",
        ]
        .map(String::from)
        .into();
        let extensions: Vec<String> = ["py", "sh", "ts", "sql"].map(String::from).to_vec();
        let cases: &[(&[&str], &str, &[&str], &str)] = &[
            (&["src/a.ts"], "`src/a.ts` を読む。", &[], "tracked and exists"),
            (&[], "`src/missing.ts` を読む。", &[], "not tracked"),
            (&[], "`docs/readme.md` を読む。", &[], "not a target extension"),
            (
                &["src/a.ts", "src/b.ts"],
                "`src/{a,b}.ts` を読む。",
                &[],
                "expands braces",
            ),
            (&["src/a.ts"], "`./src/a.ts` を読む。", &[], "removes a leading ./"),
            (
                &["src/a.ts"],
                "`src/a.ts` と `src/a.ts`。",
                &[],
                "the same path only once",
            ),
            (&[], "`db/seed.sql` は生成物。", &["db/"], "matches an excluded prefix"),
            (
                &["db/seed.sql"],
                "`db/seed.sql` を読む。",
                &[],
                "counted if the exclusions are empty",
            ),
            (&[], "src/a.ts をバッククォート無しで書く。", &[], "no backticks"),
            (
                &[],
                "`src/a.ts b` のように空白を含む。",
                &[],
                "does not pick up anything with a space",
            ),
            (
                &["src/c.py", "scripts/x.sh"],
                "`src/c.py` と `scripts/x.sh`。",
                &[],
                "several extensions",
            ),
        ];
        for (want, text, excluded, label) in cases {
            let excluded: Vec<String> = excluded.iter().map(std::string::ToString::to_string).collect();
            assert_eq!(
                code_paths_in(text, &tracked, &extensions, &excluded),
                want.to_vec(),
                "{label}"
            );
        }
    }
}
