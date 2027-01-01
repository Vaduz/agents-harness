//! The arguments of `harness tasks`.

use crate::msg;

mod cloud;
mod parsed;

use cloud::{report_request, take_request, worker_ref};
use parsed::{parse, unknown};

/// Where the text of a message comes from besides the one the command writes itself.
#[derive(Debug, PartialEq, Eq, Clone)]
pub enum Extra {
    None,
    File(String),
    Stdin,
}

/// What every command that writes can be given.
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Common {
    pub extra: Extra,
    /// Goes through the same decisions and writes and sends nothing.
    pub check: bool,
    /// Only writes the record, with this message id: the mend for a command that sent the message and could not write the record.
    pub record_only: Option<String>,
}

/// The Worker an assignment names: a clone of this machine by its number, or a cloud Worker by its name.
#[derive(Debug, PartialEq, Eq, Clone)]
pub enum WorkerRef {
    Clone(u32),
    Cloud(String),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    Help,
    Assign {
        issue: String,
        worker: WorkerRef,
        note: Option<String>,
        common: Common,
    },
    Accept {
        issue: String,
        check: bool,
        /// The merged head the Organizer checked (`--head`): lower-case hex, 12 digits or more.
        head: Option<String>,
    },
    Reject {
        issue: String,
        reason: String,
        common: Common,
    },
    Withdraw {
        issue: String,
        reason: Option<String>,
        check: bool,
    },
    Report {
        issue: Option<String>,
        summary: Option<String>,
        common: Common,
    },
    /// The report a Worker writes in its cloud session (`report --mark`).
    CloudReport {
        issue: String,
        mark: String,
        kind: crate::tasks::core::cloud::Kind,
        summary: Option<String>,
        common: Common,
    },
    Take {
        issue: String,
        /// How long to wait for something to take in, in minutes.
        wait: u64,
        check: bool,
    },
    List {
        json: bool,
    },
    Brief,
}

/// The verbs that only read and take no Issue: `list` (with `--json`) and `brief`.
fn read_view(verb: &str, rest: &[String]) -> Result<Request, String> {
    let flags: &[&str] = if verb == "list" { &["--json"] } else { &[] };
    let parsed = parse(rest, verb, flags, &[])?;
    if let Some(extra) = parsed.positional.first() {
        return Err(unknown(extra, verb));
    }
    Ok(if verb == "list" {
        Request::List {
            json: parsed.flag("--json"),
        }
    } else {
        Request::Brief
    })
}

/// The flags of each verb that take a value, the one list `parse` and `wants_help` both read: what follows one is its value and is never read as a request for help.
fn valued_of(verb: &str) -> &'static [&'static str] {
    match verb {
        "assign" => &["--worker", "--note", "--body-file", "--record-only"],
        "reject" => &["--reason", "--body-file", "--record-only"],
        "report" => &["--summary", "--body-file", "--record-only", "--mark"],
        "take" => &["--wait"],
        "withdraw" => &["--reason"],
        "accept" => &["--head"],
        _ => &[],
    }
}

/// Whether the arguments ask for the usage: the word `help` as the verb, or `-h` / `--help` anywhere that is not the value of a flag.
pub fn wants_help(args: &[String]) -> bool {
    if args.first().is_some_and(|verb| verb == "help") {
        return true;
    }
    let valued = args.first().map_or(&[][..], |verb| valued_of(verb));
    let mut index = 1;
    if args.first().is_some_and(|verb| verb == "-h" || verb == "--help") {
        return true;
    }
    while index < args.len() {
        let arg = args[index].as_str();
        if arg == "-h" || arg == "--help" {
            return true;
        }
        if valued.contains(&arg) {
            index += 1;
        }
        index += 1;
    }
    false
}

/// Reads the arguments after `harness tasks`. Err is the text to print (exit code 2).
pub fn read_request(args: &[String]) -> Result<Request, String> {
    crate::args::nothing_after_help("tasks", args)?;
    if wants_help(args) {
        return Ok(Request::Help);
    }
    let Some(verb) = args.first().map(String::as_str) else {
        return Err(msg!(
            "tasks.no_verb",
            "動詞を書く（assign・accept・reject・withdraw・report・take・list・brief）。使い方は harness tasks --help"
        ));
    };
    let rest = &args[1..];
    let both = ["--check"];
    match verb {
        "assign" => {
            let parsed = parse(rest, verb, &["--check", "--stdin"], valued_of(verb))?;
            let worker = parsed
                .value("--worker")
                .ok_or_else(|| msg!("tasks.no_worker", "--worker <番号> を書く"))?;
            let worker = worker_ref(worker)?;
            Ok(Request::Assign {
                issue: parsed.issue(verb, true)?.unwrap_or_default(),
                worker,
                note: parsed.line("--note")?,
                common: parsed.common()?,
            })
        }
        "accept" | "withdraw" => {
            let parsed = parse(rest, verb, &both, valued_of(verb))?;
            let issue = parsed.issue(verb, true)?.unwrap_or_default();
            let check = parsed.flag("--check");
            if verb == "accept" {
                Ok(Request::Accept {
                    issue,
                    check,
                    head: parsed.head()?,
                })
            } else {
                Ok(Request::Withdraw {
                    issue,
                    reason: parsed.line("--reason")?,
                    check,
                })
            }
        }
        "reject" => {
            let parsed = parse(rest, verb, &["--check", "--stdin"], valued_of(verb))?;
            let reason = parsed
                .line("--reason")?
                .ok_or_else(|| msg!("tasks.no_reason", "--reason <1 行> を書く（差し戻しの理由）"))?;
            Ok(Request::Reject {
                issue: parsed.issue(verb, true)?.unwrap_or_default(),
                reason,
                common: parsed.common()?,
            })
        }
        "report" => report_request(verb, rest),
        "take" => take_request(verb, rest),
        "brief" | "list" => read_view(verb, rest),
        other => Err(msg!(
            "tasks.unknown_verb",
            "知らない動詞: {verb}（assign・accept・reject・withdraw・report・take・list・brief）。使い方は harness tasks --help",
            verb = other
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(line: &str) -> Result<Request, String> {
        read_request(&line.split_whitespace().map(str::to_string).collect::<Vec<_>>())
    }

    fn none() -> Common {
        Common {
            extra: Extra::None,
            check: false,
            record_only: None,
        }
    }

    #[test]
    fn each_verb_reads_its_own_arguments_and_refuses_the_ones_of_another() {
        assert_eq!(
            read(&format!("assign {}656 --worker 4", '#')),
            Ok(Request::Assign {
                issue: "656".into(),
                worker: WorkerRef::Clone(4),
                note: None,
                common: none()
            })
        );
        assert_eq!(
            read("accept 656"),
            Ok(Request::Accept {
                issue: "656".into(),
                check: false,
                head: None
            })
        );
        assert_eq!(
            read("accept 656 --check --head B74C986DF709"),
            Ok(Request::Accept {
                issue: "656".into(),
                check: true,
                head: Some("b74c986df709".into())
            })
        );
        assert_eq!(
            read("withdraw 656 --check"),
            Ok(Request::Withdraw {
                issue: "656".into(),
                reason: None,
                check: true
            })
        );
        assert_eq!(
            read("report"),
            Ok(Request::Report {
                issue: None,
                summary: None,
                common: none()
            })
        );
        assert_eq!(read("list --json"), Ok(Request::List { json: true }));
        assert_eq!(read("brief"), Ok(Request::Brief));
        assert!(read("brief 656").is_err() && read("brief --json").is_err());
        assert_eq!(read("--help"), Ok(Request::Help));
        // Failing examples.
        for line in [
            "",
            "close 656",
            "assign 656",
            "assign --worker 4",
            "assign 656 --worker 0",
            "assign 656 --worker x",
            "assign 656 --worker 4 --reason x",
            "accept 656 --reason x",
            "accept 656 --head",
            "accept 656 --head b74c986",
            "accept 656 --head b74c986df70g",
            "withdraw 656 --head b74c986df709",
            "reject 656",
            "reject 656 --reason",
            "report 656 657",
            "report --body-file f --stdin",
            "report --record-only abc",
            "list 656",
        ] {
            assert!(read(line).is_err(), "{line}");
        }
    }

    #[test]
    fn a_cloud_worker_is_named_and_its_report_carries_the_mark() {
        let mark = "cloud-0123456789abcdef";
        // Passing examples.
        assert!(matches!(
            read("assign 656 --worker cloud-1"),
            Ok(Request::Assign { worker: WorkerRef::Cloud(name), .. }) if name == "cloud-1"
        ));
        assert!(matches!(
            read(&format!("report 656 --mark {mark} --question --body-file f")),
            Ok(Request::CloudReport { .. })
        ));
        assert_eq!(
            read("take 656 --wait 30"),
            Ok(Request::Take {
                issue: "656".into(),
                wait: 30,
                check: false
            })
        );
        // Failing examples.
        for line in [
            "assign 656 --worker cloud-0",
            "report 656 --question",
            "report --mark cloud-0123456789abcdef",
            "report 656 --mark m-1-12345678",
            "report 656 --mark cloud-0123456789abcdef --question --blocked",
            "take",
            "take 656 --wait x",
        ] {
            assert!(read(line).is_err(), "{line}");
        }
    }

    #[test]
    fn the_mend_for_a_record_that_could_not_be_written_names_the_message() {
        let Ok(Request::Report { common, .. }) = read("report 656 --record-only m-1-12345678") else {
            panic!("not a report");
        };
        assert_eq!(common.record_only.as_deref(), Some("m-1-12345678"));
    }

    #[test]
    fn help_after_a_verb_is_the_usage_and_never_reaches_a_verb() {
        // Passing: `--help` and `-h` after every verb, and the word `help` as the verb; the same for the check that keeps English off.
        // Failing: a value of a valued flag is a value, not help, and the word `help` after a verb is not help.
        for verb in [
            "assign", "accept", "reject", "withdraw", "report", "take", "list", "brief",
        ] {
            for flag in ["--help", "-h"] {
                let line = format!("{verb} {flag}");
                assert_eq!(read(&line), Ok(Request::Help), "{line}");
                assert!(wants_help(
                    &line.split_whitespace().map(str::to_string).collect::<Vec<_>>()
                ));
            }
        }
        assert_eq!(read("report 732 --summary x --help"), Ok(Request::Help));
        assert_eq!(read("help"), Ok(Request::Help));
        assert_eq!(
            read("report --summary --help"),
            Ok(Request::Report {
                issue: None,
                summary: Some("--help".into()),
                common: none()
            })
        );
        assert!(!wants_help(&[
            "reject".into(),
            "731".into(),
            "--reason".into(),
            "-h".into()
        ]));
        assert!(read("reject 731 --reason help").is_ok());
        assert!(read("report help").is_ok());
        assert!(!wants_help(&[
            "reject".into(),
            "731".into(),
            "--reason".into(),
            "help".into()
        ]));
    }

    #[test]
    fn a_value_of_each_valued_flag_is_not_help_and_a_flag_of_another_verb_is_refused() {
        // Passing: for every flag in the table of a verb, `<verb> <flag> --help` has no help in it (the value is `--help`), and `<verb> <flag> x` reads.
        // Failing: the flag of another verb is refused, so a verb whose table lacks a flag is caught here.
        for verb in ["assign", "reject", "report", "withdraw", "accept", "take"] {
            assert!(!valued_of(verb).is_empty(), "{verb}");
            for flag in valued_of(verb) {
                let words = vec![verb.to_string(), flag.to_string(), "--help".to_string()];
                assert!(!wants_help(&words), "{verb} {flag}");
                let words = vec![verb.to_string(), flag.to_string(), "x".to_string(), "-h".to_string()];
                assert!(wants_help(&words), "{verb} {flag} x -h");
            }
        }
        assert!(valued_of("list").is_empty());
        assert!(read("accept 656 --reason x").is_err());
        assert!(read("list --summary x").is_err());
    }
}
