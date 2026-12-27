//! How a file is counted. Which files are test-only is decided by `crate::rusttests`, the same as for the other checks.
//!
//! The count is the lines before the first test module, leaving out blank lines and lines that start with `//`. The test
//! module is a `#[cfg(test)]` whose next line is `mod name {` (with its body in the same file). A `#[cfg(test)]` whose
//! next line is `mod name;` only declares a file, so it is skipped and the count goes on (→
//! docs/decisions/architecture.md#ファイルは-1-つの意味空間だけを持ち意味空間が-2-つ以上で読み通せない大きさのときだけ親と子に分ける).

use crate::rusttests::test_mods;

/// The count of lines of one text.
pub(super) fn counted(text: &str) -> usize {
    let mods = test_mods(text);
    let skipped: Vec<usize> = mods
        .iter()
        .filter(|(_, _, out_of_line)| *out_of_line)
        .flat_map(|(index, _, _)| [*index, index + 1])
        .collect();
    let end = mods
        .iter()
        .find(|(_, _, out_of_line)| !out_of_line)
        .map(|(index, _, _)| *index);
    text.split('\n')
        .enumerate()
        .take_while(|(index, _)| end.is_none_or(|end| *index < end))
        .filter(|(index, line)| {
            let line = line.trim();
            !skipped.contains(index) && !line.is_empty() && !line.starts_with("//")
        })
        .count()
}

/// The decision table of the count.
#[cfg(test)]
mod tests {
    use super::*;

    /// The count leaves out blank lines and `//` lines, and stops at a test module with a body in the same file.
    #[test]
    fn counts_the_lines_before_the_test_module() {
        let cases: &[(&str, &str, usize)] = &[
            (
                "blank lines and comments are excluded",
                "//! doc\n\nfn a() {}\n    // c\nfn b() {}\n",
                2,
            ),
            (
                "stops at a test mod",
                "fn a() {}\n#[cfg(test)]\nmod tests {\n    fn t() {}\n}\n",
                1,
            ),
            (
                "stops at a pub mod too",
                "fn a() {}\n#[cfg(test)]\npub mod testing {\n}\n",
                1,
            ),
            (
                "stops at a pub(crate) mod too",
                "fn a() {}\n#[cfg(test)]\npub(crate) mod t {\n}\n",
                1,
            ),
            ("counted when there is no test mark", "fn a() {}\nmod x {\n}\n", 3),
            (
                "counted when cfg(test) is not followed by a mod",
                "#[cfg(test)]\nfn a() {}\nfn b() {}\n",
                3,
            ),
            (
                "a mod that declares a file is skipped and counting goes on",
                "#[cfg(test)]\nmod audit;\nfn a() {}\nfn b() {}\n",
                2,
            ),
            (
                "stops at a test mod after a skipped declaration",
                "#[cfg(test)]\nmod probe;\nfn a() {}\n#[cfg(test)]\nmod tests {\n}\nfn z() {}\n",
                1,
            ),
            ("empty text", "", 0),
        ];
        for (label, text, want) in cases {
            assert_eq!(counted(text), *want, "{label}: {text:?}");
        }
    }
}
