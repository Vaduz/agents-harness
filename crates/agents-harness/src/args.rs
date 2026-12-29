//! Reading the arguments that every subcommand reads the same way. Placed in the crate root so that the Node checkers'
//! launcher (`node_checks`) and the developer subcommands (`devtools`) can read it without depending on each other.

pub(crate) mod accepted;

/// Whether the first argument asks for the description (`-h` or `--help`). Only the first one counts; the rest go to the
/// checker or to the subcommand's own parser.
pub(crate) fn wants_help(rest: &[String]) -> bool {
    rest.first().is_some_and(|arg| arg == "-h" || arg == "--help")
}

/// The first argument that starts with `-` and is not a flag the subcommand reads. `known` are the flags it reads (an entry that ends
/// with `=` is a prefix, for the `--name=value` form), and `valued` are the flags among them that take the next argument as the value
/// (the value is skipped even if it starts with `-`, such as a negative number). The arguments that do not start with `-` are the
/// subcommand's own positional arguments and are not looked at.
pub(crate) fn unknown_flag<'a>(args: &'a [String], known: &[&str], valued: &[&str]) -> Option<&'a str> {
    let mut skip = false;
    for arg in args {
        if skip {
            skip = false;
            continue;
        }
        if !arg.starts_with('-') {
            continue;
        }
        if valued.contains(&arg.as_str()) {
            skip = true;
        } else if !known
            .iter()
            .any(|flag| arg == flag || (flag.ends_with('=') && arg.starts_with(flag)))
        {
            return Some(arg);
        }
    }
    None
}

/// The first word past the `max` words that the subcommand takes. A word is an argument that is neither a flag (it does not start
/// with `-`) nor the value of a flag in `valued`.
pub(crate) fn surplus_word<'a>(args: &'a [String], valued: &[&str], max: usize) -> Option<&'a str> {
    let mut skip = false;
    let mut taken = 0;
    for arg in args {
        if skip {
            skip = false;
        } else if arg.starts_with('-') {
            skip = valued.contains(&arg.as_str());
        } else if taken == max {
            return Some(arg);
        } else {
            taken += 1;
        }
    }
    None
}

/// Stops the subcommand `name` on an argument that its row of `accepted::of` does not take (see `refuse_args_in`). A name that has no row there is a mistake in the code.
pub(crate) fn refuse_args(name: &str, args: &[String]) -> Option<i32> {
    let (known, valued, words) = accepted::of(name).expect("a subcommand that has no row in accepted::of");
    refuse_args_in(name, args, known, valued, words)
}

/// Stops a subcommand that reads only what it knows: when `args` holds an unknown flag, or more words than `words`, prints which one
/// on standard error with how to see the usage and returns the exit code 2 (nothing is run and nothing is written). `None` when
/// every argument is taken.
pub(crate) fn refuse_args_in(
    name: &str,
    args: &[String],
    known: &[&str],
    valued: &[&str],
    words: usize,
) -> Option<i32> {
    let arg = unknown_flag(args, known, valued).or_else(|| surplus_word(args, valued, words))?;
    Some(refuse(name, arg))
}

/// Prints the refusal of `arg` by the subcommand `name` and returns the exit code 2.
pub(crate) fn refuse(name: &str, arg: &str) -> i32 {
    eprintln!("{}", refusal(name, arg));
    2
}

/// The line that refuses `arg` of the subcommand `name`.
fn refusal(name: &str, arg: &str) -> String {
    crate::msg!(
        "cli.unknown_flag",
        "知らない引数: {arg}（使い方は harness {name} --help）",
        arg = arg,
        name = name
    )
}

/// The refusal of the first word after the verb `help` of the subcommand `name`, whose verbs have their own usage only through `-h`.
/// `Ok` when `args` do not start with `help`, or nothing but `-h` and `--help` follows it.
pub(crate) fn nothing_after_help(name: &str, args: &[String]) -> Result<(), String> {
    match args.split_first() {
        Some((verb, rest)) if verb == "help" => match rest.iter().find(|arg| *arg != "-h" && *arg != "--help") {
            Some(arg) => Err(refusal(name, arg)),
            None => Ok(()),
        },
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::strings;

    #[test]
    fn wants_help_looks_only_at_the_first_argument() {
        assert!(wants_help(&strings(&["--help"])));
        assert!(wants_help(&strings(&["-h", "x"])));
        // Examples that fail: no argument, another first argument, and a help flag that is not first (it goes to the checker).
        assert!(!wants_help(&[]));
        assert!(!wants_help(&strings(&["--json", "--help"])));
        assert!(!wants_help(&strings(&["--helpx"])));
    }

    #[test]
    fn wants_help_looks_at_the_first_argument_only() {
        let args = |list: &[&str]| list.iter().map(std::string::ToString::to_string).collect::<Vec<_>>();
        // Passing example: -h and --help as the first argument.
        assert!(wants_help(&args(&["-h"])));
        assert!(wants_help(&args(&["--help", "--keep"])));
        // Failing example: no arguments, other flags, and --help in the second place (it is a usage error in `parse`).
        assert!(!wants_help(&args(&[])));
        assert!(!wants_help(&args(&["--keep"])));
        assert!(!wants_help(&args(&["--keep", "--help"])));
    }

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn help_is_asked_only_by_the_first_argument() {
        assert!(wants_help(&args(&["--help"])));
        assert!(wants_help(&args(&["-h", "v1.0.0"])));
        assert!(!wants_help(&args(&["v1.0.0", "--help"])));
        assert!(!wants_help(&args(&[])));
    }

    #[test]
    fn surplus_word_counts_what_is_neither_a_flag_nor_a_value() {
        let valued = ["--top"];
        // Passing examples: no word, as many words as taken, and the value of a flag (also after the last word taken).
        for (given, max) in [
            (&[][..], 0),
            (&["--json"], 0),
            (&["--top", "5"], 0),
            (&["a", "--json", "b"], 2),
            (&["a", "--top", "b"], 1),
            (&["a", "b", "c"], usize::MAX),
        ] {
            assert_eq!(surplus_word(&args(given), &valued, max), None, "{given:?}");
        }
        // Failing examples: the first word past the number taken, a word after the value of a flag, and the `=` form, which takes no
        // next argument.
        for (given, max, want) in [
            (&["x"][..], 0, "x"),
            (&["a", "b", "c"], 1, "b"),
            (&["--top", "5", "x"], 0, "x"),
            (&["--top=5", "x"], 0, "x"),
        ] {
            assert_eq!(surplus_word(&args(given), &valued, max), Some(want), "{given:?}");
        }
    }

    #[test]
    fn unknown_flag_looks_only_at_what_starts_with_a_dash() {
        let known = ["--json", "--max-files", "--with-ai", "--with-ai="];
        let valued = ["--max-files"];
        // Passing examples: no argument, known flags, positional arguments, a value that starts with `-`, and the `=` form of a prefix.
        for given in [
            &[][..],
            &["--json"],
            &["a.md", "--json", "b.md"],
            &["--max-files", "-5", "x"],
            &["--with-ai"],
            &["--with-ai=H01,H03"],
        ] {
            assert_eq!(unknown_flag(&args(given), &known, &valued), None, "{given:?}");
        }
        // Failing examples: an unknown flag (the first one is returned), a typo, the `=` form of a flag that is not a prefix, a
        // value-taking flag with the value missing (the next flag is read as the value), and a lone `-`.
        let cases: [(&[&str], &str); 5] = [
            (&["--bogus-flag"], "--bogus-flag"),
            (&["a.md", "--jsno", "--other"], "--jsno"),
            (&["--max-files=5"], "--max-files=5"),
            (&["--max-files", "--json", "--bogus"], "--bogus"),
            (&["-"], "-"),
        ];
        for (given, want) in cases {
            assert_eq!(unknown_flag(&args(given), &known, &valued), Some(want), "{given:?}");
        }
    }
}
