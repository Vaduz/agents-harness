//! The numbers: the number of an ADR file and of a reservation, the next free number, and the reservation of a number. A
//! reservation is created in a way that fails if the file already exists (create_new), so when two processes come at
//! the same moment only one of them wins.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

use super::location::checked_reserve_dir;
use super::remote::remote_numbers;
use crate::clock;
use crate::doc::adr_rules;
use crate::msg;
use crate::private_dir;
use crate::pyjson::{self, value::Json};

static RESERVED_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^([0-9]{4})\.json$").unwrap());

/// `0124-<slug>.md` → 124. None if it is not an ADR. What follows the number is not restricted to the form of a slug: a
/// file the check of `harness docs` counts as an ADR (it starts with 4 digits and `-`) must keep its number from being
/// taken again.
pub(super) fn adr_number_of(name: &str) -> Option<u32> {
    adr_rules::adr_number_of(name).and_then(|number| number.parse().ok())
}

/// `<NNNN>.json` → that number.
fn reserved_number_of(name: &str) -> Option<u32> {
    RESERVED_RE.captures(name).and_then(|found| found[1].parse().ok())
}

pub(super) fn format_number(value: u32) -> String {
    format!("{value:04}")
}

/// A free number. It starts from the one after the larger of the maximum on disk and the maximum in the reservations
/// (gaps are not filled).
fn first_free_number(taken: &[u32], reserved: &[u32]) -> u32 {
    taken.iter().chain(reserved).max().map_or(1, |most| most + 1)
}

fn numbers_in(dir: &Path, parse: fn(&str) -> Option<u32>) -> Vec<u32> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().to_str().and_then(parse))
        .collect()
}

/// The numbers on the disk of this clone.
pub(super) fn taken_numbers(adr_dir: &Path) -> Vec<u32> {
    numbers_in(adr_dir, adr_number_of)
}

/// The numbers a new ADR must not take: those on the disk and those on the default branch of origin.
pub(super) fn unavailable_numbers(adr_dir: &Path) -> Vec<u32> {
    let mut numbers = taken_numbers(adr_dir);
    numbers.extend(remote_numbers(adr_dir));
    numbers
}

pub(super) fn reserved_numbers(dir: &Path) -> Vec<u32> {
    numbers_in(dir, reserved_number_of)
}

/// The reason a reservation cannot be written (shared by the write and the open).
fn cannot_write(directory: &Path, err: &std::io::Error) -> String {
    msg!(
        "adr_next.cannot_write",
        "予約を書けない（{dir}）: {err}",
        dir = directory.display(),
        err = err
    )
}

/// Takes one free number and reserves it. Moves on to the next number until one can be taken. Returns (the number, the
/// path of the reservation) or the reason for stopping.
pub(super) fn reserve(adr_dir: &Path, slug: &str) -> Result<(u32, PathBuf), String> {
    let directory = checked_reserve_dir()?;
    private_dir::make_dir(&directory)?;
    let candidate = first_free_number(&unavailable_numbers(adr_dir), &reserved_numbers(&directory));
    for value in candidate..candidate + 100 {
        let path = directory.join(format!("{}.json", format_number(value)));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut handle) => {
                let body = Json::object(vec![
                    ("slug", Json::str(slug)),
                    ("pid", Json::Int(i64::from(std::process::id()))),
                    ("at", Json::str(&clock::local(clock::now(), 'T'))),
                ]);
                handle
                    .write_all(pyjson::dump::dumps_with(&body, None, false).as_bytes())
                    .map_err(|err| cannot_write(&directory, &err))?;
                return Ok((value, path));
            }
            // Taken by someone else: go on to the next number
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(err) => {
                return Err(cannot_write(&directory, &err));
            }
        }
    }
    Err(msg!(
        "adr_next.no_free",
        "空いている番号が無い（予約が上限に達している）"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_names() {
        assert_eq!(adr_number_of("0124-some-slug.md"), Some(124));
        // What follows the number is not restricted (the check of `harness docs` counts it as an ADR).
        assert_eq!(adr_number_of("0124-Some.md"), Some(124));
        assert_eq!(adr_number_of("0124-日本語の題.md"), Some(124));
        assert_eq!(adr_number_of("0124.md"), None);
        assert_eq!(adr_number_of("124-a.md"), None);
        assert_eq!(adr_number_of("01245-a.md"), None);
        assert_eq!(adr_number_of("README.md"), None);
        assert_eq!(reserved_number_of("0128.json"), Some(128));
        assert_eq!(reserved_number_of("128.json"), None);
        assert_eq!(first_free_number(&[], &[]), 1);
        assert_eq!(first_free_number(&[3, 7], &[5]), 8);
        assert_eq!(first_free_number(&[3], &[9]), 10);
        assert_eq!(format_number(5), "0005");
    }

    #[test]
    fn the_reason_a_reservation_cannot_be_written_names_the_directory_and_the_error() {
        // Passing example: the directory and the error appear in the text. Failing example: another directory does not.
        let err = std::io::Error::other("disk full");
        let text = cannot_write(Path::new("/reserve/here"), &err);
        assert!(text.contains("/reserve/here"), "{text}");
        assert!(text.contains("disk full"), "{text}");
        assert!(!text.contains("/reserve/there"), "{text}");
    }
}
