//! Reads an lcov report: for each source file, the execution count of each instrumented line.

use std::collections::BTreeMap;
use std::path::Path;

/// Line number → how many times the line ran.
pub type Lines = BTreeMap<u32, u64>;

/// A path in the report relative to `root` (a path outside `root` is returned as it is).
fn relative(path: &str, root: &Path) -> String {
    let given = Path::new(path);
    if let Ok(rest) = given.strip_prefix(root) {
        return rest.to_string_lossy().into_owned();
    }
    if let Ok(canonical) = root.canonicalize()
        && let Ok(rest) = given.strip_prefix(&canonical)
    {
        return rest.to_string_lossy().into_owned();
    }
    path.to_string()
}

/// Parses the report. A file listed twice and a line listed twice keep the larger count (a generic function is
/// instrumented once per instance, and the line has run if any instance ran it).
pub fn parse(text: &str, root: &Path) -> BTreeMap<String, Lines> {
    let mut files: BTreeMap<String, Lines> = BTreeMap::new();
    let mut current: Option<String> = None;
    for line in text.lines() {
        if let Some(path) = line.strip_prefix("SF:") {
            let rel = relative(path.trim(), root);
            files.entry(rel.clone()).or_default();
            current = Some(rel);
        } else if let Some(data) = line.strip_prefix("DA:") {
            let Some(file) = current.as_ref() else { continue };
            let mut parts = data.split(',');
            let (Some(number), Some(count)) = (parts.next(), parts.next()) else {
                continue;
            };
            let (Ok(number), Ok(count)) = (number.trim().parse::<u32>(), count.trim().parse::<u64>()) else {
                continue;
            };
            let lines = files.entry(file.clone()).or_default();
            let slot = lines.entry(number).or_insert(0);
            *slot = (*slot).max(count);
        } else if line == "end_of_record" {
            current = None;
        }
    }
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_lines_and_makes_paths_relative_to_the_root() {
        let text = "TN:\nSF:/repo/src/a.rs\nFN:1,f\nDA:1,3\nDA:2,0\nLF:2\nLH:1\nend_of_record\nSF:/elsewhere/b.rs\nDA:7,1\nend_of_record\n";
        let files = parse(text, Path::new("/repo"));
        assert_eq!(files["src/a.rs"], BTreeMap::from([(1, 3), (2, 0)]));
        assert_eq!(files["/elsewhere/b.rs"], BTreeMap::from([(7, 1)]));
    }

    #[test]
    fn a_repeated_line_keeps_the_larger_count_and_broken_rows_are_skipped() {
        let text = "SF:a.rs\nDA:1,0\nDA:1,4\nDA:x,1\nDA:2\nDA:3,-1\nend_of_record\nDA:9,9\n";
        let files = parse(text, Path::new("/repo"));
        assert_eq!(files["a.rs"], BTreeMap::from([(1, 4)]));
        assert_eq!(files.len(), 1, "a DA row outside a record belongs to no file");
    }
}
