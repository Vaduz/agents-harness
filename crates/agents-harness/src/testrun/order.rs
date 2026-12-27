//! The order the executables start in: the longest of the last run first, so that no long one starts when the others are nearly done. The times of the last run
//! are kept in a file under the target directory. The file only orders: what runs is decided by cargo alone.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use super::cargo::Test;
use super::pool::Outcome;
use crate::private_dir;

/// Lines of `<seconds>\t<name>`. None when a line is something else.
fn parse(text: &str) -> Option<BTreeMap<&str, f64>> {
    text.lines()
        .map(|line| {
            let (seconds, name) = line.split_once('\t')?;
            Some((name, seconds.parse().ok()?))
        })
        .collect()
}

/// Orders `tests` by the times in `text`, longest first. Left as they are when the times are of another set of executables.
fn by_times(tests: &mut [Test], text: &str) {
    let Some(times) = parse(text) else { return };
    if times.len() != tests.len() || !tests.iter().all(|test| times.contains_key(test.name.as_str())) {
        return;
    }
    tests.sort_by(|a, b| times[b.name.as_str()].total_cmp(&times[a.name.as_str()]));
}

/// Orders by `file`. A file that is missing or unreadable says nothing and changes nothing.
pub fn sort(tests: &mut [Test], file: &Path) {
    if let Ok(text) = fs::read_to_string(file) {
        by_times(tests, &text);
    }
}

/// Keeps the times of a whole run. A file that cannot be written only loses the order of the next run.
pub fn save(file: &Path, outcomes: &[Outcome]) {
    let mut text = String::new();
    for outcome in outcomes {
        let _ = writeln!(text, "{:.3}\t{}", outcome.seconds, outcome.name);
    }
    if let Some(dir) = file.parent() {
        let _ = fs::create_dir_all(dir);
    }
    // Written beside and renamed, so a run that reads it at the same moment sees a whole file.
    let beside = file.with_extension(private_dir::writer_mark());
    if fs::write(&beside, text).is_ok() {
        let _ = fs::rename(&beside, file);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testrun::record::Record;

    fn names(text: &str) -> Vec<String> {
        let mut tests: Vec<Test> = ["a", "b", "c"]
            .iter()
            .map(|name| Test {
                name: (*name).to_string(),
                record: Record {
                    executable: "/x".into(),
                    args: Vec::new(),
                    cwd: "/".into(),
                    env: Vec::new(),
                },
            })
            .collect();
        by_times(&mut tests, text);
        tests.into_iter().map(|test| test.name).collect()
    }

    #[test]
    fn the_longest_of_the_last_run_starts_first() {
        assert_eq!(names("1.0\ta\n9.0\tb\n5.0\tc\n"), ["b", "c", "a"]);
    }

    #[test]
    fn times_of_another_set_or_a_broken_file_leave_the_order() {
        for text in [
            "9.0\tb\n5.0\tc\n",
            "9.0\tb\n5.0\tc\n1.0\td\n",
            "9.0\tb\n5.0\tc\nx\ta\n",
            "",
        ] {
            assert_eq!(names(text), ["a", "b", "c"], "{text:?}");
        }
    }
}
