//! Reading the unified diff of `git diff` and `git log -p`: the one place that knows its form, and the arguments that keep
//! the settings of the user from changing it. Pure; starting git belongs to `process::git`.

/// The configuration that goes before the subcommand: names are not escaped byte by byte, and paths are relative to the
/// top of the repository. Given as configuration, not as `--no-relative`: a git that does not know a key ignores it, and
/// fails on a flag it does not know.
pub const CONFIG: [&str; 4] = ["-c", "core.quotePath=false", "-c", "diff.relative=false"];

/// The arguments for every `git diff` or `git log` whose output is read. `--no-color`, `--no-ext-diff` and `--no-textconv`
/// keep the lines the ones in the files, the prefixes are what [`read`] expects (they override `diff.noprefix` and
/// `diff.mnemonicPrefix`).
pub const FORM: [&str; 7] = [
    "--no-color",
    "--no-ext-diff",
    "--no-textconv",
    "--src-prefix=a/",
    "--dst-prefix=b/",
    "--inter-hunk-context=0",
    "--submodule=short",
];

/// One thing [`read`] finds.
#[derive(Debug, PartialEq, Eq)]
pub enum Line<'a> {
    /// The header `+++ …` that names the new file of the hunks after it, without `b/`. A deleted file has none.
    File(&'a str),
    /// A line the new file gains, with its number there.
    Added { number: u32, text: &'a str },
    /// A line outside the hunks that is not a file header, such as the line a `--format` of `git log` prints.
    Outside(&'a str),
}

/// Reads a diff made with [`FORM`]. A hunk ends where the counts of its header say, so a line inside it that looks like a
/// header (an added `++ x` is printed as `+++ x`) is read as what it is. The context that `GIT_DIFF_OPTS` can still add is
/// counted in the line numbers and not reported.
pub fn read<'a>(diff: &'a str, mut each: impl FnMut(Line<'a>)) {
    // The lines still to come from the old and the new file of the current hunk, and the number of the next new line.
    let (mut old, mut new, mut number) = (0u32, 0u32, 0u32);
    for line in diff.split('\n') {
        if old > 0 || new > 0 {
            if let Some(text) = line.strip_prefix('+') {
                each(Line::Added { number, text });
                (new, number) = (new.saturating_sub(1), number + 1);
            } else if line.starts_with('-') {
                old = old.saturating_sub(1);
            } else if !line.starts_with('\\') {
                // Context: a space, or nothing with `diff.suppressBlankEmpty`.
                (old, new, number) = (old.saturating_sub(1), new.saturating_sub(1), number + 1);
            }
        } else if let Some(header) = line.strip_prefix("@@ ") {
            let mut ranges = header.split(' ');
            let before = ranges.next().and_then(|part| range(part, '-'));
            let after = ranges.next().and_then(|part| range(part, '+'));
            if let (Some((_, before)), Some((start, after))) = (before, after) {
                (old, new, number) = (before, after, start);
            }
        } else if let Some(path) = line.strip_prefix("+++ ") {
            if path != "/dev/null" {
                // A name with a space is followed by a tab.
                let name = path.strip_prefix("b/").unwrap_or(path);
                each(Line::File(name.split('\t').next().unwrap_or(name)));
            }
        } else {
            each(Line::Outside(line));
        }
    }
}

/// `-a,b` or `+c,d` → (start, count). A count that is left out is 1.
fn range(part: &str, sign: char) -> Option<(u32, u32)> {
    let mut numbers = part.strip_prefix(sign)?.split(',');
    let start = numbers.next()?.parse().ok()?;
    let count = match numbers.next() {
        Some(count) => count.parse().ok()?,
        None => 1,
    };
    Some((start, count))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn added(diff: &str) -> Vec<(String, u32, String)> {
        let (mut file, mut found) = (String::new(), Vec::new());
        read(diff, |line| match line {
            Line::File(name) => file = name.to_string(),
            Line::Added { number, text } => found.push((file.clone(), number, text.to_string())),
            Line::Outside(_) => {}
        });
        found
    }

    fn row(file: &str, number: u32, text: &str) -> (String, u32, String) {
        (file.to_string(), number, text.to_string())
    }

    #[test]
    fn an_added_line_that_looks_like_a_header_is_read_as_a_line_and_the_later_hunks_stay() {
        let diff =
            "diff --git a/a.rs b/a.rs\n--- a/a.rs\n+++ b/a.rs\n@@ -1,0 +2 @@\n+++ b/other.rs\n@@ -5,0 +7 @@\n+x\n";
        assert_eq!(added(diff), [row("a.rs", 2, "++ b/other.rs"), row("a.rs", 7, "x")]);
    }

    #[test]
    fn context_counts_in_the_numbers_and_is_not_added() {
        let diff = "+++ b/a.rs\n@@ -1,3 +1,4 @@\n-a\n+b\n c\n\n+d\n\\ No newline at end of file\n";
        assert_eq!(added(diff), [row("a.rs", 1, "b"), row("a.rs", 4, "d")]);
    }

    #[test]
    fn a_deleted_file_has_no_lines_and_a_name_with_a_space_loses_the_tab() {
        let diff = "--- a/gone.rs\n+++ /dev/null\n@@ -1 +0,0 @@\n-x\n--- a/b c.rs\n+++ b/b c.rs\t\n@@ -0,0 +1 @@\n+y\n";
        assert_eq!(added(diff), [row("b c.rs", 1, "y")]);
    }

    #[test]
    fn a_line_outside_the_hunks_is_passed_on() {
        let mut outside = Vec::new();
        read("\u{1}abc\n+++ b/a\n@@ -0,0 +1 @@\n+\u{1}not a marker", |line| {
            if let Line::Outside(text) = line {
                outside.push(text);
            }
        });
        assert_eq!(outside, ["\u{1}abc"]);
    }
}
