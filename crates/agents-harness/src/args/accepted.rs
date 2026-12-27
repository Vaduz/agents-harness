//! The flags each read-only or running subcommand accepts, in one table. `refuse_unknown_flag` reads the lists from here, and a unit
//! test compares them with the flags each subcommand's `-h` shows.

/// The flags the subcommand `name` accepts → (all of them, those that take a value). An entry that ends with `=` is the prefix
/// of the `--name=value` form. The four bundled TypeScript checkers (exports, cycles, mocks, deps) are not here: their lists are in
/// `node_checks::flags`, which a test compares with `src/agents_harness/_lib/options.ts`.
pub(crate) fn of(name: &str) -> Option<(&'static [&'static str], &'static [&'static str])> {
    match name {
        "doctor" => Some((
            &["--json", "-v", "--verbose", "--local", "--with-ai", "--with-ai="],
            &[],
        )),
        "lint" => Some((&["--json", "--install", "--max-files"], &["--max-files"])),
        "ts-syntax" | "docs" | "markup" => Some((&["--json"], &[])),
        "terms" => Some((&["--json", "--staged"], &[])),
        "claims" => Some((&["--json", "--no-gate"], &[])),
        "drift" => Some((&["--min", "--top"], &["--min", "--top"])),
        "doc-search" => Some((&["--path", "--limit", "--json"], &["--path", "--limit"])),
        "tmp-owners" => Some((&[], &[])),
        "tmp-clean" => Some((&["--worker", "--check"], &["--worker"])),
        "check" => Some((&["--harness", "--plan", "--json", "-q", "--quiet"], &[])),
        "git-hooks" => Some((&["--check"], &[])),
        // Reads no flag: the arguments are test-name filters.
        "doctor-cases" => Some((&[], &[])),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::of;
    use crate::{cli, node_checks};
    use regex::Regex;

    /// The 17 subcommands that stop on a flag they do not read and whose `-h` lists the flags. doctor-cases is not here: it reads no
    /// flag, and its `-h` quotes the flags of the `cargo test` command line it launches.
    const NAMES: [&str; 17] = [
        "doctor",
        "lint",
        "ts-syntax",
        "exports",
        "cycles",
        "mocks",
        "deps",
        "docs",
        "markup",
        "terms",
        "claims",
        "drift",
        "doc-search",
        "tmp-owners",
        "tmp-clean",
        "check",
        "git-hooks",
    ];

    /// The accepted flags of `name`, without the `=` of a prefix entry (`--with-ai=` is the flag `--with-ai`).
    fn accepted(name: &str) -> Vec<String> {
        let (known, _) = of(name)
            .or_else(|| node_checks::flags::accepted(name))
            .unwrap_or_else(|| panic!("no list for {name}"));
        let mut flags: Vec<String> = known
            .iter()
            .map(|flag| flag.trim_end_matches('=').to_string())
            .collect();
        flags.sort();
        flags.dedup();
        flags
    }

    /// What `<name> -h` prints after the heading: the one-line description and the body, as `cli::run` assembles them.
    fn help(name: &str) -> String {
        let command = cli::COMMANDS
            .iter()
            .find(|command| command.name == name)
            .expect("table");
        let body = cli::described(name).unwrap_or_else(|| node_checks::describe(name));
        format!("{} — {}\n\n{body}", command.name, (command.text)())
    }

    /// The flags `help` shows: the words that start with `-` or `--` and sit where a flag is written (at the head of a line, or after a space,
    /// a bracket, a backquote or a parenthesis), without the value after `=`.
    fn shown(help: &str) -> Vec<String> {
        let flag = Regex::new(r"(?m)(?:^|[\s\[(`])(--?[a-z][a-z0-9-]*)").expect("regex");
        let mut flags: Vec<String> = flag.captures_iter(help).map(|found| found[1].to_string()).collect();
        flags.retain(|name| name != "-h" && name != "--help");
        flags.sort();
        flags.dedup();
        flags
    }

    /// Compares the accepted flags with the shown flags: the flags that only one side has, as (accepted only, shown only).
    fn differences(accepted: &[String], shown: &[String]) -> (Vec<String>, Vec<String>) {
        let only =
            |left: &[String], right: &[String]| left.iter().filter(|flag| !right.contains(flag)).cloned().collect();
        (only(accepted, shown), only(shown, accepted))
    }

    fn list(flags: &[&str]) -> Vec<String> {
        flags.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn the_flags_each_subcommand_accepts_are_the_flags_its_help_shows() {
        let mut found = Vec::new();
        for name in NAMES {
            let (accepted_only, shown_only) = differences(&accepted(name), &shown(&help(name)));
            if !accepted_only.is_empty() {
                found.push(format!("{name}: accepted but not shown in -h {accepted_only:?}"));
            }
            if !shown_only.is_empty() {
                found.push(format!("{name}: shown in -h but not accepted {shown_only:?}"));
            }
        }
        assert!(found.is_empty(), "{}", found.join("\n"));
    }

    #[test]
    fn a_flag_on_one_side_only_is_found() {
        let accepted = list(&["--json", "--quiet", "-q"]);
        // Passing example: both sides have the same flags.
        assert_eq!(differences(&accepted, &accepted), (vec![], vec![]));
        // Failing examples: a flag only the accepted list has (the long form of -q is accepted but not shown), and a flag only the help shows.
        assert_eq!(
            differences(&accepted, &list(&["--json", "-q"])),
            (list(&["--quiet"]), vec![])
        );
        assert_eq!(
            differences(&accepted, &list(&["--json", "--quiet", "-q", "--extra"])),
            (vec![], list(&["--extra"]))
        );
    }

    #[test]
    fn shown_reads_flags_where_a_flag_is_written_only() {
        // Passing examples: a synopsis, a backquote, a line head, the `=` form, and a hyphen inside a word (not a flag).
        let text = "    harness x [--json] [-q]\n`--quiet` は静か。\n--roots a,b  走査\n--with-ai=H01 で絞る\nread-only と pre-commit";
        assert_eq!(shown(text), list(&["--json", "--quiet", "--roots", "--with-ai", "-q"]));
        // Failing example: -h and --help are what asks for the help, so they are not counted.
        assert_eq!(shown("-h --help"), Vec::<String>::new());
    }
}
