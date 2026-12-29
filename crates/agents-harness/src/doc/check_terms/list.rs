//! Reading the list of the terms: the items under the section of the terms (the word to use, then the words not to use
//! and the words derived repositories also check), and the problems of the form that cannot be read. The form it reads is
//! fixed by the file itself (the bundled `src/agents_harness/docs/terms.md#用語`).

use std::sync::LazyLock;

use regex::Regex;

use crate::doc::slug;
use crate::msg;
use crate::pytext;

/// One item of the list of the terms.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Term {
    /// The word to use (the first inline code at the head of the item).
    pub used: String,
    /// The words not to use.
    pub banned: Vec<String>,
    /// The words not to use that derived repositories also check (a subset of `banned`).
    pub derived: Vec<String>,
    /// The line of the item (1-origin).
    pub line: usize,
}

/// A problem found in the list of the terms.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct ListProblem {
    pub line: usize,
    pub message: String,
}

static CODE_SPAN_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"`([^`]+)`").unwrap());
static ITEM_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^-\s+(.*)$").unwrap());
static FIELD_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s+-\s+([^:：]+)[:：]\s*(.*)$").unwrap());
static CONTINUATION_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s+(\S.*)$").unwrap());

/// The name of the section that holds the list.
const SECTION: &str = "用語";
const FIELD_BANNED: &str = "使わない";
const FIELD_DERIVED: &str = "派生でもチェック";
/// The value of `派生でもチェック` when no word is checked in derived repositories.
const NONE: &str = "無し";

fn code_spans(text: &str) -> Vec<String> {
    CODE_SPAN_RE
        .captures_iter(text)
        .map(|found| found[1].trim().to_string())
        .filter(|word| !word.is_empty())
        .collect()
}

/// Which field of the item the continuation lines belong to.
#[derive(Clone, Copy, PartialEq)]
enum Field {
    None,
    Banned,
    Derived,
    Other,
}

/// What the scan of the list found before the items are checked.
struct Scanned {
    terms: Vec<Term>,
    /// The text of `派生でもチェック` of each item, held until the item ends because `無し` is not a code span.
    derived_text: Vec<String>,
    /// Whether each item has the `派生でもチェック` line.
    derived_seen: Vec<bool>,
    found_section: bool,
}

/// Reads the lines of the list: the items, and the words and text of their fields.
fn scan_list(text: &str) -> Scanned {
    let mut scanned = Scanned {
        terms: Vec::new(),
        derived_text: Vec::new(),
        derived_seen: Vec::new(),
        found_section: false,
    };
    let mut in_section = false;
    let mut field = Field::None;
    let mut fence = None;
    for (index, raw) in text.lines().enumerate() {
        let at = index + 1;
        if slug::fence_step(raw, &mut fence) || fence.is_some() {
            continue;
        }
        if slug::HEADING_RE.is_match(raw) {
            let title = slug::HEADING_RE.replace(raw, "");
            in_section = pytext::strip(&title) == SECTION;
            scanned.found_section |= in_section;
            field = Field::None;
            continue;
        }
        if !in_section {
            continue;
        }
        if let Some(item) = ITEM_RE.captures(raw) {
            let used = code_spans(&item[1]).into_iter().next().unwrap_or_default();
            scanned.terms.push(Term {
                used,
                line: at,
                ..Term::default()
            });
            scanned.derived_text.push(String::new());
            scanned.derived_seen.push(false);
            field = Field::None;
            continue;
        }
        let Some(current) = scanned.terms.last_mut() else {
            continue;
        };
        if let Some(entry) = FIELD_RE.captures(raw) {
            let name = entry[1].trim();
            let value = entry[2].to_string();
            field = if name == FIELD_BANNED {
                current.banned.extend(code_spans(&value));
                Field::Banned
            } else if name == FIELD_DERIVED {
                *scanned.derived_seen.last_mut().unwrap() = true;
                scanned.derived_text.last_mut().unwrap().push_str(&value);
                Field::Derived
            } else {
                Field::Other
            };
            continue;
        }
        if let Some(rest) = CONTINUATION_RE.captures(raw) {
            match field {
                Field::Banned => current.banned.extend(code_spans(&rest[1])),
                Field::Derived => {
                    scanned.derived_text.last_mut().unwrap().push(' ');
                    scanned.derived_text.last_mut().unwrap().push_str(&rest[1]);
                }
                Field::None | Field::Other => {}
            }
        }
    }
    scanned
}

/// The problems of the form of one item (no word to use, no `使わない`, no `派生でもチェック`, a word of `派生でもチェック` that is
/// not in `使わない`).
fn item_problems(term: &Term, has_derived_field: bool) -> Vec<ListProblem> {
    let mut problems = Vec::new();
    if term.used.is_empty() {
        problems.push(ListProblem {
            line: term.line,
            message: msg!(
                "terms.list.no_used",
                "項目の行頭に、使う語がインラインコードで書かれていない"
            ),
        });
    }
    if term.banned.is_empty() {
        problems.push(ListProblem {
            line: term.line,
            message: msg!(
                "terms.list.no_banned",
                "項目「{used}」に `- 使わない: ` の行が無い。語はインラインコードで書く",
                used = term.used
            ),
        });
    }
    if !has_derived_field {
        problems.push(ListProblem {
            line: term.line,
            message: msg!(
                "terms.list.no_derived",
                "項目「{used}」に `- 派生でもチェック: ` の行が無い。語はインラインコードで書き、無ければ `無し` と書く",
                used = term.used
            ),
        });
    }
    for word in &term.derived {
        if !term.banned.contains(word) {
            problems.push(ListProblem {
                line: term.line,
                message: msg!(
                    "terms.list.derived_outside",
                    "項目「{used}」の `派生でもチェック` にある語「{word}」が、`使わない` に無い",
                    used = term.used,
                    word = word
                ),
            });
        }
    }
    problems
}

/// Reads the list of the terms. Returns the items and the problems of the form (an item without `使わない`, a word of
/// `派生でもチェック` that is not in `使わない`, no section, no item).
pub(super) fn parse_terms(text: &str) -> (Vec<Term>, Vec<ListProblem>) {
    let Scanned {
        mut terms,
        derived_text,
        derived_seen,
        found_section,
    } = scan_list(text);
    let mut problems = Vec::new();
    for (index, term) in terms.iter_mut().enumerate() {
        let text = derived_text[index].trim();
        // `無し` is written in inline code in the list, so it is compared without the marks.
        if text.replace('`', "").trim() != NONE {
            term.derived = code_spans(text);
        }
        problems.extend(item_problems(term, derived_seen[index]));
    }
    if !found_section {
        problems.push(ListProblem {
            line: 1,
            message: msg!(
                "terms.list.no_section",
                "「{section}」の見出しが無い",
                section = SECTION
            ),
        });
    } else if terms.is_empty() {
        problems.push(ListProblem {
            line: 1,
            message: msg!("terms.list.no_item", "「{section}」の下に項目が無い", section = SECTION),
        });
    }
    (terms, problems)
}

/// A list in the form that the bundled list of the terms fixes. `出来事` is not checked in derived repositories. The tests
/// of reading the list and the tests of matching prose share it.
#[cfg(test)]
pub(super) const LIST: &str = "# 用語\n\n## 文体\n\n本文。\n\n## 用語\n\n\
- `バージョンを上げる`\n  - 意味: 版を新しくする。\n  - 使わない: `版上げ`\n  - 派生でもチェック: `版上げ`\n\
- `イベント`\n  - 意味: 起きたこと。\n  - 使わない: `出来事`・`事象`\n  - 派生でもチェック: `無し`\n\
- `再起動`\n  - 意味: 起動し直すこと。\n  - 使わない: `起こし直`・`起き直`\n  - 派生でもチェック: `起こし直`\n  - 備考: 例外あり。\n";

#[cfg(test)]
mod tests {
    use super::*;

    /// Fences are read as the shared reading does (`markdown::advance`). Failing example: a `~~~` line inside a backtick fence does not close it,
    /// so the `# 用語` heading inside is not read. Passing example: a fence of 4 backticks closed by 4 ends, and the section is read after it.
    #[test]
    fn list_reads_fences_as_the_shared_reading() {
        let hidden = "```\n~~~\n# 用語\n```\n- `x`\n  - 使わない: `y`\n";
        assert!(!scan_list(hidden).found_section);
        let shown = "````\n```\n# 用語\n````\n# 用語\n- `x`\n  - 使わない: `y`\n";
        let scanned = scan_list(shown);
        assert!(scanned.found_section);
        assert_eq!(scanned.terms.len(), 1);
    }

    /// The items, the words not to use, and the words checked in derived repositories are read as they are written.
    #[test]
    fn list_is_read_as_written() {
        let (terms, problems) = parse_terms(LIST);
        assert!(problems.is_empty());
        assert_eq!(terms.len(), 3);
        assert_eq!(terms[0].used, "バージョンを上げる");
        assert_eq!(terms[1].banned, ["出来事", "事象"]);
        assert!(terms[1].derived.is_empty(), "`無し` is empty");
        assert_eq!(terms[2].derived, ["起こし直"]);
        // A word outside the section is not read.
        assert!(terms.iter().all(|term| term.used != "文体"));
    }

    /// Each form that cannot be read fails, and the readable list of the same shape passes.
    #[test]
    fn unreadable_lists_fail_and_readable_pass() {
        let count = |text: &str| parse_terms(text).1.len();
        assert_eq!(count(LIST), 0);
        assert_eq!(count("# 文体\n\n本文。\n"), 1, "no section");
        assert_eq!(count("# 用語\n\n本文だけ。\n"), 1, "no entries");
        assert_eq!(
            count("# 用語\n\n- `a`\n  - 派生でもチェック: 無し\n"),
            1,
            "no `使わない` line"
        );
        assert_eq!(
            count("# 用語\n\n- `a`\n  - 使わない: `b`\n"),
            1,
            "no `派生でもチェック` line"
        );
        assert_eq!(
            count("# 用語\n\n- `a`\n  - 使わない: `b`\n  - 派生でもチェック: `c`\n"),
            1,
            "a `派生でもチェック` word is not in `使わない`"
        );
        assert_eq!(
            count("# 用語\n\n- `a`\n  - 使わない: `b`\n  - 派生でもチェック: `b`\n"),
            0,
            "passes if it is the same word"
        );
        assert_eq!(
            count("# 用語\n\n- a\n  - 使わない: `b`\n  - 派生でもチェック: 無し\n"),
            1,
            "no word to use"
        );
    }

    /// The list wrapped onto a continuation line is read as one field.
    #[test]
    fn wrapped_field_is_one_field() {
        let text = "# 用語\n\n- `a`\n  - 使わない: `b`・\n    `c`\n  - 派生でもチェック: `b`・\n    `c`\n";
        let (terms, problems) = parse_terms(text);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(terms[0].banned, ["b", "c"]);
        assert_eq!(terms[0].derived, ["b", "c"]);
    }
}
