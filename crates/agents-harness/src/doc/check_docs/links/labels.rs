//! Whether the label of a link names its target (`<name of the target> / <heading>`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use super::markdown::{INLINE_CODE_RE, link_destination, split_link_target};
use crate::doc::check_docs::{Caches, Problem, problem};
use crate::doc::common;
use crate::doc::slug::{fence_step, heading_entries, heading_lines};
use crate::{msg, pytext};

/// The target of a link (after `](`). The form enclosed in `<...>` is also allowed.
static LINK_TARGET_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"^\({s}*<?([^)\s\x1c-\x1f>]+)>?{s}*\)", s = pytext::SPACE)).unwrap());
/// The separator that splits a label into `<name of the target>` and `<heading>`.
const NAME_SEPARATOR: &str = " / ";

/// Returns links with labels as (byte position of `[`, label, target). `![...]` is an image, so it is excluded. The
/// depth of square brackets is counted.
fn label_links(text: &str) -> Vec<(usize, String, String)> {
    let mut out = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    for (index, ch) in text.char_indices() {
        if ch == '[' {
            stack.push(index);
            continue;
        }
        if ch != ']' {
            continue;
        }
        let Some(start) = stack.pop() else {
            continue;
        };
        if start + 1 == index || (start > 0 && text.as_bytes()[start - 1] == b'!') {
            continue;
        }
        if let Some(found) = LINK_TARGET_RE.captures(&text[index + 1..]) {
            out.push((start, text[start + 1..index].to_string(), found[1].to_string()));
        }
    }
    out
}

/// Empties the inside of fences and the inside of inline code. The number of lines does not change.
fn strip_code(markdown: &str) -> String {
    let mut out = Vec::new();
    let mut fence = None;
    for line in markdown.split('\n') {
        if fence_step(line, &mut fence) {
            out.push(String::new());
            continue;
        }
        out.push(if fence.is_some() {
            String::new()
        } else {
            INLINE_CODE_RE.replace_all(line, "").into_owned()
        });
    }
    out.join("\n")
}

/// Normalizes before comparing (drops backticks and emphasis symbols).
fn normalize_label(text: &str) -> String {
    pytext::strip(&text.replace('`', "").replace("**", "")).to_string()
}

/// The forms that can name that document uniquely (path, file name, H1, skill name, `ADR NNNN`).
fn doc_name_forms(shown: &str, body: &str) -> BTreeSet<String> {
    let path = Path::new(shown);
    let name = path
        .file_name()
        .map_or_default(|name| name.to_string_lossy().into_owned());
    let parent = path
        .parent()
        .and_then(Path::file_name)
        .map_or_default(|name| name.to_string_lossy().into_owned());
    let mut forms: BTreeSet<String> = [shown.to_string(), name.clone()].into_iter().collect();
    if let Some(line) = heading_lines(body).into_iter().find(|line| line.starts_with("# ")) {
        forms.insert(pytext::strip(&line[2..]).to_string());
    }
    if name == "SKILL.md" {
        forms.insert(parent.clone());
    }
    if parent == "adr" {
        let number = name.split('-').next().unwrap_or("");
        if !number.is_empty() && number.chars().all(char::is_numeric) {
            forms.insert(format!("ADR {number}"));
        }
    }
    forms
}

/// If the label is in the form `<name of the target> / <heading>`, whether what it claims matches the target. The stages
/// run per link in this order: `markdown_target` resolves the destination (anything that is not a Markdown file is
/// skipped), `target_names` reads the names the target can be called and the headings of its anchors (read once per
/// file), `anchor_title` picks the heading that the anchor points at, `label_verdict` compares the label with the names
/// and the heading, and `label_detail` writes the sentence of the problem.
pub(super) fn check_labels(rel: &str, body: &str, caches: &mut Caches) -> Vec<Problem> {
    let mut problems = Vec::new();
    let stripped = strip_code(body);
    for (start, raw, destination) in label_links(&stripped) {
        let label = normalize_label(&pytext::split_whitespace(&raw).join(" "));
        let Some((target, anchor)) = split_link_target(&destination) else {
            continue;
        };
        let Some((resolved, shown)) = markdown_target(rel, &target) else {
            continue;
        };
        let (names, titles) = target_names(&resolved, &shown, caches);
        let title = anchor_title(anchor.as_deref(), &titles);
        let anchored = anchor.as_ref().is_some_and(|anchor| !anchor.is_empty());
        let heading = if anchored {
            normalize_label(&title)
        } else {
            String::new()
        };
        let Some(wrong) = label_verdict(&label, &names, anchored, &heading) else {
            continue;
        };
        let line = stripped[..start].matches('\n').count() + 1;
        let detail = label_detail(wrong, &shown, &names, &anchor.unwrap_or_default(), &title);
        problems.push(problem(rel, line, &destination, wrong, &detail));
    }
    problems
}

/// The file that a link points at and its name as shown. None when it is not a Markdown file (checked by other stages).
fn markdown_target(rel: &str, target: &str) -> Option<(std::path::PathBuf, String)> {
    let resolved = link_destination(rel, target);
    if !resolved.is_file() || !common::is_markdown_name(&resolved) {
        return None;
    }
    let shown = common::shown(&resolved)?;
    Some((resolved, shown))
}

/// The normalized names that can call the target, and the heading text of each of its anchors (read once by the path of
/// the real file).
fn target_names(resolved: &Path, shown: &str, caches: &mut Caches) -> (BTreeSet<String>, BTreeMap<String, String>) {
    let key = common::resolve(resolved).to_string_lossy().into_owned();
    let (forms, titles) = caches
        .labels
        .entry(key)
        .or_insert_with(|| {
            let target_body = common::read_text(resolved).unwrap_or_default();
            let titles = heading_entries(&target_body, 6)
                .into_iter()
                .map(|(_, title, slug)| (slug, title))
                .collect();
            (doc_name_forms(shown, &target_body), titles)
        })
        .clone();
    (forms.iter().map(|name| normalize_label(name)).collect(), titles)
}

/// The heading text that the anchor points at (empty when there is no anchor or no such heading).
fn anchor_title(anchor: Option<&str>, titles: &BTreeMap<String, String>) -> String {
    anchor
        .and_then(|anchor| titles.get(anchor).cloned())
        .unwrap_or_default()
}

/// What is wrong with the label (`label-doc` or `label-heading`), or None when it is fine. A label without the
/// separator claims nothing and is fine. A label with the separator is fine when some split of it has a name of the
/// target before it and, if the link has an anchor, the heading after it.
fn label_verdict(label: &str, names: &BTreeSet<String>, anchored: bool, heading: &str) -> Option<&'static str> {
    if names.contains(label) || (anchored && label == heading) {
        return None;
    }
    if !label.contains(NAME_SEPARATOR) {
        return None;
    }
    let mut wrong = "label-doc";
    for cut in (0..label.len()).filter(|at| label.is_char_boundary(*at) && label[*at..].starts_with(NAME_SEPARATOR)) {
        let (before, after) = (&label[..cut], &label[cut + NAME_SEPARATOR.len()..]);
        if !names.contains(before) {
            continue;
        }
        if !anchored || after == heading {
            return None;
        }
        wrong = "label-heading";
    }
    Some(wrong)
}

/// The sentence of the problem for a wrong label (by the reason that `label_verdict` returned).
fn label_detail(wrong: &str, shown: &str, names: &BTreeSet<String>, anchor: &str, title: &str) -> String {
    if wrong == "label-heading" {
        msg!(
            "docs.label_heading",
            "リンクの文字列の見出し名が `#{anchor}` と一致しない（見出しは {title}）",
            anchor = anchor,
            title = crate::pytext::py_repr_str(title)
        )
    } else {
        msg!(
            "docs.label_file",
            "リンクの文字列がリンク先の {doc} を示していない（使える名前: {names}）",
            doc = shown,
            names = names
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join(&msg!("docs.list_separator", "・"))
        )
    }
}

/// The decision table (a set of functions).
#[cfg(test)]
mod tests {
    use super::*;

    fn names(items: &[&str]) -> BTreeSet<String> {
        items.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn a_label_that_names_the_target_and_its_heading_is_fine() {
        let names = names(&["docs/a.md", "a.md", "題名"]);
        assert_eq!(label_verdict("a.md / 節", &names, true, "節"), None);
        assert_eq!(label_verdict("a.md / 何でも", &names, false, ""), None);
        assert_eq!(label_verdict("題名", &names, false, ""), None);
        assert_eq!(label_verdict("節", &names, true, "節"), None);
    }

    #[test]
    fn a_label_without_the_separator_claims_nothing() {
        assert_eq!(label_verdict("別の言い方", &names(&["a.md"]), true, "節"), None);
    }

    #[test]
    fn a_label_that_names_another_document_is_label_doc() {
        assert_eq!(
            label_verdict("b.md / 節", &names(&["a.md"]), true, "節"),
            Some("label-doc")
        );
    }

    #[test]
    fn a_label_with_a_wrong_heading_is_label_heading() {
        assert_eq!(
            label_verdict("a.md / 別の節", &names(&["a.md"]), true, "節"),
            Some("label-heading")
        );
    }

    #[test]
    fn any_split_of_the_label_that_matches_is_enough() {
        let names = names(&["a / b.md"]);
        assert_eq!(label_verdict("a / b.md / 節", &names, true, "節"), None);
        assert_eq!(
            label_verdict("a / b.md / 別の節", &names, true, "節"),
            Some("label-heading")
        );
    }

    #[test]
    fn anchor_title_is_empty_without_the_anchor_or_the_heading() {
        let titles = BTreeMap::from([("節".to_string(), "節の題".to_string())]);
        assert_eq!(anchor_title(Some("節"), &titles), "節の題");
        assert_eq!(anchor_title(Some("無い"), &titles), "");
        assert_eq!(anchor_title(None, &titles), "");
    }

    #[test]
    fn label_detail_shows_the_heading_or_the_names_by_the_reason() {
        let names = names(&["a.md", "題名"]);
        assert!(label_detail("label-heading", "a.md", &names, "節", "節の題").contains("#節"));
        assert!(label_detail("label-heading", "a.md", &names, "節", "節の題").contains("節の題"));
        let doc = label_detail("label-doc", "a.md", &names, "節", "節の題");
        assert!(doc.contains("a.md") && doc.contains("題名") && !doc.contains("#節"));
    }
}
