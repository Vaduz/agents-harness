//! Existence of the links in the seeds. Used by the developer subcommand template-ledger.
//!
//! The caller builds, for each language, the clone of a derived repository right after init is run on an empty clone (the
//! delivered files and the seeds) and passes it in; this module checks whether the links in the seeds reach their
//! targets in that clone. This is because fixing a heading in a delivered document silently breaks the links in the
//! seed's index (AGENTS.md) and README. The same thing is also checked by the derived repository's document check (C21
//! of doctor), but that runs only in the clone of a derived repository, and in the harness repository only
//! check-derived, which does not run before a commit, looked at it. Building the clone (which language's contents to
//! place) is up to the caller.
//!
//! - Markdown seeds (the derived-repository path ends in `.md`): Markdown links (extracted the same way as the document
//!   check; the insides of fences and inline code are not looked at) are resolved relative to the seed's location.
//! - Other seeds: mentions of `<path>.md#<heading>` inside comments are resolved relative to the repository root. The
//!   derived repository's document check, by default, looks only at code comments in mjs and similar, and does not look
//!   at comments in toml and yml.
//! - The target must exist in the clone (for a directory, a file must exist inside it). If a Markdown link's target is
//!   `.md`, a heading must be attached. If a heading is attached, the target must be `.md` and contain that heading
//!   (the slug is built with the same function as the document check). The label's self-description (`<document> /
//!   <heading>`) is not checked.
//!
//! In the same clone, it also checks whether the seed's index covers the headings of the delivered documents
//! (`index_problems`; → docs/decisions/template.md#seed-の目次は届ける文書の見出しを網羅する).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use regex::Regex;

use crate::doc::check_docs::links::{markdown, target};
use crate::doc::slug;
use crate::pypath::{dirname, join, normpath};

/// A `<path>.md#<heading>` inside a comment. The heading extends up to before whitespace, brackets, punctuation, or
/// quotation marks.
static MENTION_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"((?:\.{1,2}/)?[A-Za-z0-9_.][A-Za-z0-9_./-]*\.md)#([^\s)\]>'"`,）」』、。，：]+)"#).unwrap()
});

/// One link (line number, the form as written, the target resolved to a clone path, heading, whether it is a Markdown
/// link).
struct Link {
    line: usize,
    raw: String,
    dest: String,
    anchor: Option<String>,
    markdown: bool,
}

/// Checks. `tree` is the built clone (derived-repository path → contents; files whose headings are not read may be
/// empty), `seeds` are the paths of the seeds whose links are checked, and `code` is the language name added to the
/// output. Returns (mismatches, number of links checked).
pub fn problems(code: &str, tree: &BTreeMap<String, String>, seeds: &[String]) -> (Vec<String>, usize) {
    let mut out = Vec::new();
    let mut count = 0;
    let mut anchors: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for rel in seeds {
        let Some(body) = tree.get(rel) else {
            continue;
        };
        for link in links_of(rel, body) {
            count += 1;
            if let Some(why) = judge(tree, &link, &mut anchors) {
                out.push(format!(
                    "seed のリンク（{code}）: {rel}:{}: {} → {why}",
                    link.line, link.raw
                ));
            }
        }
    }
    (out, count)
}

/// Location of the delivered documents whose index coverage is checked (a location inside the package; `from` in
/// harness-delivery.toml). Of the `[docs] roots` that the harness repository's own index checks for coverage, only this
/// one is delivered.
pub const DOCS_FROM: &str = "docs/";

/// The depth of the headings of the delivered documents that the seed's index must point to: level 1 only, so that
/// the index does not grow with the headings below (→ docs/decisions/docs-checks.md#agentsmd-の目次には大見出しだけを載せる). This is
/// not the default of `[docs] index_heading_depth`, which covers the documents that a derived repository writes itself.
const INDEX_DEPTH: usize = 1;

/// Index coverage of the seed (→ docs/decisions/template.md#seed-の目次は届ける文書の見出しを網羅する). Applies, to the built clone, the same rule as the harness
/// repository's own index coverage (it checks the headings of `.md` files directly under `[docs] roots`, down to
/// `INDEX_DEPTH`, against the index links' (file, heading) pairs; `check_index_coverage` in
/// crates/agents-harness/src/doc/check_docs/links/index.rs). `index` is the seed of the index, and `roots` are the locations
/// of the delivered documents (derived-repository paths; trailing `/`). The derived repository's document check (C21 of
/// doctor) has no location of delivered documents in its default roots, so it does not detect gaps in the seed's index.
/// If `index` is not in the clone, None (a gap in the bundle is stopped by the ledger's per-entry check). Returns
/// (mismatches, number of headings checked).
pub fn index_problems(
    code: &str,
    tree: &BTreeMap<String, String>,
    index: &str,
    roots: &[String],
) -> Option<(Vec<String>, usize)> {
    let body = tree.get(index)?;
    let pointed: BTreeSet<(String, String)> = links_of(index, body)
        .into_iter()
        .filter(|link| link.markdown)
        .filter_map(|link| link.anchor.map(|anchor| (link.dest, anchor)))
        .collect();
    let mut out = Vec::new();
    let mut count = 0;
    for (rel, body) in tree {
        let direct = roots
            .iter()
            .any(|root| rel.strip_prefix(root.as_str()).is_some_and(|rest| !rest.contains('/')));
        if !direct || !rel.ends_with(".md") {
            continue;
        }
        for (_, title, anchor) in slug::heading_entries(body, INDEX_DEPTH) {
            count += 1;
            if !pointed.contains(&(rel.clone(), anchor.clone())) {
                out.push(format!(
                    "seed の目次（{code}）: {index} が {rel} の見出し「{title}」（#{anchor}）を指していない"
                ));
            }
        }
    }
    Some((out, count))
}

/// Links inside a seed.
fn links_of(rel: &str, body: &str) -> Vec<Link> {
    if rel.ends_with(".md") {
        return markdown::extract_links(body)
            .into_iter()
            .map(|link| Link {
                line: link.line,
                raw: link.raw,
                dest: if link.target.is_empty() {
                    rel.to_string()
                } else {
                    normpath(&join(dirname(rel), &link.target))
                },
                anchor: link.anchor,
                markdown: true,
            })
            .collect();
    }
    let mut out = Vec::new();
    for (index, line) in body.split('\n').enumerate() {
        for found in MENTION_RE.captures_iter(line) {
            let whole = found.get(0).expect("the whole match");
            // A part of a URL (`…/README.md#x`) or one that starts in the middle of a word is not regarded as a
            // mention.
            let before = line[..whole.start()].chars().next_back();
            if before.is_some_and(|ch| ch.is_ascii_alphanumeric() || "_./:-".contains(ch)) {
                continue;
            }
            out.push(Link {
                line: index + 1,
                raw: whole.as_str().to_string(),
                dest: normpath(found[1].trim_start_matches("./")),
                anchor: Some(found[2].to_string()),
                markdown: false,
            });
        }
    }
    out
}

/// The mismatch of one link. None if it matches.
fn judge(tree: &BTreeMap<String, String>, link: &Link, anchors: &mut BTreeMap<String, Vec<String>>) -> Option<String> {
    let dest = link.dest.as_str();
    if dest == ".." || dest.starts_with("../") || dest.starts_with('/') {
        return Some("clone の外を指す".to_string());
    }
    let Some(body) = tree.get(dest) else {
        let dir = format!("{}/", dest.trim_end_matches('/'));
        if link.anchor.is_none() && tree.keys().any(|path| path.starts_with(&dir)) {
            return None;
        }
        return Some(format!("{dest} が、同梱の seed にも配布するファイルにも無い"));
    };
    let markdown = dest.ends_with(".md");
    let Some(anchor) = link.anchor.as_deref().filter(|anchor| !anchor.is_empty()) else {
        return (link.markdown && markdown).then(|| format!("{dest} のどの見出しかを # で指定する"));
    };
    if !markdown {
        return Some(format!("{dest} は見出しを持たない"));
    }
    let known = anchors
        .entry(dest.to_string())
        .or_insert_with(|| slug::heading_anchors(body));
    if known.iter().any(|each| each == anchor) {
        return None;
    }
    let hints = target::suggest_anchors(anchor, known);
    let hint = if hints.is_empty() {
        String::new()
    } else {
        format!("（候補: {}）", hints.join("・"))
    };
    Some(format!("{dest} に見出し #{anchor} が無い{hint}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOC: &str = "# 頭\n\n本文。\n\n# 次の節\n\n```\n# フェンスの中は見出しでない\n```\n";

    fn tree(files: &[(&str, &str)]) -> BTreeMap<String, String> {
        files
            .iter()
            .map(|(path, body)| (path.to_string(), body.to_string()))
            .collect()
    }

    fn run(files: &[(&str, &str)], seeds: &[&str]) -> (Vec<String>, usize) {
        let seeds: Vec<String> = seeds.iter().map(std::string::ToString::to_string).collect();
        problems("ja", &tree(files), &seeds)
    }

    #[test]
    fn markdown_links_resolve_from_the_seed_place() {
        // Passing examples: from the index to a heading of a delivered document, relative to the seed's location
        // (including ../), within the same file, a directory.
        let agents = "[a](./.agents/harness/docs/x.md#次の節) [b](#目次) [c](./docs/adr/)\n\n# 目次\n";
        let adr = "[d](../../.agents/harness/docs/x.md#頭)\n`[e](./no.md#x)` はインラインコードなので見ない\n";
        let files = [
            (".agents/harness/docs/x.md", DOC),
            ("AGENTS.md", agents),
            ("docs/adr/README.md", adr),
        ];
        assert_eq!(run(&files, &["AGENTS.md", "docs/adr/README.md"]), (Vec::new(), 4));
    }

    #[test]
    fn broken_markdown_links_are_found() {
        // Failing examples: no heading (a line inside a fence does not count as a heading), no file, outside the clone,
        // a heading missing in the .md, a heading on a file that has no headings.
        let body = "[a](./x.md#フェンスの中は見出しでない)\n[b](./gone.md#頭)\n[c](../out.md#頭)\n[d](./x.md)\n[e](./bin/run#頭)\n";
        let files = [("x.md", DOC), ("bin/run", ""), ("AGENTS.md", body)];
        let (found, count) = run(&files, &["AGENTS.md"]);
        assert_eq!(count, 5);
        let want = [
            "seed のリンク（ja）: AGENTS.md:1: ./x.md#フェンスの中は見出しでない → x.md に見出し #フェンスの中は見出しでない が無い",
            "seed のリンク（ja）: AGENTS.md:2: ./gone.md#頭 → gone.md が、同梱の seed にも配布するファイルにも無い",
            "seed のリンク（ja）: AGENTS.md:3: ../out.md#頭 → clone の外を指す",
            "seed のリンク（ja）: AGENTS.md:4: ./x.md → x.md のどの見出しかを # で指定する",
            "seed のリンク（ja）: AGENTS.md:5: ./bin/run#頭 → bin/run は見出しを持たない",
        ];
        assert_eq!(found, want);
        // Adds a candidate for the renamed heading.
        let (found, _) = run(&[("x.md", DOC), ("AGENTS.md", "[a](./x.md#次)\n")], &["AGENTS.md"]);
        assert_eq!(found.len(), 1);
        assert!(found[0].ends_with("（候補: 次の節）"), "{found:?}");
    }

    #[test]
    fn mentions_in_non_markdown_seeds_resolve_from_the_root() {
        let config = "# 理由は .agents/harness/docs/x.md#次の節）。\n\
                      # 前の名前は .agents/harness/docs/x.md#消えた節、ここで直す\n\
                      # URL の中 https://example.com/x.md#y と、見出しの無い x.md は見ない\n\
                      name = \"value\"\n";
        let files = [(".agents/harness/docs/x.md", DOC), (".config/a.toml", config)];
        let (found, count) = run(&files, &[".config/a.toml"]);
        assert_eq!(count, 2);
        assert_eq!(
            found,
            [
                "seed のリンク（ja）: .config/a.toml:2: .agents/harness/docs/x.md#消えた節 → .agents/harness/docs/x.md に見出し #消えた節 が無い"
            ]
        );
        // Passing example: it passes once the heading is fixed. A seed whose links are not checked (not in the list to
        // check) is not counted.
        let fixed = config.replace("消えた節", "頭");
        let files = [
            (".agents/harness/docs/x.md", DOC),
            (".config/a.toml", fixed.as_str()),
            ("README.md", "[a](./gone.md#x)\n"),
        ];
        assert_eq!(run(&files, &[".config/a.toml"]), (Vec::new(), 2));
    }

    fn coverage(files: &[(&str, &str)]) -> Option<(Vec<String>, usize)> {
        let roots = [".agents/harness/docs/".to_string()];
        index_problems("ja", &tree(files), "AGENTS.md", &roots)
    }

    #[test]
    fn index_covers_delivered_doc_headings() {
        // Passing example: the index points to all level-1 headings of the delivered documents by (file, heading).
        // Headings of level 2 and below, inside fences, directories below the location, and documents outside the
        // location are not counted. Labels are not checked.
        let doc = "# 頭\n\n## 深い節\n\n# 次の節\n\n```\n# フェンスの中\n```\n";
        let agents = "# 目次\n\n（→ [x](./.agents/harness/docs/x.md#頭)）\n\n- [別のラベル](./.agents/harness/docs/x.md#次の節)\n";
        let files = [
            (".agents/harness/docs/x.md", doc),
            (".agents/harness/docs/sub/y.md", "# 下の節\n"),
            ("docs/directories.md", "# 置き場の外\n"),
            ("AGENTS.md", agents),
        ];
        assert_eq!(coverage(&files), Some((Vec::new(), 2)));
        // Passing example: adding `##` to a delivered document asks for no row.
        let deeper = format!("{doc}\n## 足した深い節\n");
        let files = [(".agents/harness/docs/x.md", deeper.as_str()), ("AGENTS.md", agents)];
        assert_eq!(coverage(&files), Some((Vec::new(), 2)));
        // Failing example: adding `#` to a delivered document shows up as a heading missing from the index. Adding it
        // to the index makes it pass.
        let grown = format!("{doc}\n# 足した節\n");
        let files = [(".agents/harness/docs/x.md", grown.as_str()), ("AGENTS.md", agents)];
        assert_eq!(
            coverage(&files),
            Some((
                vec![
                    "seed の目次（ja）: AGENTS.md が .agents/harness/docs/x.md の見出し「足した節」（#足した節）を指していない"
                        .to_string()
                ],
                3
            ))
        );
        let fixed = format!("{agents}- [足した節](./.agents/harness/docs/x.md#足した節)\n");
        let files = [
            (".agents/harness/docs/x.md", grown.as_str()),
            ("AGENTS.md", fixed.as_str()),
        ];
        assert_eq!(coverage(&files), Some((Vec::new(), 3)));
        // If the index seed is not in the clone, it is not checked.
        assert_eq!(coverage(&[(".agents/harness/docs/x.md", doc)]), None);
    }
}
