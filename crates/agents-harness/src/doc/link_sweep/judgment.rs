//! Forms A to C, the judgments: the file name or the ADR number that a label claims differs from the target, or the
//! section name it claims and the anchor are different things. Each form returns the findings and the number of targets,
//! and `judgment_report` prints the three in order.

use std::sync::LazyLock;

use regex::Regex;

use super::{Entry, re};
use crate::doc::adr_rules;
use crate::doc::slug::slugify_heading;
use crate::msg;
use crate::pytext;

/// Form A — a label that claims to be `<file name>.md`.
static NAMED_FILE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"^([^\s\x1c-\x1f/]*/)*([^\s\x1c-\x1f/]+\.md)({}|$)",
        pytext::SPACE
    ))
    .unwrap()
});
/// Form B — a label that is `ADR NNNN` or the number alone.
static NAMED_ADR_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:ADR\s*)?(\d{3,4})$"));
/// Form C — compares after dropping the segments of a heading that are only a number.
static DROP_NUMS_RE: LazyLock<Regex> = LazyLock::new(|| re(r"(^|-)\d+(-|$)"));
static DASHES_RE: LazyLock<Regex> = LazyLock::new(|| re(r"--+"));

fn drop_nums(text: &str) -> String {
    DASHES_RE
        .replace_all(&DROP_NUMS_RE.replace_all(text, "${1}"), "-")
        .into_owned()
}

fn basename(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// A finding of a judgment (the line of the ledger and the reason).
pub struct Hit {
    pub entry: Entry,
    pub why: String,
}

/// Form A — the file name that the label claims differs from the target. Returns (the findings, the number of targets).
fn form_a(rows: &[Entry]) -> (Vec<Hit>, usize) {
    let mut total = 0;
    let mut hits = Vec::new();
    for row in rows {
        let Some(found) = NAMED_FILE_RE.captures(&row.text) else {
            continue;
        };
        total += 1;
        let named = &found[2];
        if named != basename(&row.target) {
            hits.push(Hit {
                entry: row.clone(),
                why: msg!(
                    "link_sweep.why_a",
                    "名乗り={named} 行き先={target}",
                    named = named,
                    target = row.target
                ),
            });
        }
    }
    (hits, total)
}

/// Form B — the ADR number that the label claims differs from the number of the target.
fn form_b(rows: &[Entry]) -> (Vec<Hit>, usize) {
    let mut total = 0;
    let mut hits = Vec::new();
    for row in rows {
        let Some(found) = NAMED_ADR_RE.captures(&row.text) else {
            continue;
        };
        total += 1;
        let digits = &found[1];
        let named = format!("{}{digits}", "0".repeat(4usize.saturating_sub(digits.chars().count())));
        let actual = adr_rules::adr_number_of(basename(&row.target))
            .map_or_else(|| msg!("link_sweep.not_adr", "(ADRでない)"), str::to_string);
        if named != actual {
            hits.push(Hit {
                entry: row.clone(),
                why: msg!(
                    "link_sweep.why_b",
                    "名乗り={named} 実際={actual} 行き先={target}",
                    named = named,
                    actual = actual,
                    target = row.target
                ),
            });
        }
    }
    (hits, total)
}

/// Form C — the label is `… / section name`, and the section name it claims and the anchor are different things.
fn form_c(rows: &[Entry]) -> (Vec<Hit>, usize) {
    let mut total = 0;
    let mut hits = Vec::new();
    for row in rows {
        if row.anchor.is_empty() || !row.text.contains(" / ") {
            continue;
        }
        total += 1;
        let section = row.text.split(" / ").skip(1).collect::<Vec<_>>().join(" / ");
        let (want, got) = (slugify_heading(&section), row.anchor.to_lowercase());
        let (left, right) = (drop_nums(&want), drop_nums(&got));
        if left != right && !right.contains(&left) && !left.contains(&right) {
            hits.push(Hit {
                entry: row.clone(),
                why: msg!(
                    "link_sweep.why_c",
                    "名乗り={section} slug={want} anchor={got}",
                    section = section,
                    want = want,
                    got = got
                ),
            });
        }
    }
    (hits, total)
}

/// The lines of the report of one judgment form (a blank line, the count, and then a line for each finding).
fn judgment_lines(name: &str, hits: &[Hit], total: usize) -> Vec<String> {
    let mut lines = vec![
        String::new(),
        msg!(
            "link_sweep.form_count",
            "{name}: {count} 件 / 対象 {total} 本",
            name = name,
            count = hits.len(),
            total = total
        ),
    ];
    for hit in hits {
        lines.push(format!(
            "  {}\t{}:{}\t{}",
            hit.entry.id, hit.entry.src, hit.entry.line, hit.why
        ));
    }
    lines
}

/// The lines of the report of forms A to C.
pub(super) fn judgment_report(rows: &[Entry]) -> Vec<String> {
    [
        (
            msg!("link_sweep.form_a", "形 A 表示が名乗るファイルと行き先が違う"),
            form_a(rows),
        ),
        (
            msg!("link_sweep.form_b", "形 B 表示が名乗る ADR 番号と行き先の番号が違う"),
            form_b(rows),
        ),
        (
            msg!("link_sweep.form_c", "形 C 名乗った節名とアンカーが別物"),
            form_c(rows),
        ),
    ]
    .iter()
    .flat_map(|(name, (hits, total))| judgment_lines(name, hits, *total))
    .collect()
}

#[cfg(test)]
mod tests {
    use super::super::entry;
    use super::*;

    #[test]
    fn judgment_lines_list_a_line_for_each_finding_after_the_count() {
        let hit = Hit {
            entry: entry("L0001", "a.md", "2"),
            why: "w".to_string(),
        };
        assert_eq!(
            judgment_lines("形 A", &[hit], 4),
            vec!["", "形 A: 1 件 / 対象 4 本", "  L0001\ta.md:2\tw"]
        );
        assert_eq!(judgment_lines("形 A", &[], 0), vec!["", "形 A: 0 件 / 対象 0 本"]);
    }

    #[test]
    fn judgment_report_has_the_three_forms_in_order() {
        let report = judgment_report(&[]);
        assert_eq!(report.len(), 6);
        assert!(report[1].starts_with("形 A "));
        assert!(report[3].starts_with("形 B "));
        assert!(report[5].starts_with("形 C "));
    }
}
