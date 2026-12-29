//! Whether the table of contents points to all the headings of `[docs] roots`.

use crate::doc::check_docs::reason;
use std::collections::BTreeSet;
use std::fs;

use super::markdown::{extract_links, link_destination};
use crate::config;
use crate::config::value::Value;
use crate::doc::check_docs::{Problem, problem};
use crate::doc::common;
use crate::doc::slug::heading_entries;
use crate::msg;

/// The depth of headings the index must point to (`[docs] index_heading_depth`). 0 reads as the default in the table of
/// defaults (the number is not written here), and a negative value reads as 0 (no heading).
fn heading_depth(values: &[(String, Value)]) -> usize {
    match config::typed::int(values, "INDEX_HEADING_DEPTH") {
        0 => config::defaults::int("docs", "INDEX_HEADING_DEPTH").max(0) as usize,
        depth => depth.max(0) as usize,
    }
}

/// Whether the table of contents points to all the headings of `[docs] roots`.
pub fn check_index_coverage(values: &[(String, Value)]) -> Vec<Problem> {
    let root = common::root();
    let index_rel = config::typed::text(values, "INDEX");
    let index_body = if index_rel.is_empty() {
        None
    } else {
        common::read_text(&root.join(&index_rel))
    };
    let Some(index_body) = index_body else {
        return vec![problem(
            &index_rel,
            0,
            "",
            reason::MISSING_INDEX,
            &msg!("docs.missing_index", "目次のファイルを読み取れない"),
        )];
    };
    let mut pointed: BTreeSet<(String, String)> = BTreeSet::new();
    for link in extract_links(&index_body) {
        let Some(anchor) = link.anchor else { continue };
        if link.target.is_empty() {
            continue;
        }
        if let Some(shown) = common::shown(&link_destination(&index_rel, &link.target)) {
            pointed.insert((shown, anchor));
        }
    }
    let depth = heading_depth(values);
    let mut problems = Vec::new();
    for root_name in config::typed::texts(values, "ROOTS") {
        let directory = root.join(&root_name);
        if !directory.is_dir() {
            continue;
        }
        let Ok(entries) = fs::read_dir(&directory) else {
            continue;
        };
        let mut names: Vec<std::ffi::OsString> = entries
            .filter_map(Result::ok)
            .map(|entry| entry.file_name())
            .filter(|name| name.as_encoded_bytes().ends_with(b".md"))
            .collect();
        names.sort();
        for name in names {
            let path = directory.join(&name);
            // What is counted is the repository-relative name (so that the same file excluded from git's list is not
            // counted twice).
            let relative = common::pure(path.strip_prefix(root).unwrap_or(&path));
            if common::skip_unreadable(relative.as_os_str()) {
                continue;
            }
            let rel = relative.to_string_lossy().into_owned();
            let Some(body) = common::read_text(&path) else { continue };
            for (_, title, anchor) in heading_entries(&body, depth) {
                if !pointed.contains(&(rel.clone(), anchor.clone())) {
                    problems.push(problem(
                        &index_rel,
                        0,
                        &format!("{rel}#{anchor}"),
                        reason::NOT_IN_INDEX,
                        &msg!(
                            "docs.not_in_index",
                            "{rel} の見出し「{title}」へのリンクが目次に無い",
                            rel = rel,
                            title = title
                        ),
                    ));
                }
            }
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::values_of;

    fn depth_of(configured: i64) -> usize {
        heading_depth(&values_of("docs", &[("INDEX_HEADING_DEPTH", Value::Int(configured))]))
    }

    #[test]
    fn heading_depth_reads_the_table_value_for_0_and_nothing_for_a_negative() {
        // Failing-side examples: 0 is out of range and reads as the table's value; a negative value reads as 0.
        let table = config::defaults::int("docs", "INDEX_HEADING_DEPTH") as usize;
        assert!(table > 0);
        assert_eq!(depth_of(0), table);
        assert_eq!(depth_of(-1), 0);
    }

    #[test]
    fn heading_depth_reads_a_value_in_range_as_it_is() {
        // Passing examples: a positive value is read as written, whether it is the table's value or not.
        let table = config::defaults::int("docs", "INDEX_HEADING_DEPTH");
        assert_eq!(depth_of(table + 1), table as usize + 1);
        assert_eq!(depth_of(1), 1);
        assert_eq!(depth_of(table), table as usize);
    }

    #[test]
    fn the_default_is_read_from_the_table_without_a_copy() {
        // The unset key reads as the table's value (values_of fills it in).
        let unset = values_of("docs", &[]);
        assert_eq!(
            heading_depth(&unset),
            config::defaults::int("docs", "INDEX_HEADING_DEPTH") as usize
        );
    }
}
