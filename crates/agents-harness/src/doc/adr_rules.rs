//! What counts as an ADR, in one place: where the ADRs are, how the file name of an ADR reads, and which words say that an
//! ADR is withdrawn. The tools in `doc/` and the C23 item of `doctor` read these instead of each keeping a copy.
//!
//! - The place is `[docs] adr_dir`. Its default is written once, in `crates/agents-harness/src/config/defaults.rs`; an explicitly empty value falls
//!   back to that default (read from there, not written again here).
//! - The list is `[docs] adr_index`, or `<place>/README.md` when it is empty.
//! - The file name is `<4 digits>-<anything>.md`; the digits are the number. Whether the part after the hyphen is a slug
//!   is not asked (→ docs/decisions/docs-checks.md#adr-の番号の予約の置き場は-origin-の識別も鍵にする: a name in capitals or in
//!   Japanese is an ADR too, and `adr-next` must not hand its number out again).
//! - The words are Japanese and English together and are not switched by the language of the config. Where in a status the
//!   words are looked for is not decided here: the status check and `link-sweep` look anywhere (after dropping the section
//!   "replaces …"), and the backlink check looks only at the start (→
//!   docs/decisions/docs-checks.md#adr-の置き場とファイル名と取り下げの語は-1-か所に置く).

use std::sync::LazyLock;

use regex::Regex;

use crate::config::value::Value;
use crate::config::{self, defaults};

/// The words that say an ADR is withdrawn (4 in Japanese, 4 in English). Put it inside a group when it is joined with
/// other patterns.
pub const RETIRED_WORDS: &str = r"置き換え|廃止|却下|取り下げ|(?i:\b(?:superseded|deprecated|rejected|withdrawn)\b)";

static ADR_FILE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:^|/)([0-9]{4})-[^/]*\.md$").unwrap());

/// The place of the ADRs (`[docs] adr_dir`, without a trailing `/`).
pub fn adr_dir(values: &[(String, Value)]) -> String {
    let mut base = config::typed::text(values, "ADR_DIR");
    if base.is_empty()
        && let Some((_, Value::Str(default))) = defaults::defaults("docs")
            .into_iter()
            .find(|(key, _)| *key == "ADR_DIR")
    {
        base = default;
    }
    base.trim_end_matches('/').to_string()
}

/// The list of the ADRs (`[docs] adr_index`; `<place>/README.md` when it is empty).
pub fn adr_index(values: &[(String, Value)]) -> String {
    let index = config::typed::text(values, "ADR_INDEX");
    if index.is_empty() {
        format!("{}/README.md", adr_dir(values))
    } else {
        index
    }
}

/// The number of an ADR, from its file name or from a path that ends with it (`<dir>/0124-x.md` → `0124`). None if the
/// name is not an ADR's.
pub fn adr_number_of(name: &str) -> Option<&str> {
    ADR_FILE
        .captures(name)
        .and_then(|found| found.get(1))
        .map(|number| number.as_str())
}

/// Whether the path (repository-relative) is an ADR file directly or deeper inside `dir`.
pub fn is_adr_in(dir: &str, path: &str) -> bool {
    path.strip_prefix(dir)
        .and_then(|rest| rest.strip_prefix('/'))
        .is_some_and(|rest| adr_number_of(rest).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir_with(value: &str) -> Vec<(String, Value)> {
        vec![("ADR_DIR".to_string(), Value::str(value))]
    }

    #[test]
    fn number_of_a_name_or_a_path() {
        // Each pair: (name, expected). The first group is an ADR, the second is not.
        for (name, expected) in [
            ("0124-some-slug.md", Some("0124")),
            ("0124-Some.md", Some("0124")),
            ("0124-日本語の題.md", Some("0124")),
            ("some/dir/0124-x.md", Some("0124")),
            ("0124.md", None),
            ("124-a.md", None),
            ("12-a.md", None),
            ("01245-a.md", None),
            ("docs/adr/x0124-a.md", None),
            ("0124-a.txt", None),
            ("README.md", None),
        ] {
            assert_eq!(adr_number_of(name), expected, "{name}");
        }
    }

    #[test]
    fn dir_of_a_value_and_its_default() {
        assert_eq!(adr_dir(&dir_with("notes/adr")), "notes/adr");
        assert_eq!(adr_dir(&dir_with("notes/adr/")), "notes/adr");
        // An explicitly empty value, and a value that is not written at all, give the default.
        assert_eq!(adr_dir(&dir_with("")), "docs/adr");
        assert_eq!(adr_dir(&[]), "docs/adr");
    }

    #[test]
    fn path_in_a_dir() {
        assert!(is_adr_in("docs/adr", "docs/adr/0001-a.md"));
        assert!(!is_adr_in("docs/adr", "docs/adr/README.md"));
        assert!(!is_adr_in("docs/adr", "notes/adr/0001-a.md"));
        // A directory whose name only starts with the same letters is another directory.
        assert!(!is_adr_in("docs/adr", "docs/adr2/0001-a.md"));
        assert!(is_adr_in("notes/adr", "notes/adr/0001-a.md"));
    }
}
