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

/// Stops the subcommand `name` on a flag that is not in its list in `accepted::of` (see `refuse_unknown_flag_in`). A name that has no list there is a mistake in the code.
pub(crate) fn refuse_unknown_flag(name: &str, args: &[String]) -> Option<i32> {
    let (known, valued) = accepted::of(name).expect("a subcommand that has no list in accepted::of");
    refuse_unknown_flag_in(name, args, known, valued)
}

/// Stops a subcommand that reads only the flags it knows: when `args` holds an unknown flag, prints which one on standard error with
/// how to see the usage and returns the exit code 2 (nothing is run and nothing is written). `None` when every flag is known.
pub(crate) fn refuse_unknown_flag_in(name: &str, args: &[String], known: &[&str], valued: &[&str]) -> Option<i32> {
    let arg = unknown_flag(args, known, valued)?;
    eprintln!(
        "{}",
        crate::msg!(
            "cli.unknown_flag",
            "知らない引数: {arg}（使い方は harness {name} --help）",
            arg = arg,
            name = name
        )
    );
    Some(2)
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
