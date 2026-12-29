//! The item of "next steps" about the documents that do not pass the checks doctor runs on them (C21 and T06). `init`
//! only says it, with the ways out; it asks nothing and changes no setting (→
//! docs/decisions/docs-checks.md#自分の文書があるリポジトリでは指摘の種類ごとに直し方と確認のやめ方を出し確認は自動で切らない).

use std::collections::BTreeSet;
use std::path::Path;

use crate::doc::ways::{self, Finding, Kind};
use crate::process::{Failure, timed};
use crate::{msg, pin};

/// The upper limit (seconds) for each of the two checks.
const TIMEOUT: u64 = 60;

/// What the two checks found, or None when one of them cannot be run, does not end, or does not print its list.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Found {
    docs: Vec<Finding>,
    /// The file of each finding of `markup`.
    markup: Vec<String>,
}

/// Runs `<exe> <subcommand> --json` in `root`. Returns the output when the check found something, "" when it found
/// nothing, and None when it could not be run, did not end in `timeout` seconds, or failed in another way.
fn check(exe: &Path, subcommand: &str, root: &Path, timeout: u64) -> Option<String> {
    // The mark keeps a clone that pins another version from handing the command over to that version.
    let env = [(pin::handover::MARKER_ENV, "1")];
    let done = match timed::run_grouped_with_env(exe, &[subcommand, "--json"], root, timeout, &env) {
        Ok(done) => done,
        Err(Failure::Spawn(_) | Failure::Timeout) => return None,
    };
    match done.code {
        Some(0) => Some(String::new()),
        Some(1) => Some(done.stdout),
        _ => None,
    }
}

/// The findings of the two outputs of `check`. Without a table of contents doctor's C21 does not fail (it reads it as not
/// set up), so then nothing of `docs` is reported.
fn read(docs: &str, markup: &str) -> Option<Found> {
    let mut docs = if docs.is_empty() {
        Vec::new()
    } else {
        ways::docs_findings(docs)?
    };
    if ways::of_kind(&docs, Kind::NoIndex).next().is_some() {
        docs.clear();
    }
    let markup = if markup.is_empty() {
        Vec::new()
    } else {
        ways::markup_files(markup)?
    };
    Some(Found { docs, markup })
}

/// Runs the two checks of this executable in the clone at `root`.
fn look(root: &Path) -> Option<Found> {
    let exe = pin::exe::current_exe()?;
    let docs = check(&exe, "docs", root, TIMEOUT)?;
    let markup = check(&exe, "markup", root, TIMEOUT)?;
    read(&docs, &markup)
}

/// The item without counts: the checks are only named.
pub(super) fn unchecked() -> Vec<String> {
    vec![msg!(
        "init.documents_unchecked",
        "このリポジトリの文書を harness docs と harness markup で確認する（指摘があると harness doctor が失敗する）"
    )]
}

/// The item for the clone at `root` after init wrote into it. None when both checks pass.
pub(super) fn step(root: &Path, placed: &BTreeSet<String>) -> Option<Vec<String>> {
    let Some(found) = look(root) else {
        return Some(unchecked());
    };
    let lines = ways::link_lines(root, &found.docs, &|file| placed.contains(file));
    item(&found, &lines, &ways::settings_text(root))
}

/// The counts, as `harness docs N 件（…）` and `harness markup N 件（M ファイル）`.
fn counts(found: &Found) -> String {
    let mut parts = Vec::new();
    if !found.docs.is_empty() {
        let kinds: Vec<String> = [
            (Kind::NotInIndex, msg!("init.kind_not_in_index", "目次に無い見出し")),
            (Kind::NoAnchor, msg!("init.kind_no_anchor", "見出しの無いリンク")),
            (
                Kind::MissingTarget,
                msg!("init.kind_missing_target", "行き先の無い参照"),
            ),
            (Kind::Other, msg!("init.kind_other", "そのほか")),
        ]
        .into_iter()
        .filter_map(|(kind, name)| {
            let count = ways::of_kind(&found.docs, kind).count();
            (count > 0).then(|| format!("{name} {count}"))
        })
        .collect();
        parts.push(msg!(
            "init.documents_docs",
            "harness docs {count} 件（{kinds}）",
            count = found.docs.len(),
            kinds = kinds.join(", ")
        ));
    }
    if !found.markup.is_empty() {
        let files: BTreeSet<&String> = found.markup.iter().collect();
        parts.push(msg!(
            "init.documents_markup",
            "harness markup {count} 件（{files} ファイル）",
            count = found.markup.len(),
            files = files.len()
        ));
    }
    parts.join(", ")
}

/// The lines of the ways out, one per kind that was found. The one that turns off all the document checks comes last.
fn ways_out(found: &Found, settings: &str) -> Vec<String> {
    let first = |kind| ways::of_kind(&found.docs, kind).next();
    let mut lines = Vec::new();
    if first(Kind::NotInIndex).is_some() {
        lines.push(msg!(
            "init.way_not_in_index",
            "目次に無い見出し: harness config set docs.require_index_coverage false（目次の抜けを確認しなくなる）"
        ));
    }
    if first(Kind::NoAnchor).is_some() {
        lines.push(msg!(
            "init.way_no_anchor",
            "見出しの無いリンク: harness config set docs.require_anchor false（見出しの無いリンクを通すようになる）"
        ));
    }
    if let Some(finding) = first(Kind::MissingTarget) {
        lines.push(msg!(
            "init.way_missing_target",
            "行き先の無い参照: {row}（1 ファイルに 1 行。そのファイルは参照の確認と claims の定期精査の対象から外れる）",
            row = ways::table_row(settings, "docs.exempt", &finding.file)
        ));
        let files = ways::of_kind(&found.docs, Kind::MissingTarget).map(|finding| finding.file.as_str());
        lines.extend(ways::directory_row(settings, "docs.exempt_dirs", files).map(|line| format!("  {line}")));
    }
    if let Some(file) = found.markup.first() {
        lines.push(msg!(
            "init.way_markup",
            "記法: {row}（1 ファイルに 1 行。そのファイルの記法を確認しなくなる）",
            row = ways::table_row(settings, "docs.markup_exempt", file)
        ));
        let files = found.markup.iter().map(String::as_str);
        lines.extend(ways::directory_row(settings, "docs.markup_exempt_dirs", files).map(|line| format!("  {line}")));
    }
    lines.push(msg!(
        "init.way_all",
        "文書の確認を全部やめる: harness config set docs.enabled false（docs・markup・terms・claims・drift の 5 つのチェックが止まる）"
    ));
    lines
}

/// The item: the counts, how to see the findings, the ways out, and the lines that link the headings of the documents
/// init placed. None when nothing was found.
fn item(found: &Found, link_lines: &[String], settings: &str) -> Option<Vec<String>> {
    if found.docs.is_empty() && found.markup.is_empty() {
        return None;
    }
    let mut lines = vec![
        msg!(
            "init.documents_head",
            "このリポジトリの文書に指摘がある（{counts}）。このままだと harness doctor が失敗する（配布する CI の workflow も doctor を実行する）",
            counts = counts(found)
        ),
        msg!(
            "init.documents_follow",
            "harness docs と harness markup が一覧を表示する。指摘を直すか、次の方法で確認を無効にする"
        ),
    ];
    lines.extend(ways_out(found, settings));
    if !link_lines.is_empty() {
        let index = ways::of_kind(&found.docs, Kind::NotInIndex)
            .next()
            .map_or_default(|finding| finding.from.clone());
        lines.push(msg!(
            "init.documents_placed",
            "init が置いた文書の見出しも目次に無い。目次の確認を続けるなら、{index} に次の行を追加する",
            index = index
        ));
        lines.extend(link_lines.iter().map(|line| format!("  {line}")));
    }
    Some(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finding(kind: Kind, file: &str) -> Finding {
        Finding {
            kind,
            file: file.to_string(),
            anchor: "a".to_string(),
            from: "AGENTS.md".to_string(),
        }
    }

    fn found(docs: &[(Kind, &str)], markup: &[&str]) -> Found {
        Found {
            docs: docs.iter().map(|(kind, file)| finding(*kind, file)).collect(),
            markup: markup.iter().map(ToString::to_string).collect(),
        }
    }

    // No item when both checks pass; with findings the counts by kind, and only the ways out of the kinds that occur, with
    // the one that turns everything off last.
    #[test]
    fn item_names_only_the_ways_out_of_what_was_found() {
        assert_eq!(item(&found(&[], &[]), &[], ""), None);
        let both = found(
            &[(Kind::NotInIndex, "docs/a.md"), (Kind::NoAnchor, "docs/b.md")],
            &["docs/c.md", "docs/c.md"],
        );
        let lines = item(&both, &[], "[docs.markup_exempt]\n").expect("item");
        assert!(
            lines[0].contains("harness docs 2 件（目次に無い見出し 1, 見出しの無いリンク 1）"),
            "{lines:?}"
        );
        assert!(lines[0].contains("harness markup 2 件（1 ファイル）"), "{lines:?}");
        let text = lines.join("\n");
        assert!(text.contains("require_index_coverage false"), "{text}");
        assert!(text.contains("require_anchor false"), "{text}");
        assert!(text.contains("\"docs/c.md\" = \"<理由>\""), "{text}");
        assert!(!text.contains("行き先の無い参照"), "{text}");
        // The directory form names only the table of what was found.
        assert!(text.contains("[docs.markup_exempt_dirs]"), "{text}");
        assert!(!text.contains("[docs.exempt_dirs]"), "{text}");
        let all = lines.last().expect("last");
        assert!(all.contains("docs.enabled false"), "{lines:?}");
        // Every command that reads the switch is named.
        assert!(all.contains("docs・markup・terms・claims・drift"), "{lines:?}");

        let target = item(&found(&[(Kind::MissingTarget, "docs/m.md")], &[]), &[], "").expect("item");
        let text = target.join("\n");
        assert!(text.contains("\"docs/m.md\" = \"<理由>\""), "{text}");
        assert!(!text.contains("harness markup 0"), "{text}");
        assert!(!text.contains("require_anchor"), "{text}");
    }

    // The lines of the documents init placed end the item, and without them there is no introduction to them.
    #[test]
    fn item_ends_with_the_lines_of_the_placed_documents() {
        let one = found(&[(Kind::NotInIndex, "docs/directories.md")], &[]);
        let line = "- [Map](./docs/directories.md#map)".to_string();
        let with = item(&one, std::slice::from_ref(&line), "").expect("item");
        assert_eq!(with.last(), Some(&format!("  {line}")));
        assert!(with.join("\n").contains("AGENTS.md に次の行を追加する"), "{with:?}");
        let without = item(&one, &[], "").expect("item");
        assert!(!without.join("\n").contains("次の行を追加する"), "{without:?}");
    }

    // A check that passes gives "", one that found something gives its output, and one that cannot be run, fails in
    // another way, or does not end in time gives nothing, so that init only names the commands.
    #[test]
    fn a_check_that_cannot_answer_gives_nothing() {
        let dir = crate::tempdir::TempDir::new("agents-harness-init-documents-").expect("temp dir");
        let script = |name: &str, body: &str| {
            let path = dir.path.join(name);
            crate::process::test_exec::write_exec(&path, &format!("#!/bin/sh\n{body}\n"));
            path
        };
        let pass = script("pass", "echo text");
        let found = script("found", "echo '[]'; exit 1");
        let broken = script("broken", "exit 2");
        let slow = script("slow", "sleep 30");
        assert_eq!(check(&pass, "docs", &dir.path, TIMEOUT), Some(String::new()));
        assert_eq!(check(&found, "docs", &dir.path, TIMEOUT), Some("[]\n".to_string()));
        assert_eq!(check(&broken, "docs", &dir.path, TIMEOUT), None);
        assert_eq!(check(&slow, "docs", &dir.path, 1), None);
        assert_eq!(check(&dir.path.join("absent"), "docs", &dir.path, TIMEOUT), None);
        assert_eq!(read("not json", ""), None);
        // Without a table of contents the findings of `docs` are not reported, and those of `markup` are.
        let no_index =
            r#"[{"from":"AGENTS.md","reason":"missing-index"},{"from":"a.md","reason":"no-anchor","raw":"x"}]"#;
        let found = read(no_index, r#"[{"from":"a.md"}]"#).expect("lists");
        assert_eq!((found.docs.len(), found.markup.len()), (0, 1));
        assert_eq!(read("", "").map(|found| found.docs.len() + found.markup.len()), Some(0));
    }
}
