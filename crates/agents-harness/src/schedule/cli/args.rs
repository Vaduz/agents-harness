//! The arguments of `harness schedule`.

use crate::msg;

#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    Help,
    /// The requests, when they fall, and what happened to them. `check` only looks for mistakes in the settings (the exit code says whether there are any).
    List {
        json: bool,
        check: bool,
    },
    /// Approves the definitions that wait for the owner. `check` shows what would be approved, and writes nothing.
    Approve {
        check: bool,
    },
}

fn unknown(arg: &str, verb: &str) -> String {
    msg!(
        "schedule.unknown_arg",
        "知らない引数: {arg}（使えるフラグは harness schedule {verb} --help）",
        arg = arg,
        verb = verb
    )
}

/// The flags of one verb, every one of which takes no value.
fn flags(args: &[String], verb: &str, known: &[&str]) -> Result<Vec<String>, String> {
    let mut found = Vec::new();
    for arg in args {
        if known.contains(&arg.as_str()) {
            found.push(arg.clone());
        } else {
            return Err(unknown(arg, verb));
        }
    }
    Ok(found)
}

/// Whether the arguments ask for the usage: the word `help` as the verb, or `-h` / `--help` anywhere (no flag takes a value here).
pub fn wants_help(args: &[String]) -> bool {
    args.first().is_some_and(|verb| verb == "help") || args.iter().any(|arg| arg == "-h" || arg == "--help")
}

pub fn read_request(args: &[String]) -> Result<Request, String> {
    crate::args::nothing_after_help("schedule", args)?;
    if wants_help(args) {
        return Ok(Request::Help);
    }
    let Some((verb, rest)) = args.split_first() else {
        return Ok(Request::Help);
    };
    match verb.as_str() {
        "list" => {
            let given = flags(rest, "list", &["--json", "--check"])?;
            Ok(Request::List {
                json: given.iter().any(|flag| flag == "--json"),
                check: given.iter().any(|flag| flag == "--check"),
            })
        }
        "approve" => {
            let given = flags(rest, "approve", &["--check"])?;
            Ok(Request::Approve {
                check: !given.is_empty(),
            })
        }
        other => Err(msg!(
            "schedule.unknown_verb",
            "知らない動詞: {verb}（list・approve。harness schedule --help）",
            verb = other
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<String> {
        text.split_whitespace().map(str::to_string).collect()
    }

    #[test]
    fn each_verb_reads_its_flags_and_a_wrong_one_is_refused() {
        // Passing: no verb is the help, and each verb with its own flags. Failing: a flag of another verb, an unknown flag, an unknown verb.
        assert_eq!(read_request(&[]), Ok(Request::Help));
        assert_eq!(read_request(&words("--help")), Ok(Request::Help));
        assert_eq!(
            read_request(&words("list")),
            Ok(Request::List {
                json: false,
                check: false
            })
        );
        assert_eq!(
            read_request(&words("list --json --check")),
            Ok(Request::List {
                json: true,
                check: true
            })
        );
        assert_eq!(read_request(&words("approve")), Ok(Request::Approve { check: false }));
        assert_eq!(
            read_request(&words("approve --check")),
            Ok(Request::Approve { check: true })
        );
        assert!(read_request(&words("approve --json")).is_err());
        assert!(read_request(&words("list --yes")).is_err());
        assert!(read_request(&words("run")).is_err());
    }

    #[test]
    fn help_after_a_verb_is_the_usage() {
        // Passing: `--help` and `-h` after each verb, and the word `help` as the verb. Failing: the word `help` after a verb is an unknown flag.
        for line in [
            "list --help",
            "list -h",
            "approve --help",
            "approve -h",
            "approve --check --help",
            "help",
        ] {
            assert_eq!(read_request(&words(line)), Ok(Request::Help), "{line}");
        }
        assert!(read_request(&words("list help")).is_err());
        assert!(wants_help(&words("approve -h")));
        assert!(!wants_help(&words("approve --check")));
    }
}
