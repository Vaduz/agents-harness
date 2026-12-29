//! The arguments of `harness phases`.

use crate::msg;

#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    Help,
    /// What each phase runs. `check` only looks for mistakes in the settings (the exit code says whether there are any).
    List {
        json: bool,
        check: bool,
    },
}

pub fn read_request(args: &[String]) -> Result<Request, String> {
    let Some((verb, rest)) = args.split_first() else {
        return Ok(Request::Help);
    };
    match verb.as_str() {
        "-h" | "--help" | "help" => {
            crate::args::nothing_after_help("phases", args)?;
            Ok(Request::Help)
        }
        "list" => {
            let mut request = Request::List {
                json: false,
                check: false,
            };
            for arg in rest {
                match (arg.as_str(), &mut request) {
                    ("--json", Request::List { json, .. }) => *json = true,
                    ("--check", Request::List { check, .. }) => *check = true,
                    _ => {
                        return Err(msg!(
                            "phases.unknown_arg",
                            "知らない引数: {arg}（使えるフラグは harness phases --help）",
                            arg = arg
                        ));
                    }
                }
            }
            Ok(request)
        }
        other => Err(msg!(
            "phases.unknown_verb",
            "知らない動詞: {verb}（list。harness phases --help）",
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
    fn list_reads_its_two_flags_and_anything_else_is_refused() {
        // Passing: no verb is the help, and list with each flag and both. Failing: an unknown flag, an unknown verb (approve is not a verb: the phases need no approval).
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
        assert!(read_request(&words("list --yes")).is_err());
        assert!(read_request(&words("approve")).is_err());
    }
}
