//! The arguments of `harness records`.

use crate::msg;

#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    Help,
    List,
    Adopt { name: String, check: bool },
    SetAside { check: bool },
}

fn unknown(arg: &str) -> String {
    msg!(
        "records.unknown_arg",
        "知らない引数: {arg}（使い方は harness records --help）",
        arg = arg
    )
}

pub fn read_request(args: &[String]) -> Result<Request, String> {
    crate::args::nothing_after_help("records", args)?;
    let help = args.first().is_some_and(|verb| verb == "help") || args.iter().any(|arg| arg == "-h" || arg == "--help");
    let Some((verb, rest)) = args.split_first().filter(|_| !help) else {
        return Ok(Request::Help);
    };
    let check = rest.iter().any(|arg| arg == "--check");
    let mut words = rest.iter().filter(|arg| *arg != "--check");
    let request = match verb.as_str() {
        "list" if !check => Request::List,
        "list" => return Err(unknown("--check")),
        "set-aside" => Request::SetAside { check },
        "adopt" => {
            let name = words
                .next()
                .filter(|name| !name.starts_with('-'))
                .ok_or_else(|| words_missing(rest))?;
            Request::Adopt {
                name: name.clone(),
                check,
            }
        }
        other => {
            return Err(msg!(
                "records.unknown_verb",
                "知らない動詞: {verb}（list・adopt・set-aside。harness records --help）",
                verb = other
            ));
        }
    };
    match words.next() {
        Some(extra) => Err(unknown(extra)),
        None => Ok(request),
    }
}

/// The refusal of `adopt` without a name: the flag that stands where the name belongs, else that the name is missing.
fn words_missing(rest: &[String]) -> String {
    match rest.iter().find(|arg| *arg != "--check") {
        Some(flag) => unknown(flag),
        None => msg!(
            "records.no_name",
            "adopt には、記録の名前が要る（harness records list で確認する）"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Result<Request, String> {
        read_request(&text.split_whitespace().map(str::to_string).collect::<Vec<_>>())
    }

    #[test]
    fn each_verb_reads_its_arguments_and_a_wrong_one_is_refused() {
        // Passing: no verb and every form of help, and each verb with its own arguments.
        for line in ["", "help", "--help", "adopt -h", "set-aside --help", "list -h"] {
            assert_eq!(read(line), Ok(Request::Help), "{line}");
        }
        assert_eq!(read("list"), Ok(Request::List));
        assert_eq!(read("set-aside"), Ok(Request::SetAside { check: false }));
        assert_eq!(read("set-aside --check"), Ok(Request::SetAside { check: true }));
        for line in ["adopt app-0123abcd --check", "adopt --check app-0123abcd"] {
            assert_eq!(
                read(line),
                Ok(Request::Adopt {
                    name: "app-0123abcd".into(),
                    check: true
                }),
                "{line}"
            );
        }
        // Failing: an unknown verb or flag, a name that is missing or doubled, a flag where the name belongs.
        for line in [
            "run",
            "list --check",
            "list app",
            "set-aside app",
            "set-aside --yes",
            "adopt",
            "adopt --yes",
            "adopt --check",
            "adopt a b",
            "adopt a --yes",
        ] {
            assert!(read(line).is_err(), "{line}");
        }
    }
}
