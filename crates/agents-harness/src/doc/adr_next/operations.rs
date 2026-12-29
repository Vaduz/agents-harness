//! The operations of the subcommand: reading `--dir`, `--list` (the reserved numbers and the largest number on disk),
//! `--release` (giving back a reservation), and the reservation of a number for a slug. The messages that stop the run
//! are printed to standard error and the exit code is 1.

use std::fs;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use super::location::checked_reserve_dir;
use super::numbers::{format_number, reserve, reserved_numbers, taken_numbers};
use super::remote::remote_numbers;
use crate::doc::common;
use crate::msg;

static SLUG_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z0-9]+(?:-[a-z0-9]+)*$").unwrap());

/// Python's `raise SystemExit(message)` (prints to standard error and exits with 1).
fn exit_with(message: &str) -> i32 {
    eprintln!("{message}");
    1
}

/// A usage error (no slug, `--release` without an integer, a slug that is not kebab-case): prints to standard error and exits with 2.
/// Nothing is reserved or removed.
fn usage_error(message: &str) -> i32 {
    eprintln!("{message}");
    2
}

/// Reads `--dir <path>` and returns (the path, the arguments without the two). A `--dir` with nothing after it is not
/// read and stays in the arguments.
pub(super) fn take_dir(args: &[String]) -> (Option<String>, Vec<String>) {
    let mut rest: Vec<String> = args.to_vec();
    if let Some(at) = rest.iter().position(|arg| arg == "--dir")
        && at + 1 < rest.len()
    {
        let dir = rest[at + 1].clone();
        rest.drain(at..at + 2);
        return (Some(dir), rest);
    }
    (None, rest)
}

/// `--list`: prints the reservation directory, the reserved numbers, the largest number on disk and the largest number on the default branch of origin. Returns 0.
pub(super) fn list(adr_dir: &Path) -> i32 {
    let directory = match checked_reserve_dir() {
        Ok(directory) => directory,
        Err(why) => return exit_with(&why),
    };
    let mut rows = reserved_numbers(&directory);
    rows.sort_unstable();
    println!(
        "{}",
        msg!(
            "adr_next.reserve_dir",
            "予約のディレクトリ: {dir}",
            dir = directory.display()
        )
    );
    let reserved: Vec<String> = rows.into_iter().map(format_number).collect();
    let none = || msg!("adr_next.none", "（無し）");
    println!(
        "{}",
        msg!(
            "adr_next.reserved",
            "予約されている番号: {numbers}",
            numbers = if reserved.is_empty() {
                none()
            } else {
                reserved.join(" ")
            }
        )
    );
    let most = taken_numbers(adr_dir).into_iter().max();
    println!(
        "{}",
        msg!(
            "adr_next.max_on_disk",
            "ディスクにある最大: {number}",
            number = most.map_or_else(none, format_number)
        )
    );
    let remote = remote_numbers(adr_dir).into_iter().max();
    println!(
        "{}",
        msg!(
            "adr_next.max_on_origin",
            "origin の既定の branch にある最大: {number}",
            number = remote.map_or_else(none, format_number)
        )
    );
    0
}

/// Reads the number after `--release` (at position `at`). Returns the number, or the message to print when there is none
/// or it is not an integer.
fn release_number(args: &[String], at: usize) -> Result<u32, String> {
    let Some(number) = args.get(at + 1) else {
        return Err(msg!(
            "adr_next.release_needs_number",
            "--release には番号が要る（例: --release 0005）"
        ));
    };
    number.trim().parse::<u32>().map_err(|_| {
        msg!(
            "adr_next.release_not_integer",
            "--release の値が整数でない: {value}（例: --release 0005）",
            value = crate::pytext::py_repr_str(number)
        )
    })
}

/// `--release <number>`: removes the reservation of the number. A number that is not reserved is not an error (prints it
/// and returns 0).
pub(super) fn release(args: &[String], at: usize) -> i32 {
    let value = match release_number(args, at) {
        Ok(value) => value,
        Err(message) => return usage_error(&message),
    };
    let target = match checked_reserve_dir() {
        Ok(directory) => directory.join(format!("{}.json", format_number(value))),
        Err(why) => return exit_with(&why),
    };
    let name = target
        .file_name()
        .map_or_default(|name| name.to_string_lossy().into_owned());
    match fs::remove_file(&target) {
        Ok(()) => {
            println!("{}", msg!("adr_next.released", "番号を返した: {name}", name = name));
            0
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            println!(
                "{}",
                msg!("adr_next.not_reserved", "予約されていない: {name}", name = name)
            );
            0
        }
        Err(err) => exit_with(&msg!("adr_next.cannot_release", "番号を返せない: {err}", err = err)),
    }
}

/// The slug: the first argument that does not start with `-`.
pub(super) fn find_slug(args: &[String]) -> Option<String> {
    args.iter().find(|arg| !arg.starts_with('-')).cloned()
}

/// If there is no slug, prints the description to standard error and stops. One newline is added
/// to the end of the description. Returns 2.
pub(super) fn no_slug() -> i32 {
    usage_error(&format!("{}\n", super::description()))
}

/// Checks that the slug is kebab-case (lowercase letters, digits and hyphens). Returns the message to print when it is not.
fn check_slug(slug: &str) -> Result<(), String> {
    if SLUG_RE.is_match(slug) {
        return Ok(());
    }
    Err(msg!(
        "adr_next.bad_slug",
        "slug は kebab-case（英小文字・数字・ハイフン）で指定する: {slug}",
        slug = slug
    ))
}

/// Reserves a number for the slug and prints the path of the ADR file (to standard output) and the note on the
/// reservation (to standard error). Returns 0, 2 when the slug is not in the right form (a usage error), or 1 when the reservation fails.
pub(super) fn reserve_slug(root: &Path, adr_dir: &Path, slug: &str) -> i32 {
    // The form of the slug is checked before the reservation, so a refused slug leaves no reservation.
    if let Err(message) = check_slug(slug) {
        return usage_error(&message);
    }
    let (value, path) = match reserve(adr_dir, slug) {
        Ok(found) => found,
        Err(message) => return exit_with(&message),
    };
    let file = adr_dir.join(format!("{}-{slug}.md", format_number(value)));
    let shown = file.strip_prefix(root).map_or_else(|_| file.clone(), Path::to_path_buf);
    println!("{}", common::pure(&shown).display());
    eprintln!(
        "{}",
        msg!(
            "adr_next.reserved_note",
            "（予約: {path}。使わないなら --release {number} で返す）",
            path = path.display(),
            number = format_number(value)
        )
    );
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn take_dir_reads_the_value_and_removes_both() {
        use crate::test_support::strings;
        // `--dir <path>` is read from any position and removed with its value.
        assert_eq!(
            take_dir(&strings(&["--dir", "x/adr", "slug"])),
            (Some("x/adr".to_string()), strings(&["slug"]))
        );
        assert_eq!(
            take_dir(&strings(&["slug", "--dir", "x/adr", "--list"])),
            (Some("x/adr".to_string()), strings(&["slug", "--list"]))
        );
        // Without `--dir`, or with nothing after it, nothing is read and the arguments stay as they are.
        assert_eq!(take_dir(&strings(&["slug"])), (None, strings(&["slug"])));
        assert_eq!(
            take_dir(&strings(&["slug", "--dir"])),
            (None, strings(&["slug", "--dir"]))
        );
    }

    #[test]
    fn release_number_reads_an_integer() {
        use crate::test_support::strings;
        assert_eq!(release_number(&strings(&["--release", "0005"]), 0), Ok(5));
        assert_eq!(release_number(&strings(&["--release", " 12 "]), 0), Ok(12));
        // No number, or not an integer: the message to print (in the display language, without Python's `int()` text).
        assert!(release_number(&strings(&["--release"]), 0).is_err());
        assert_eq!(
            release_number(&strings(&["--release", "abc"]), 0),
            Err("--release の値が整数でない: 'abc'（例: --release 0005）".to_string())
        );
        assert!(release_number(&strings(&["--release", "-1"]), 0).is_err());
    }

    #[test]
    fn find_slug_skips_options() {
        use crate::test_support::strings;
        assert_eq!(find_slug(&strings(&["my-slug"])), Some("my-slug".to_string()));
        assert_eq!(
            find_slug(&strings(&["--dir", "--x", "my-slug"])),
            Some("my-slug".to_string())
        );
        assert_eq!(find_slug(&strings(&["--x", "a", "b"])), Some("a".to_string()));
        assert_eq!(find_slug(&strings(&[])), None);
        assert_eq!(find_slug(&strings(&["--x", "-y"])), None);
    }

    #[test]
    fn check_slug_accepts_kebab_case_only() {
        for slug in ["a", "my-slug", "adr-2", "0-1"] {
            assert!(check_slug(slug).is_ok(), "{slug:?}");
        }
        for slug in ["My-slug", "my_slug", "-a", "a-", "a--b", "a b", ""] {
            let message = check_slug(slug).expect_err(slug);
            assert!(!message.contains("ValueError"), "{message:?}");
            assert!(message.ends_with(slug), "{message:?}");
        }
    }
}
